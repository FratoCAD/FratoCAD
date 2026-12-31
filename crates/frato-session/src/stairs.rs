//! The commands for timber stairs ("Treppen"). A stair stands between two heights and stays a stair:
//! these commands change its values, and `constructions.rs` lets its parts follow. Specification:
//! `docs/specs/stair.md`, section 8.

use std::collections::BTreeSet;

use frato_command::{
    Choice, CommandError, CommandGroup, CommandSpec, Fallback, Language, Message, Outcome,
    ParamKind, ParamSpec,
};
use frato_geom::{DVec2, DVec3};
use frato_stair::{
    Form, Goings, Hand, Limits, Position, Railing, Rises, Rules, Side, Strings, Turn, Winders,
};
use serde_json::{Value, json};

use crate::commands::{not_available, nothing_selected};
use crate::floor_plan::Surface;
use crate::floors::floors_of;
use crate::modules::Module;
use crate::naming;
use crate::params::{Args, bad, need};
use crate::recipe::{Planned, Plans, Recipe};
use crate::roofs::material;
use crate::session::Session;
use crate::specs::{PRESET, choice, p, spec, t};
use crate::stair_plan::StairPlan;
use crate::storey_names;
use crate::usual_stairs::{self, UsualRailings, UsualStairs, doubt};
use crate::walls::{LANGUAGE, NAME, count, flag, length, name, one_of};

/// Heights that differ by less than this belong to one storey, in mm.
const STOREY: f64 = 1000.0;

pub(crate) static MODULE: Module = Module {
    specs: SPECS,
    run: |session, id, args| match id {
        "stair.create" => session.stair_create(args),
        "stair.edit" => session.stair_edit(args),
        "stair.parts" => session.stair_parts(args),
        "stair.delete" => session.stair_delete(args),
        _ => Err(CommandError::Unknown(id.to_owned())),
    },
    available: |session, id, selection| {
        let all = &session.history.state().constructions;
        let count = all.count(|own| matches!(own, Recipe::Stair(_)));
        if id == "stair.parts" && count == 0 {
            return Err(not_available(
                "There is no stair yet. A railing along an edge, such as around a stairwell or on a gallery, is made with `guardrail`.",
                "Es gibt noch keine Treppe. Ein Geländer an einer Kante, etwa um ein Treppenloch oder auf einer Galerie, macht „umwehrung“.",
            ));
        }
        if id != "stair.create" && count == 0 {
            return Err(not_available(
                "There is no stair yet.",
                "Es gibt noch keine Treppe.",
            ));
        }
        let of_selection = match id {
            "stair.delete" => true,
            "stair.edit" | "stair.parts" => count > 1,
            _ => false,
        };
        if of_selection && selection && session.selection.is_empty() {
            return Err(nothing_selected());
        }
        Ok(())
    },
};

const SIDES: [Choice; 3] = [
    choice("left", "Left of the line", "Links der Linie"),
    choice(
        "middle",
        "On both sides of the line",
        "Beiderseits der Linie",
    ),
    choice("right", "Right of the line", "Rechts der Linie"),
];

const FORMS: [Choice; 5] = [
    choice("straight", "Straight", "Gerade"),
    choice(
        "quarter_landing",
        "Quarter turn with a landing",
        "Viertelwendung mit Podest",
    ),
    choice(
        "half_landing",
        "Half turn with a landing",
        "Halbe Wendung mit Podest",
    ),
    choice(
        "quarter_winding",
        "Quarter turn with winding steps",
        "Viertelgewendelt",
    ),
    choice(
        "half_winding",
        "Half turn with winding steps",
        "Halbgewendelt",
    ),
];
const POSITIONS: [Choice; 3] = [
    choice("start", "At the bottom", "Am Antritt"),
    choice("middle", "In the middle", "In der Mitte"),
    choice("end", "At the top", "Am Austritt"),
];
const HANDS: [Choice; 2] = [
    choice("left", "To the left", "Links herum"),
    choice("right", "To the right", "Rechts herum"),
];

const KINDS: [Choice; 2] = [
    choice("closed", "Closed, the steps are let in", "Eingestemmt"),
    choice("cut", "Cut, the steps lie on them", "Aufgesattelt"),
];

