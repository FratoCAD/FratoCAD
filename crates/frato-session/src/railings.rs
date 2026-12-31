//! The commands for railings along an edge ("Umwehrungen"): around the opening of a stair, on a gallery, a balcony or a
//! terrace. A railing stays a railing: these commands change its values, and `constructions.rs` lets its parts follow.
//! Specification: `docs/specs/railing.md`.

use std::collections::{BTreeMap, BTreeSet};

use frato_command::{
    Choice, CommandError, CommandGroup, CommandSpec, Fallback, Language, Message, Outcome,
    ParamKind, ParamSpec,
};
use frato_geom::{DVec2, DVec3};
use frato_stair::{GuardError, GuardRules, Hand, Infill, LineEnd, clean_line, inner_hand};
use serde_json::{Value, json};

use crate::commands::{not_available, nothing_selected};
use crate::modules::Module;
use crate::naming;
use crate::onward;
use crate::params::{Args, bad, shorten};
use crate::railing_edge::{Around, railings_of, short};
use crate::railing_plan::{Edge, RailingPlan};
use crate::recipe::{Planned, Plans, Recipe};
use crate::roofs::material;
use crate::session::Session;
use crate::specs::{PRESET, choice, p, spec, t};
use crate::storey_names;
use crate::usual_stairs::{UsualRailings, because_of_settings, doubt, has_gaps};
use crate::walls::{LANGUAGE, NAME, count, count_from_zero, flag, length, name, one_of};

/// How far apart the heights of points on one line may lie, in mm.
const LEVEL: f64 = 0.5;
const MATERIAL_WORD: &str = "C24";
/// As many gaps as `frato-stair` takes.
const MAX_GAPS: usize = 200;
/// The lengths of stock that a handrail can have, in mm.
const STOCK: std::ops::RangeInclusive<f64> = 500.0..=50_000.0;

pub(crate) static MODULE: Module = Module {
    specs: SPECS,
    run: |session, id, args| match id {
        "railing.create" => session.railing_create(args),
        "railing.edit" => session.railing_edit(args),
        "railing.delete" => session.railing_delete(args),
        _ => Err(CommandError::Unknown(id.to_owned())),
    },
    available: |session, id, selection| {
        let all = &session.history.state().constructions;
        let count = all.count(|own| matches!(own, Recipe::Railing(_)));
        if id != "railing.create" && count == 0 {
            return Err(not_available(
                "There is no railing along an edge yet. `guardrail` makes one.",
                "Es gibt noch keine Umwehrung. „umwehrung“ macht eine.",
            ));
        }
        let of_selection = id == "railing.delete" || id == "railing.edit" && count > 1;
        if of_selection && selection && session.selection.is_empty() {
            return Err(nothing_selected());
        }
        Ok(())
    },
};

const SIDES: [Choice; 2] = [
    choice("left", "Left of the line", "Links der Linie"),
    choice("right", "Right of the line", "Rechts der Linie"),
];

const INFILLS: [Choice; 4] = [
    choice("balusters", "Upright balusters", "Senkrechte Stäbe"),
    choice("boards", "Upright boards", "Senkrechte Bretter"),
    choice("rails", "Lying rails", "Liegende Riegel"),
    choice("none", "Nothing", "Nichts"),
];