const RAILINGS: [Choice; 4] = [
    choice("none", "None", "Ohne"),
    choice("left", "On the left, going up", "Links, aufwärts gesehen"),
    choice(
        "right",
        "On the right, going up",
        "Rechts, aufwärts gesehen",
    ),
    choice("both", "On both sides", "Auf beiden Seiten"),
];

const OF_STAIR: ParamSpec = p(
    "elements",
    "Parts of the stair",
    "Teile der Treppe",
    ParamKind::Elements,
    Fallback::Optional,
);
const STAIR: ParamSpec = count("stair", "Number of the stair", "Nummer der Treppe");
const HEIGHT: ParamSpec = length(
    "height",
    "Height from floor to floor",
    "Geschosshöhe (Fußboden bis Fußboden)",
);
const WIDTH: ParamSpec = length(
    "width",
    "Width (between the strings)",
    "Laufbreite (zwischen den Wangen)",
);
const STEPS: ParamSpec = count("steps", "Number of rises", "Anzahl der Steigungen");
const RISE: ParamSpec = length(
    "rise",
    "Rise (about, the number follows)",
    "Steigung (ungefähr, die Anzahl folgt)",
);
const GOING: ParamSpec = length("going", "Going", "Auftritt");
const RUN: ParamSpec = length(
    "run",
    "Run (from the first to the last front edge; the exit tread comes on top)",
    "Lauflänge (von der ersten bis zur letzten Vorderkante; die Austrittsstufe kommt dazu)",
);
const FORM: ParamSpec = one_of("form", "Form", "Form", &FORMS);
const TURN: ParamSpec = one_of(
    "turn",
    "The stair turns, going up",
    "Die Treppe dreht, aufwärts gesehen",
    &HANDS,
);
const FIRST: ParamSpec = count(
    "first",
    "Rises up to the landing",
    "Steigungen bis zum Podest",
);
const GAP: ParamSpec = length(
    "gap",
    "Between the flights of a half turn",
    "Treppenauge zwischen den Läufen",
);
const AT: ParamSpec = one_of("at", "Winding steps", "Wendelung", &POSITIONS);
const BEFORE: ParamSpec = length(
    "before",
    "From the first front edge to the inner corner of winding steps",
    "Von der ersten Vorderkante bis zur Innenecke der Wendelung",
);
const STRINGS: ParamSpec = one_of("strings", "Strings", "Wangen", &KINDS);
const SIDE: ParamSpec = one_of("side", "The stair lies", "Die Treppe liegt", &SIDES);
const RISERS: ParamSpec = flag("risers", "With risers", "Mit Setzstufen");
const RAILING: ParamSpec = one_of("railing", "Railing", "Geländer", &RAILINGS);
const MATERIAL: ParamSpec = p(
    "material",
    "Material",
    "Material",
    ParamKind::Text,
    Fallback::Optional,
);

const fn place(
    name: &'static str,
    en: &'static str,
    de: &'static str,
    fallback: Fallback,
) -> ParamSpec {
    p(name, en, de, ParamKind::Point, fallback)
}
const fn start(fallback: Fallback) -> ParamSpec {
    let de = "Antritt (Vorderkante der ersten Stufe)";
    place("start", "Front edge of the first step", de, fallback)
}
const fn to(fallback: Fallback) -> ParamSpec {
    let de = "Punkt, auf den die Treppe zuläuft";
    place("to", "Point the stair goes up to", de, fallback)
}