const OF_RAILING: ParamSpec = p(
    "elements",
    "Parts of the railing",
    "Teile der Umwehrung",
    ParamKind::Elements,
    Fallback::Optional,
);
const RAILING: ParamSpec = count("railing", "Number of the railing", "Nummer der Umwehrung");
const LINE: ParamSpec = p(
    "line",
    "Edge of the floor, from point to point",
    "Kante des Bodens, von Punkt zu Punkt",
    ParamKind::Points,
    Fallback::Optional,
);
const CLOSED: ParamSpec = flag(
    "closed",
    "From the last point back to the first one",
    "Vom letzten Punkt zurück zum ersten",
);
const SIDE: ParamSpec = one_of("side", "The railing stands", "Die Umwehrung steht", &SIDES);
const GAPS: ParamSpec = p(
    "gaps",
    "Gaps, each from and to along the line, for example 2000;2900",
    "Lücken, je von und bis entlang der Linie, zum Beispiel 2000;2900",
    ParamKind::Text,
    Fallback::Optional,
);
const HEIGHT: ParamSpec = length(
    "rail_height",
    "Upper edge of the handrail over the floor",
    "Oberkante des Handlaufs über dem Boden",
);
const INSET: ParamSpec = length(
    "inset",
    "From the edge to the posts",
    "Von der Kante bis zu den Pfosten",
);
const POST: ParamSpec = length("post", "Thickness of posts", "Pfostendicke");
const SPACING: ParamSpec = length(
    "spacing",
    "Largest distance between posts",
    "Größter Abstand der Pfosten",
);
const POSTS: ParamSpec = count_from_zero(
    "posts",
    "Posts in between on each straight piece",
    "Pfosten dazwischen auf jedem geraden Stück",
);
const RAIL_WIDTH: ParamSpec = length(
    "rail_width",
    "Width of the handrail",
    "Breite des Handlaufs",
);
const RAIL_THICKNESS: ParamSpec = length(
    "rail_thickness",
    "Thickness of the handrail",
    "Dicke des Handlaufs",
);
const LONGEST: ParamSpec = length(
    "longest",
    "Longest piece of the handrail",
    "Längstes Stück des Handlaufs",
);
const LOWER_RAIL: ParamSpec = length(
    "lower_rail",
    "Height of the lower rail (0: none)",
    "Höhe des Untergurts (0: keiner)",
);
const LOWER_WIDTH: ParamSpec = length(
    "lower_width",
    "Width of the lower rail",
    "Breite des Untergurts",
);
const LOWER_GAP: ParamSpec = length(
    "lower_gap",
    "From the floor to the lower rail",
    "Vom Boden bis zum Untergurt",
);
const INFILL: ParamSpec = one_of("infill", "Between the posts", "Füllung", &INFILLS);
const BALUSTER: ParamSpec = length(
    "baluster",
    "Thickness of balusters",
    "Dicke der Geländerstäbe",
);
const BALUSTER_GAP: ParamSpec = length(
    "baluster_gap",
    "Most room between balusters or lying rails",
    "Größter Abstand zwischen Stäben oder Riegeln",
);
const BOARD_WIDTH: ParamSpec = length("board_width", "Width of boards", "Brettbreite");
const BOARD_THICKNESS: ParamSpec = length("board_thickness", "Thickness of boards", "Brettdicke");
const BOARD_GAP: ParamSpec = length(
    "board_gap",
    "Most room between boards",
    "Größter Abstand zwischen Brettern",
);
const BAR_HEIGHT: ParamSpec = length(
    "bar_height",
    "Height of lying rails",
    "Höhe der liegenden Riegel",
);
const BAR_WIDTH: ParamSpec = length(
    "bar_width",
    "Thickness of lying rails",
    "Dicke der liegenden Riegel",
);
const MATERIAL: ParamSpec = p(
    "material",
    "Material",
    "Material",
    ParamKind::Text,
    Fallback::Optional,
);