static SPECS: &[CommandSpec] = &[
    spec(
        "stair.create",
        t("stair", "treppe"),
        t("Make stair", "Treppe erzeugen"),
        t(
            "Makes a stair with strings, treads and risers from the first step towards a point, straight, with a landing on which it turns or with winding steps. Number and size of the steps follow the step rule unless they are given. Width, treads, strings, housings, nosing and railing begin with the sizes of the user's settings, and `stair.parts` changes them. The height is that of the next floor above, or that of the second point if it lies higher. The stair stays a stair: when its values change, its parts follow.",
            "Erzeugt eine Treppe aus Wangen, Trittstufen und Setzstufen vom Antritt in Richtung eines Punktes, gerade, mit einem Podest, auf dem sie dreht, oder mit gewendelten Stufen. Anzahl und Größe der Stufen folgen der Schrittmaßregel, wenn sie nicht angegeben sind. Laufbreite, Stufen, Wangen und Geländer beginnen mit den Maßen aus den Einstellungen, „treppenteile“ ändert sie. Die Höhe ist die der nächsten Decke darüber oder die des zweiten Punktes, wenn er höher liegt. Die Treppe bleibt eine Treppe: Ändern sich ihre Werte, folgen die Teile.",
        ),
        CommandGroup::Create,
        None,
        &[
            start(Fallback::Required),
            to(Fallback::Required),
            HEIGHT,
            WIDTH,
            STEPS,
            RISE,
            GOING,
            RUN,
            FORM,
            TURN,
            FIRST,
            GAP,
            AT,
            BEFORE,
            STRINGS,
            SIDE,
            RISERS,
            RAILING,
            MATERIAL,
            NAME,
            storey_names::STOREY,
            LANGUAGE,
            PRESET,
        ],
    ),
    spec(
        "stair.edit",
        t("stairdata", "treppendaten"),
        t("Change stair", "Treppe ändern"),
        t(
            "Changes place, height, width, steps, form or name of a stair; whatever is not given stays. The parts follow, but what was changed on them by hand stays.",
            "Ändert Lage, Höhe, Laufbreite, Stufen, Form oder Namen einer Treppe; was nicht angegeben ist, bleibt. Die Teile folgen, von Hand Geändertes bleibt.",
        ),
        CommandGroup::Modify,
        None,
        &[
            OF_STAIR,
            start(Fallback::Optional),
            to(Fallback::Optional),
            HEIGHT,
            WIDTH,
            STEPS,
            RISE,
            GOING,
            RUN,
            flag(
                "by_rule",
                "Steps by the step rule again",
                "Stufen wieder nach der Schrittmaßregel",
            ),
            FORM,
            TURN,
            FIRST,
            GAP,
            AT,
            BEFORE,
            SIDE,
            NAME,
            LANGUAGE,
            STAIR,
        ],
    ),
    spec(
        "stair.parts",
        t("stairparts", "treppenteile"),
        t("Strings and steps", "Wangen und Stufen"),
        t(
            "Changes thicknesses, housings, nosing, margins and the railing of a stair and the limits for its steps; whatever is not given stays. The sizes are usual ones and no proof of strength, and the building rules of the place decide.",
            "Ändert Dicken, Einstemmtiefe, Unterschneidung, Abstände und Geländer einer Treppe und die Grenzwerte für die Stufen; was nicht angegeben ist, bleibt. Die Maße sind übliche Werte und kein statischer Nachweis; es gelten die Bauvorschriften am Ort.",
        ),
        CommandGroup::Modify,
        None,
        &[
            OF_STAIR,
            STRINGS,
            length("string_thickness", "Thickness of strings", "Wangendicke"),
            length(
                "string_width",
                "Width of strings (0: as the margins ask for)",
                "Wangenbreite (0: nach den Abständen)",
            ),
            length(
                "margin_above",
                "From the front edges to the upper edge of the strings",
                "Abstand der Vorderkanten vom oberen Wangenrand",
            ),
            length(
                "margin_below",
                "From the steps to the lower edge of the strings",
                "Abstand der Stufen vom unteren Wangenrand",
            ),
            length("housing", "Depth of housings", "Einstemmtiefe"),
            length(
                "rest",
                "Wood left under the steps of cut strings",
                "Holz, das unter den Stufen aufgesattelter Wangen bleibt",
            ),
            length(
                "overhang",
                "Treads beyond cut strings",
                "Überstand der Stufen über aufgesattelte Wangen",
            ),
            length(
                "tread_thickness",
                "Thickness of treads",
                "Dicke der Trittstufen",
            ),
            length("nosing", "Nosing", "Unterschneidung"),
            RISERS,
            length(
                "riser_thickness",
                "Thickness of risers",
                "Dicke der Setzstufen",
            ),
            length(
                "groove",
                "Depth of the grooves for risers",
                "Tiefe der Nuten für Setzstufen",
            ),
            flag("exit_tread", "Exit tread", "Austrittsstufe"),
            length(
                "exit_rest",
                "Exit tread reaches onto the floor by",
                "Austrittsstufe liegt auf der Decke auf",
            ),
            length("post", "Thickness of posts", "Pfostendicke"),
            length(
                "post_above",
                "Posts above the landing (0: as the strings need)",
                "Pfosten über dem Podest (0: wie die Wangen es brauchen)",
            ),
            length(
                "beam_width",
                "Width of landing beams",
                "Breite der Podestbalken",
            ),
            length(
                "beam_height",
                "Height of landing beams",
                "Höhe der Podestbalken",
            ),
            RAILING,
            length(
                "rail_height",
                "Upper edge of the handrail over the front edges",
                "Oberkante des Handlaufs über den Vorderkanten",
            ),
            length(
                "rail_width",
                "Width of the handrail",
                "Breite des Handlaufs",
            ),
            length(
                "rail_thickness",
                "Thickness of the handrail",
                "Dicke des Handlaufs",
            ),
            length(
                "baluster",
                "Thickness of balusters (0: none)",
                "Dicke der Geländerstäbe (0: keine)",
            ),
            length(
                "baluster_gap",
                "Most room between balusters",
                "Größter Abstand zwischen Geländerstäben",
            ),
            MATERIAL,
            length("most_rise", "Highest rise", "Größte Steigung"),
            length("least_rise", "Lowest rise", "Kleinste Steigung"),
            length("least_going", "Least going", "Kleinster Auftritt"),
            length(
                "least_stride",
                "Least of two rises and a going",
                "Kleinstes Schrittmaß",
            ),
            length(
                "most_stride",
                "Most of two rises and a going",
                "Größtes Schrittmaß",
            ),
            length("least_width", "Least width", "Kleinste Laufbreite"),
            length(
                "least_inner",
                "Least going of winding steps at the inner strings",
                "Kleinster Auftritt gewendelter Stufen an der Innenwange",
            ),
            count(
                "most_flight",
                "Most rises without a landing",
                "Größte Zahl der Steigungen ohne Podest",
            ),
            length("least_headroom", "Least headroom", "Kleinste Kopfhöhe"),
            length(
                "ceiling",
                "Thickness of the floor above, as long as there is none",
                "Dicke der Decke darüber, solange keine da ist",
            ),
            STAIR,
            PRESET,
        ],
    ),
    spec(
        "stair.delete",
        t("removestair", "treppeweg"),
        t("Delete stair", "Treppe löschen"),
        t(
            "Deletes a stair with all its parts.",
            "Löscht eine Treppe mit allen Teilen.",
        ),
        CommandGroup::Edit,
        None,
        &[OF_STAIR, STAIR],
    ),
];