static SPECS: &[CommandSpec] = &[
    spec(
        "railing.create",
        t("guardrail", "umwehrung"),
        t("Railing along an edge", "Umwehrung erzeugen"),
        t(
            "Makes a level railing of posts, handrail, lower rail and balusters along an edge: around the opening through which a stair comes up, or along a line on a gallery, a balcony or a terrace. The sizes are usual ones; how high a railing has to be and whether it holds a person is not looked at. The railing stays a railing: when its values change, its parts follow.",
            "Erzeugt ein waagerechtes Geländer aus Pfosten, Handlauf, Untergurt und Stäben an einer Kante: rund um das Loch, durch das eine Treppe heraufkommt, oder entlang einer Linie auf einer Galerie, einem Balkon oder einer Terrasse. Die Maße sind übliche Werte; wie hoch eine Umwehrung sein muss und ob sie einen Menschen hält, prüft das Programm nicht. Die Umwehrung bleibt eine Umwehrung: Ändern sich ihre Werte, folgen die Teile.",
        ),
        CommandGroup::Create,
        None,
        &[
            LINE,
            count(
                "stair",
                "Around the opening of the stair with this number",
                "Um die Öffnung der Treppe mit dieser Nummer",
            ),
            GAPS,
            SIDE,
            CLOSED,
            HEIGHT,
            INFILL,
            INSET,
            POST,
            SPACING,
            POSTS,
            RAIL_WIDTH,
            RAIL_THICKNESS,
            LONGEST,
            LOWER_RAIL,
            LOWER_WIDTH,
            LOWER_GAP,
            BALUSTER,
            BALUSTER_GAP,
            BOARD_WIDTH,
            BOARD_THICKNESS,
            BOARD_GAP,
            BAR_HEIGHT,
            BAR_WIDTH,
            MATERIAL,
            NAME,
            storey_names::STOREY,
            LANGUAGE,
            PRESET,
        ],
    ),
    spec(
        "railing.edit",
        t("guardraildata", "umwehrungsdaten"),
        t("Change railing along an edge", "Umwehrung ändern"),
        t(
            "Changes line, gaps, height, posts, rails, infill or name of a railing along an edge, or puts it around the opening of its stair again; whatever is not given stays. The parts follow, but what was changed on them by hand stays.",
            "Ändert Linie, Lücken, Höhe, Pfosten, Gurte, Füllung oder Namen einer Umwehrung oder stellt sie neu um die Öffnung ihrer Treppe; was nicht angegeben ist, bleibt. Die Teile folgen, von Hand Geändertes bleibt.",
        ),
        CommandGroup::Modify,
        None,
        &[
            OF_RAILING,
            HEIGHT,
            INFILL,
            flag(
                "from_stair",
                "Around the opening of its stair again",
                "Neu um die Öffnung ihrer Treppe",
            ),
            LINE,
            GAPS,
            SIDE,
            CLOSED,
            length("level", "Height of the floor", "Höhe des Bodens"),
            INSET,
            POST,
            SPACING,
            POSTS,
            RAIL_WIDTH,
            RAIL_THICKNESS,
            LONGEST,
            LOWER_RAIL,
            LOWER_WIDTH,
            LOWER_GAP,
            BALUSTER,
            BALUSTER_GAP,
            BOARD_WIDTH,
            BOARD_THICKNESS,
            BOARD_GAP,
            BAR_HEIGHT,
            BAR_WIDTH,
            MATERIAL,
            NAME,
            LANGUAGE,
            RAILING,
        ],
    ),
    spec(
        "railing.delete",
        t("removeguardrail", "umwehrungweg"),
        t("Delete railing along an edge", "Umwehrung löschen"),
        t(
            "Deletes a railing along an edge with all its parts.",
            "Löscht eine Umwehrung mit allen Teilen.",
        ),
        CommandGroup::Edit,
        None,
        &[OF_RAILING, RAILING],
    ),
];