/// The stairs among the constructions.
pub(crate) fn stairs_of(plans: &Plans) -> impl Iterator<Item = &StairPlan> {
    plans.values().filter_map(|plan| match &plan.recipe {
        Recipe::Stair(stair) => Some(stair.as_ref()),
        _ => None,
    })
}

/// Lets `change` work on every stair and brings the name of the construction in line.
fn change_stairs(
    plans: &mut Plans,
    mut change: impl FnMut(&mut StairPlan) -> Result<(), CommandError>,
) -> Result<(), CommandError> {
    for planned in plans.values_mut() {
        if let Recipe::Stair(stair) = &mut planned.recipe {
            change(stair)?;
            planned.name = stair.title(stair.language);
        }
    }
    Ok(())
}

fn unknown_stair(number: u32) -> CommandError {
    bad(
        "stair",
        format!("there is no stair {number}"),
        format!("Es gibt keine Treppe {number}"),
    )
}

/// The language of the names in all stairs, set if one is given; without a stair that of the other
/// constructions.
fn language(plans: &mut Plans, args: &Args) -> Result<Language, CommandError> {
    let wanted = args.language();
    if let Some(wanted) = wanted {
        change_stairs(plans, |stair| {
            stair.language = wanted;
            Ok(())
        })?;
    }
    let present = stairs_of(plans).next().map(|stair| stair.language);
    let language = wanted.or(present).or_else(|| naming::present(plans));
    Ok(language.unwrap_or_default())
}

/// The way up in plan.
fn along(from: DVec2, to: DVec3) -> Result<DVec2, CommandError> {
    let way = to.truncate() - from;
    if way.length() < 1.0 {
        return Err(bad(
            "to",
            "must lie beside the start, seen from above",
            "Der Punkt muss von oben gesehen neben dem Antritt liegen",
        ));
    }
    Ok(way.normalize_or(DVec2::X))
}

/// The height of a second point over the start, if it lies on another storey.
fn storey(bottom: f64, to: Option<DVec3>) -> Option<f64> {
    let height = to?.z - bottom;
    (height >= STOREY).then_some(height)
}

/// The height up to the next floor over a place.
fn to_floor(plans: &Plans, at: DVec3) -> Option<f64> {
    let over = floors_of(plans).filter(|floor| {
        let low = floor.corners.iter().copied().fold(DVec2::MAX, DVec2::min);
        let high = floor.corners.iter().copied().fold(DVec2::MIN, DVec2::max);
        let at = at.truncate();
        at.cmpge(low).all() && at.cmple(high).all()
    });
    let heights = over.map(|floor| floor.height_at(Surface::Top, at.truncate()) - at.z);
    heights
        .filter(|height| *height >= STOREY)
        .min_by(f64::total_cmp)
}

fn side(args: &Args) -> Option<Side> {
    args.choice("side").map(|side| match side {
        "left" => Side::Left,
        "right" => Side::Right,
        _ => Side::Middle,
    })
}

/// Sets number and size of the steps as far as they are given.
fn set_steps(stair: &mut StairPlan, args: &Args) -> Result<(), CommandError> {
    let one_of_two = |name: &str, en: &str, de: &str| {
        bad(
            name,
            format!("give {en}, not both"),
            format!("Es geht nur eines von beiden: {de}"),
        )
    };
    if args.flag("by_rule") == Some(true) {
        (stair.rises, stair.goings) = (Rises::Auto, Goings::Auto);
    }
    match (args.count("steps"), args.number("rise")) {
        (Some(_), Some(_)) => {
            let (en, de) = ("the number or the rise", "Anzahl oder Steigung");
            return Err(one_of_two("rise", en, de));
        }
        (Some(count), None) => {
            stair.rises = Rises::Count(u32::try_from(count).unwrap_or(u32::MAX));
        }
        (None, Some(rise)) => stair.rises = Rises::Near(rise),
        (None, None) => {}
    }
    match (args.number("going"), args.number("run")) {
        (Some(_), Some(_)) => {
            let (en, de) = ("the going or the run", "Auftritt oder Lauflänge");
            return Err(one_of_two("run", en, de));
        }
        (Some(going), None) => stair.goings = Goings::Size(going),
        (None, Some(run)) => stair.goings = Goings::Run(run),
        (None, None) => {}
    }
    Ok(())
}

/// Refuses values that this form of a stair does not have.
fn only_with(args: &Args, names: &[&str], en: &str, de: &str) -> Result<(), CommandError> {
    match names.iter().find(|name| args.given(name)) {
        Some(name) => Err(bad(
            name,
            format!("goes with {en}"),
            format!("Das geht nur mit {de}"),
        )),
        None => Ok(()),
    }
}