type Slot = (&'static str, fn(&mut GuardRules) -> &mut f64);

const LENGTHS: [Slot; 16] = [
    ("rail_height", |rules| &mut rules.height),
    ("inset", |rules| &mut rules.inset),
    ("post", |rules| &mut rules.post),
    ("rail_width", |rules| &mut rules.rail_width),
    ("rail_thickness", |rules| &mut rules.rail_thickness),
    ("longest", |rules| &mut rules.longest),
    ("lower_rail", |rules| &mut rules.lower_rail),
    ("lower_width", |rules| &mut rules.lower_width),
    ("lower_gap", |rules| &mut rules.lower_gap),
    ("baluster", |rules| &mut rules.baluster),
    ("baluster_gap", |rules| &mut rules.baluster_gap),
    ("board_width", |rules| &mut rules.board_width),
    ("board_thickness", |rules| &mut rules.board_thickness),
    ("board_gap", |rules| &mut rules.board_gap),
    ("bar_height", |rules| &mut rules.bar_height),
    ("bar_width", |rules| &mut rules.bar_width),
];

/// Changes what the railing is made of, as far as it is given.
fn set_rules(rules: &mut GuardRules, args: &Args) -> Result<(), CommandError> {
    for (name, slot) in LENGTHS {
        if let Some(value) = args.number(name) {
            *slot(rules) = value;
        }
    }
    match (args.number("spacing"), args.count("posts")) {
        (Some(_), Some(_)) => {
            return Err(bad(
                "posts",
                "give the distance or the number of the posts, not both",
                "Es geht nur eines von beiden: Abstand oder Anzahl der Pfosten",
            ));
        }
        (Some(spacing), None) => (rules.spacing, rules.posts) = (spacing, None),
        (None, Some(posts)) => rules.posts = Some(u32::try_from(posts).unwrap_or(u32::MAX)),
        (None, None) => {}
    }
    if let Some(infill) = args.choice("infill") {
        rules.infill = match infill {
            "boards" => Infill::Boards,
            "rails" => Infill::Rails,
            "none" => Infill::None,
            _ => Infill::Balusters,
        };
    }
    Ok(())
}

/// The sizes that a new railing would not have without a word, as one types them behind a line, each with a blank before it.
fn unusual(rules: &GuardRules, usual: &GuardRules) -> Message {
    let (mut own, mut usual) = (*rules, *usual);
    let mut text = Message::new("", "");
    let mut add = |name: &str, value: &dyn Fn(Language) -> String| {
        for (line, language) in [
            (&mut text.en, Language::English),
            (&mut text.de, Language::German),
        ] {
            let value = Value::String(value(language));
            *line += " ";
            *line += &onward::named("railing.create", name, &value, language);
        }
    };
    for (name, slot) in LENGTHS {
        let (own, usual) = (*slot(&mut own), *slot(&mut usual));
        if own != usual {
            add(name, &|language| short(own, language));
        }
    }
    match own.posts {
        Some(posts) => add("posts", &|_| posts.to_string()),
        None if own.spacing != usual.spacing => {
            add("spacing", &|language| short(own.spacing, language));
        }
        None => {}
    }
    let infill = match own.infill {
        Infill::Balusters => return text,
        Infill::Boards => "boards",
        Infill::Rails => "rails",
        Infill::None => "none",
    };
    add("infill", &|_| infill.to_owned());
    text
}

/// How far along the line something lies now that lay at the same place along the old one, further than it was: as long as a
/// side that was put in front of it. None if no side of both runs over the same piece.
fn put_in_front(was: &Edge, is: &Edge) -> Option<f64> {
    let sides = |edge: &Edge| {
        let mut before = 0.0;
        let pieces = edge.line.iter().zip(edge.line.iter().skip(1));
        let pieces = pieces.map(|(from, to)| {
            let own = (*from, *to, before);
            before += from.distance(*to);
            own
        });
        pieces.collect::<Vec<_>>()
    };
    let is = sides(is);
    sides(was).into_iter().find_map(|(from, to, before)| {
        let way = (to - from).normalize_or_zero();
        is.iter().find_map(|(first, last, now)| {
            let off = |at: &DVec2| (way.perp_dot(*at - from).abs(), way.dot(*at - from));
            let ((aside, begin), (askew, end)) = (off(first), off(last));
            let runs_over = end.min(from.distance(to)) - begin.max(0.0) > LEVEL;
            (aside.max(askew) < LEVEL && runs_over).then_some(now - begin - before)
        })
    })
}

/// Drops the gaps that do not fit the railing, and says which.
fn drop_misfits(railing: &mut RailingPlan, was: &[[f64; 2]], notes: &mut Vec<Message>) {
    let mut alone = railing.clone();
    let mut gone = Vec::new();
    let mut fits = Vec::new();
    for (gap, was) in railing.gaps.iter().zip(was) {
        alone.gaps = vec![*gap];
        if alone.is_gap_misplaced() {
            gone.push(*was);
        } else {
            fits.push(*gap);
        }
    }
    railing.gaps = fits;
    if !gone.is_empty() {
        notes.push(gaps_gone(&gone));
    }
}

/// Says which gaps do not go along with the line.
fn gaps_gone(gone: &[[f64; 2]]) -> Message {
    let list = |language| {
        let pairs = gone
            .iter()
            .map(|pair| pair.map(|at| short(at, language)).join(";"));
        pairs.collect::<Vec<_>>().join(" ")
    };
    let (en, de) = (list(Language::English), list(Language::German));
    Message::new(
        format!(
            "The line has other lengths now, so these gaps are gone: {en}. `gaps=` sets new ones."
        ),
        format!(
            "Die Linie hat jetzt andere Längen, darum sind diese Lücken weg: {de}. „lücken=“ setzt neue."
        ),
    )
}

fn side(args: &Args) -> Option<Hand> {
    args.choice("side").map(|side| match side {
        "right" => Hand::Right,
        _ => Hand::Left,
    })
}

/// Reads pairs of distances such as `2000;2900 4000;4900`; an empty text or `none` leaves no gap.
fn gaps(args: &Args) -> Result<Option<Vec<[f64; 2]>>, CommandError> {
    let Some(text) = args.text("gaps").map(str::trim) else {
        return Ok(None);
    };
    if ["none", "keine", "0"].contains(&text.to_lowercase().as_str()) {
        return Ok(Some(Vec::new()));
    }
    let read = |pair: &str| -> Option<[f64; 2]> {
        let (from, to) = pair.split_once(';')?;
        let number = |text: &str| {
            let value: Option<f64> = text.replace(',', ".").parse().ok();
            value.filter(|value| value.is_finite())
        };
        Some([number(from)?, number(to)?])
    };
    let mut gaps = Vec::new();
    for pair in text.split_whitespace() {
        let gap = read(pair).ok_or_else(|| {
            let pair = shorten(pair);
            bad(
                "gaps",
                format!("{pair:?} is not a gap like 2000;2900; several stand in quotes with a blank between them"),
                format!("„{pair}“ ist keine Lücke wie 2000;2900; mehrere stehen in Anführungszeichen mit einem Leerzeichen dazwischen"),
            )
        })?;
        if gaps.len() == MAX_GAPS {
            return Err(bad(
                "gaps",
                format!("takes at most {MAX_GAPS} gaps"),
                format!("Höchstens {MAX_GAPS} Lücken sind möglich"),
            ));
        }
        gaps.push(gap);
    }
    Ok(Some(gaps))
}

fn refused(name: &str, error: &GuardError) -> CommandError {
    let (en, de) = (error.to_string(), error.german());
    bad(name, en, de.trim_end_matches('.').to_owned())
}

/// Where a railing along these points stands; none if no line is given.
fn typed(args: &Args) -> Result<Option<Edge>, CommandError> {
    let Some(points) = args.points("line") else {
        return Ok(None);
    };
    let bottom = points.first().map_or(0.0, |point| point.z);
    if points.iter().any(|point| (point.z - bottom).abs() > LEVEL) {
        return Err(bad(
            "line",
            "all points have to lie at one height",
            "Alle Punkte müssen auf einer Höhe liegen",
        ));
    }
    let points: Vec<DVec2> = points
        .iter()
        .map(|point: &DVec3| point.truncate())
        .collect();
    let closed = args.flag("closed").unwrap_or(false);
    let (line, closed) = clean_line(&points, closed).map_err(|error| refused("line", &error))?;
    let side = side(args).unwrap_or_else(|| inner_hand(&line, closed));
    Ok(Some(Edge {
        line,
        closed,
        bottom,
        side,
        ends: [LineEnd::Post; 2],
    }))
}

/// Refuses what only a line of its own has.
fn only_with_line(args: &Args) -> Result<(), CommandError> {
    let both = |name: &&&str| args.given(name);
    match ["line", "side", "closed", "level"].iter().find(both) {
        Some(name) => Err(bad(
            name,
            "does not go with the opening of a stair; that says where the railing stands",
            "Das geht nicht zusammen mit der Öffnung einer Treppe; die sagt schon, wo die Umwehrung steht",
        )),
        None => Ok(()),
    }
}

/// The numbers of the railings with their sizes.
fn answer(railings: &[&RailingPlan]) -> Result<Value, CommandError> {
    let mut all = Vec::with_capacity(railings.len());
    for railing in railings {
        let mut value = railing.measures().map_err(CommandError::Refused)?;
        value.insert("railing".into(), json!(railing.number));
        all.push(Value::Object(value));
    }
    Ok(match all.len() {
        1 => all.remove(0),
        _ => json!({ "railings": all }),
    })
}

fn unknown_railing(number: u32) -> CommandError {
    bad(
        "railing",
        format!("there is no railing {number}"),
        format!("Es gibt keine Umwehrung {number}"),
    )
}

/// Gives a railing the values that the command names. `plans` are those before the change; what it says goes to `notes`.
fn changed(
    was: &RailingPlan,
    plans: &Plans,
    args: &Args,
    usual: &GuardRules,
    notes: &mut Vec<Message>,
) -> Result<RailingPlan, CommandError> {
    let mut railing = was.clone();
    set_rules(&mut railing.rules, args)?;
    if let Some(material) = material(args)? {
        material.clone_into(&mut railing.material);
    }
    let around = |rules: &GuardRules| {
        let stair = was.stair?;
        Some(Around::of(plans, stair, rules))
    };
    let mut is_new_line = false;
    if args.flag("from_stair") == Some(true) {
        only_with_line(args)?;
        let around = around(&railing.rules).ok_or_else(|| {
            bad(
                "from_stair",
                "this railing was made along a line; make a new one with `guardrail stair=…`",
                "Diese Umwehrung gehört zu keiner Treppe; „umwehrung treppe=…“ macht eine neue",
            )
        })?;
        let around = around.map_err(CommandError::Refused)?;
        notes.extend(around.notes(&unusual(&railing.rules, usual)));
        railing.edge = around.edge;
        is_new_line = true;
    } else if let Some(edge) = typed(args)? {
        (railing.edge, railing.stair) = (edge, None);
        is_new_line = true;
    } else {
        if args.flag("from_stair") == Some(false) {
            railing.stair = None;
        }
        // Around an opening its ends follow from the sizes as well, as long as it stands as it did when it was made.
        let as_made = around(&was.rules).and_then(Result::ok);
        if railing.rules != was.rules
            && as_made.is_some_and(|around| around.edge.is_like(&was.edge))
            && let Some(Ok(around)) = around(&railing.rules)
        {
            let shift = put_in_front(&was.edge, &around.edge).unwrap_or(0.0);
            for place in railing.gaps.iter_mut().flatten() {
                *place += shift;
            }
            railing.edge = around.edge;
            if !args.given("gaps") {
                drop_misfits(&mut railing, &was.gaps, notes);
            }
        }
        if let Some(closed) = args.flag("closed") {
            let cleaned = clean_line(&railing.edge.line, closed);
            let (line, _) = cleaned.map_err(|error| refused("closed", &error))?;
            railing.edge.line = line;
            if closed != railing.edge.closed {
                (railing.edge.closed, railing.edge.ends) = (closed, [LineEnd::Post; 2]);
            }
        }
        if let Some(side) = side(args) {
            railing.edge.side = side;
        }
    }
    if let Some(level) = args.number("level") {
        railing.edge.bottom = level;
    }
    if let Some(gaps) = gaps(args)? {
        railing.gaps = gaps;
    } else if is_new_line && !railing.gaps.is_empty() && !railing.edge.runs_like(&was.edge) {
        notes.push(gaps_gone(&railing.gaps));
        railing.gaps.clear();
    }
    Ok(railing)
}

impl Session {
    fn meant_railings(&self, args: &Args, or_only: bool) -> Result<BTreeSet<u32>, CommandError> {
        let foreign = Message::new(
            "None of the elements belongs to a railing along an edge.",
            "Keines der Hölzer gehört zu einer Umwehrung.",
        );
        self.meant_units(args, "railing", or_only, unknown_railing, foreign)
    }

    /// How long a handrail of this material is at most without a word: the longest length in stock that `longest` may be.
    fn longest_rail_in_stock(&self, material: &str) -> Result<Option<f64>, CommandError> {
        let (stock, _) = self.stock_of(material)?;
        let lengths = stock.iter().map(|stock| stock.length);
        Ok(lengths.filter(|own| STOCK.contains(own)).reduce(f64::max))
    }

    /// What a railing is made of that is typed as a line alone, without a material.
    fn usual_rules(&self) -> Result<GuardRules, CommandError> {
        let mut rules = self.usual::<UsualRailings>().rules();
        let longest = self.longest_rail_in_stock(MATERIAL_WORD)?;
        rules.longest = longest.unwrap_or(rules.longest);
        Ok(rules)
    }

    fn railing_create(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let name = name(args)?.unwrap_or_default();
        let material = material(args)?.unwrap_or(MATERIAL_WORD).to_owned();
        let usual = self.usual_rules()?;
        let mut rules = self.usual::<UsualRailings>().rules();
        let longest = self.longest_rail_in_stock(&material)?;
        rules.longest = longest.unwrap_or(rules.longest);
        let mut delivered = GuardRules {
            longest: rules.longest,
            ..GuardRules::default()
        };
        set_rules(&mut rules, args)?;
        set_rules(&mut delivered, args)?;
        // Whoever types a size knows it.
        let from_settings = |name: &str, value: f64| (!args.given(name)).then_some(value);
        let gap = from_settings("baluster_gap", rules.baluster_gap).filter(|_| has_gaps(&rules));
        let doubt = doubt(from_settings("rail_height", rules.height), gap);
        let stair = args
            .count("stair")
            .map(|stair| u32::try_from(stair).unwrap_or(u32::MAX));
        if stair.is_some() {
            only_with_line(args)?;
        }
        let gaps = gaps(args)?.unwrap_or_default();
        let line = typed(args)?;
        let title = Message::new("Railing along an edge", "Umwehrung erzeugen");
        let mut notes = Vec::new();
        let mut outcome = self.edit_plans(title, |plans| {
            let present = railings_of(plans).next().map(|railing| railing.language);
            let language = args.language().or(present);
            let language = language.or_else(|| naming::present(plans));
            let storey = storey_names::given(args, "storey")?.unwrap_or_default();
            let number = plans.next_number("railing", railings_of(plans).map(|railing| railing.number));
            let made = |rules: &GuardRules| {
                let (edge, notes) = match (&line, stair) {
                    (Some(line), _) => (line.clone(), Vec::new()),
                    (None, Some(stair)) => {
                        let around = Around::of(plans, stair, rules).map_err(CommandError::Refused)?;
                        let notes = around.notes(&unusual(rules, &usual));
                        (around.edge, notes)
                    }
                    (None, None) => {
                        return Err(bad(
                            "line",
                            "say where the railing stands: points along the edge, or `stair=1` for the opening of a stair",
                            "Es fehlt, wo die Umwehrung steht: Punkte entlang der Kante oder „treppe=1“ für die Öffnung einer Treppe",
                        ));
                    }
                };
                let railing = RailingPlan {
                    number,
                    name: name.clone(),
                    storey: storey.clone(),
                    language: language.unwrap_or_default(),
                    edge,
                    stair,
                    gaps: gaps.clone(),
                    rules: *rules,
                    material: material.clone(),
                };
                let answer = answer(&[&railing])?;
                Ok((railing, answer, notes))
            };
            let (railing, answer, own_notes) = made(&rules).map_err(|why| match made(&delivered) {
                Ok(_) => because_of_settings(
                    why,
                    [
                        "It is for the sizes of railings in the settings; with those FratoCAD comes with, this railing works.",
                        "Das liegt an den Maßen für Umwehrungen aus den Einstellungen; mit den mitgelieferten geht diese Umwehrung.",
                    ],
                ),
                Err(_) => why,
            })?;
            notes = own_notes;
            let own = plans.next_id();
            let name = railing.title(railing.language);
            let recipe = Recipe::Railing(Box::new(railing));
            plans.insert(own, Planned { name, recipe });
            Ok(answer)
        })?;
        outcome.notes.extend(notes);
        outcome.notes.extend(doubt);
        Ok(outcome)
    }

    fn railing_edit(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let meant = self.meant_railings(args, true)?;
        let about = ["elements", "railing"];
        if !args.names().iter().any(|name| !about.contains(name)) {
            return Err(bad(
                "rail_height",
                "give at least one thing to change",
                "Es fehlt, was sich ändern soll, zum Beispiel die Höhe",
            ));
        }
        // These cannot be the same for several railings.
        let of_one = ["name", "line"];
        let several = of_one.iter().find(|name| args.given(name));
        if let Some(name) = several.filter(|_| meant.len() > 1) {
            return Err(bad(
                name,
                "can only be given for one railing",
                "Das geht nur für eine einzelne Umwehrung",
            ));
        }
        let name = name(args)?;
        let usual = self.usual_rules()?;
        let mut notes = Vec::new();
        let mut told = None;
        let title = Message::new("Change railing along an edge", "Umwehrung ändern");
        let mut outcome = self.edit_plans(title, |plans| {
            let mut new: BTreeMap<u32, RailingPlan> = BTreeMap::new();
            for was in railings_of(plans).filter(|own| meant.contains(&own.number)) {
                let mut railing = changed(was, plans, args, &usual, &mut notes)?;
                // The gap had no meaning before, so nobody was told of it.
                let is_new = has_gaps(&railing.rules) && !has_gaps(&was.rules);
                if is_new && told.is_none() && !args.given("baluster_gap") {
                    told = doubt(None, Some(railing.rules.baluster_gap));
                }
                if let Some(name) = &name {
                    railing.name.clone_from(name);
                }
                railing.language = args.language().unwrap_or(railing.language);
                new.insert(railing.number, railing);
            }
            for planned in plans.values_mut() {
                if let Recipe::Railing(railing) = &mut planned.recipe
                    && let Some(now) = new.get(&railing.number)
                {
                    planned.name = now.title(now.language);
                    **railing = now.clone();
                }
            }
            answer(&new.values().collect::<Vec<_>>())
        })?;
        outcome.notes.extend(notes);
        outcome.notes.extend(told);
        Ok(outcome)
    }

    fn railing_delete(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let meant = self.meant_railings(args, false)?;
        let title = Message::new("Delete railing along an edge", "Umwehrung löschen");
        self.edit_plans(title, |plans| {
            plans.retain(|_, plan| match &plan.recipe {
                Recipe::Railing(railing) => !meant.contains(&railing.number),
                _ => true,
            });
            Ok(json!({ "railings": meant }))
        })
    }
}