/// Sets the turn of the stair as far as it is given. What is not given stays, also from a landing to winding
/// steps and back.
fn set_form(stair: &mut StairPlan, args: &Args) -> Result<(), CommandError> {
    let (hand, was_half, gap) = match stair.form {
        Form::Straight => (Hand::default(), false, None),
        Form::Landing(turn) => (turn.hand, turn.half, turn.gap),
        Form::Winding(winders) => (winders.hand, winders.half, winders.gap),
    };
    let hand = args.choice("turn").map_or(hand, |hand| match hand {
        "right" => Hand::Right,
        _ => Hand::Left,
    });
    let gap = args.number("gap").or(gap);
    let (landing, winding) = (
        "a landing: form=quarter_landing or form=half_landing",
        "winding steps: form=quarter_winding or form=half_winding",
    );
    let form = args.choice("form");
    let half = form.map_or(was_half, |form| form.starts_with("half"));
    let is = match (form, stair.form) {
        (None, form) => form,
        (Some("quarter_landing" | "half_landing"), Form::Landing(turn)) => Form::Landing(turn),
        (Some("quarter_landing" | "half_landing"), _) => Form::Landing(Turn::default()),
        (Some("quarter_winding" | "half_winding"), Form::Winding(was)) => Form::Winding(was),
        (Some("quarter_winding" | "half_winding"), _) => Form::Winding(Winders::default()),
        (Some(_), _) => Form::Straight,
    };
    stair.form = match is {
        Form::Straight => {
            only_with(
                args,
                &["at", "before"],
                winding,
                "gewendelten Stufen: form=quarter_winding oder form=half_winding",
            )?;
            only_with(
                args,
                &["first"],
                landing,
                "einem Podest: form=quarter_landing oder form=half_landing",
            )?;
            only_with(
                args,
                &["turn", "gap"],
                "a stair that turns: form=quarter_landing, half_landing, quarter_winding or half_winding",
                "einer Treppe, die dreht: form=quarter_landing, half_landing, quarter_winding oder half_winding",
            )?;
            Form::Straight
        }
        Form::Landing(turn) => {
            only_with(
                args,
                &["at", "before"],
                winding,
                "gewendelten Stufen: form=quarter_winding oder form=half_winding",
            )?;
            let first = match args.count("first") {
                Some(first) => Some(u32::try_from(first).unwrap_or(u32::MAX)),
                None if args.flag("by_rule") == Some(true) => None,
                None => turn.first,
            };
            Form::Landing(Turn {
                hand,
                half,
                first,
                gap,
            })
        }
        Form::Winding(winders) => {
            only_with(
                args,
                &["first"],
                landing,
                "einem Podest: form=quarter_landing oder form=half_landing",
            )?;
            let position = args.choice("at").map(|at| match at {
                "start" => Position::Start,
                "end" => Position::End,
                _ => Position::Middle,
            });
            // A length says more than a place.
            let before = args.number("before").map(Position::At);
            Form::Winding(Winders {
                hand,
                half,
                position: before.or(position).unwrap_or(winders.position),
                gap,
            })
        }
    };
    Ok(())
}

type Slot = (&'static str, fn(&mut StairPlan) -> &mut f64);

const LENGTHS: [Slot; 27] = [
    ("width", |stair| &mut stair.rules.width),
    ("string_thickness", |s| &mut s.rules.string_thickness),
    ("margin_above", |stair| &mut stair.rules.margin_above),
    ("margin_below", |stair| &mut stair.rules.margin_below),
    ("housing", |stair| &mut stair.rules.housing),
    ("rest", |stair| &mut stair.rules.rest),
    ("overhang", |stair| &mut stair.rules.overhang),
    ("tread_thickness", |s| &mut s.rules.tread_thickness),
    ("nosing", |stair| &mut stair.rules.nosing),
    ("riser_thickness", |s| &mut s.rules.riser_thickness),
    ("groove", |stair| &mut stair.rules.groove),
    ("exit_rest", |stair| &mut stair.rules.exit_rest),
    ("post", |stair| &mut stair.rules.post),
    ("beam_width", |stair| &mut stair.rules.beam_width),
    ("beam_height", |stair| &mut stair.rules.beam_height),
    ("rail_height", |stair| &mut stair.rules.rail_height),
    ("rail_width", |stair| &mut stair.rules.rail_width),
    ("rail_thickness", |stair| &mut stair.rules.rail_thickness),
    ("baluster", |stair| &mut stair.rules.baluster),
    ("baluster_gap", |stair| &mut stair.rules.baluster_gap),
    ("most_rise", |stair| &mut stair.limits.most_rise),
    ("least_rise", |stair| &mut stair.limits.least_rise),
    ("least_going", |stair| &mut stair.limits.least_going),
    ("least_stride", |stair| &mut stair.limits.least_stride),
    ("most_stride", |stair| &mut stair.limits.most_stride),
    ("least_headroom", |s| &mut s.limits.least_headroom),
    ("ceiling", |stair| &mut stair.limits.ceiling),
];

/// Changes what the stair is made of, as far as it is given.
fn set_rules(stair: &mut StairPlan, args: &Args) -> Result<(), CommandError> {
    for (name, slot) in LENGTHS {
        if let Some(value) = args.number(name) {
            *slot(stair) = value;
        }
    }
    if let Some(width) = args.number("least_width") {
        stair.limits.least_width = width;
    }
    if let Some(going) = args.number("least_inner") {
        stair.limits.least_inner = going;
    }
    if let Some(width) = args.number("string_width") {
        stair.rules.string_width = (width > 0.0).then_some(width);
    }
    if let Some(above) = args.number("post_above") {
        stair.rules.post_above = (above > 0.0).then_some(above);
    }
    if let Some(most) = args.count("most_flight") {
        stair.limits.most_flight = u32::try_from(most).unwrap_or(u32::MAX);
    }
    if let Some(strings) = args.choice("strings") {
        stair.rules.strings = match strings {
            "cut" => Strings::Cut,
            _ => Strings::Closed,
        };
    }
    if let Some(railing) = args.choice("railing") {
        stair.rules.railing = match railing {
            "left" => Railing::Left,
            "right" => Railing::Right,
            "both" => Railing::Both,
            _ => Railing::None,
        };
    }
    if let Some(risers) = args.flag("risers") {
        stair.rules.risers = risers;
    }
    if let Some(exit) = args.flag("exit_tread") {
        stair.rules.exit_tread = exit;
    }
    if let Some(material) = material(args)? {
        material.clone_into(&mut stair.material);
    }
    Ok(())
}

/// What is told of a railing that this command puts on a stair, as far as it does not name the sizes itself.
fn with_railing(rules: &Rules, args: &Args) -> Option<Message> {
    args.choice("railing").filter(|side| *side != "none")?;
    let not_typed = |name: &str, value: f64| (!args.given(name)).then_some(value);
    let gap = not_typed("baluster_gap", rules.baluster_gap).filter(|_| rules.baluster > 0.0);
    doubt(not_typed("rail_height", rules.rail_height), gap)
}

/// Why a new stair cannot be made, and that it is for the sizes of the settings if the program's own would do.
fn because_of_settings(why: CommandError, stair: &StairPlan, args: &Args) -> CommandError {
    let mut other = stair.clone();
    other.rules = Rules::default();
    if set_rules(&mut other, args).is_err() || other.measures().is_err() {
        return why;
    }
    let words = [
        "It is for the sizes of stairs in the settings; with those FratoCAD comes with, this stair works.",
        "Das liegt an den Treppenmaßen aus den Einstellungen; mit den mitgelieferten geht diese Treppe.",
    ];
    usual_stairs::because_of_settings(why, words)
}

/// The numbers of the stairs with their steps and sizes.
fn answer(stairs: &[&StairPlan]) -> Result<Value, CommandError> {
    let mut all = Vec::with_capacity(stairs.len());
    for stair in stairs {
        let mut value = stair.measures().map_err(CommandError::Refused)?;
        value.insert("stair".into(), json!(stair.number));
        all.push(Value::Object(value));
    }
    Ok(match all.len() {
        1 => all.remove(0),
        _ => json!({ "stairs": all }),
    })
}

impl Session {
    /// The stairs a command means: the one with the number, those of the elements, or the only one.
    fn meant_stairs(&self, args: &Args, or_only: bool) -> Result<BTreeSet<u32>, CommandError> {
        let foreign = Message::new(
            "None of the elements belongs to a stair.",
            "Keines der Hölzer gehört zu einer Treppe.",
        );
        self.meant_units(args, "stair", or_only, unknown_stair, foreign)
    }

    fn stair_create(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let start = need(args.vector("start"), "start")?;
        let to = need(args.vector("to"), "to")?;
        let along = along(start.truncate(), to)?;
        let name = name(args)?.unwrap_or_default();
        let usual = self
            .usual::<UsualStairs>()
            .rules(self.usual::<UsualRailings>());
        let told = with_railing(&usual, args);
        let title = Message::new("Make stair", "Treppe erzeugen");
        let mut outcome = self.edit_plans(title, |plans| {
            let language = language(plans, args)?;
            let height = args.number("height");
            let height = height.or_else(|| storey(start.z, Some(to)));
            let height = height.or_else(|| to_floor(plans, start)).ok_or_else(|| {
                bad(
                    "height",
                    "say how high the upper floor lies over the lower one",
                    "Es fehlt die Geschosshöhe von Fußboden bis Fußboden",
                )
            })?;
            let mut stair = StairPlan {
                number: plans.next_number("stair", stairs_of(plans).map(|stair| stair.number)),
                name,
                storey: storey_names::given(args, "storey")?.unwrap_or_default(),
                language,
                start: start.truncate(),
                along,
                side: side(args).unwrap_or_default(),
                bottom: start.z,
                height,
                rises: Rises::default(),
                goings: Goings::default(),
                form: Form::default(),
                rules: usual,
                limits: Limits::default(),
                material: "C24".to_owned(),
            };
            set_steps(&mut stair, args)?;
            set_form(&mut stair, args)?;
            set_rules(&mut stair, args)?;
            let answer = answer(&[&stair]).map_err(|why| because_of_settings(why, &stair, args))?;
            let own = plans.next_id();
            let name = stair.title(language);
            let recipe = Recipe::Stair(Box::new(stair));
            plans.insert(own, Planned { name, recipe });
            Ok(answer)
        })?;
        outcome.notes.extend(told);
        Ok(outcome)
    }

    /// Changes the stairs that are meant as one undo step.
    fn edit_stairs(
        &mut self,
        title: Message,
        meant: &BTreeSet<u32>,
        args: &Args,
        change: impl Fn(&mut StairPlan) -> Result<(), CommandError>,
    ) -> Result<Outcome, CommandError> {
        self.edit_plans(title, |plans| {
            language(plans, args)?;
            change_stairs(plans, |stair| {
                if meant.contains(&stair.number) {
                    change(stair)?;
                }
                Ok(())
            })?;
            let changed = stairs_of(plans).filter(|stair| meant.contains(&stair.number));
            answer(&changed.collect::<Vec<_>>())
        })
    }

    fn stair_edit(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let meant = self.meant_stairs(args, true)?;
        let about = ["elements", "stair"];
        if !args.names().iter().any(|name| !about.contains(name)) {
            return Err(nothing_to_change("height", "die Geschosshöhe"));
        }
        // These cannot be the same for several stairs.
        let of_one = ["name", "start", "to"];
        if let Some(name) = of_one
            .iter()
            .find(|name| args.given(name) && meant.len() > 1)
        {
            return Err(bad(
                name,
                "can only be given for one stair",
                "Das geht nur für eine einzelne Treppe",
            ));
        }
        let name = name(args)?;
        let title = Message::new("Change stair", "Treppe ändern");
        self.edit_stairs(title, &meant, args, |stair| {
            if let Some(name) = &name {
                stair.name.clone_from(name);
            }
            if let Some(start) = args.point_at("start", stair.bottom) {
                (stair.start, stair.bottom) = (start.truncate(), start.z);
            }
            let to = args.point_at("to", stair.bottom);
            if let Some(to) = to {
                stair.along = along(stair.start, to)?;
            }
            let height = args.number("height");
            if let Some(height) = height.or_else(|| storey(stair.bottom, to)) {
                stair.height = height;
            }
            if let Some(side) = side(args) {
                stair.side = side;
            }
            set_steps(stair, args)?;
            set_form(stair, args)?;
            set_rules(stair, args)
        })
    }

    fn stair_parts(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let meant = self.meant_stairs(args, true)?;
        let about = ["elements", "stair", "preset"];
        if !args.names().iter().any(|name| !about.contains(name)) {
            return Err(nothing_to_change("tread_thickness", "die Stufendicke"));
        }
        let title = Message::new("Strings and steps", "Wangen und Stufen");
        let mut outcome = self.edit_stairs(title, &meant, args, |stair| set_rules(stair, args))?;
        let plans = self.history.state().constructions.plans();
        let mut changed = stairs_of(&plans).filter(|stair| meant.contains(&stair.number));
        let told = changed.find_map(|stair| with_railing(&stair.rules, args));
        outcome.notes.extend(told);
        Ok(outcome)
    }

    fn stair_delete(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let meant = self.meant_stairs(args, false)?;
        self.edit_plans(Message::new("Delete stair", "Treppe löschen"), |plans| {
            plans.retain(|_, plan| match &plan.recipe {
                Recipe::Stair(stair) => !meant.contains(&stair.number),
                _ => true,
            });
            Ok(json!({ "stairs": meant }))
        })
    }
}

fn nothing_to_change(name: &str, example: &str) -> CommandError {
    bad(
        name,
        "give at least one thing to change",
        format!("Es fehlt, was sich ändern soll, zum Beispiel {example}"),
    )
}
