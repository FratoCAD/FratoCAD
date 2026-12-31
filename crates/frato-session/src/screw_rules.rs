//! The values of the rules by which elements are screwed together, for `detail.rule` and for `wall.screws`, which changes
//! them at walls and reads them back. Specification: `docs/specs/element-screws.md`, section 2.

use std::collections::{BTreeMap, BTreeSet};

use frato_command::{
    Choice, CommandError, CommandGroup, CommandSpec, Fallback, Language, Message, Outcome,
    ParamKind, ParamSpec, plural,
};
use frato_wall::{Details, ScrewBore, ScrewHead, ScrewRule, Situation};
use serde_json::{Map, Value, json};

use crate::boards::short;
use crate::commands::not_available;
use crate::constructions::{Change, rework};
use crate::detail_groups::{note_changed, situation_key, situation_name, situation_of};
use crate::doc::Doc;
use crate::element_screws::{Placed, RowState, ScrewRow, base_of, say_stays, walls_in, worked};
use crate::fasteners::SCREW_HEADS;
use crate::group_again::note_screws;
use crate::modules::Module;
use crate::params::{Args, bad};
use crate::recipe::Recipe;
use crate::screw_remarks::{Remark, said_about, sums, wall_name};
use crate::session::Session;
use crate::specs::{ELEMENTS, choice, p, spec, t};
use crate::walls::{Otherwise, WALLS, count, flag, length, one_of, plans_mut};

pub(crate) static MODULE: Module = Module {
    specs: SPECS,
    run: |session, id, args| match id {
        "wall.screws" => session.wall_screws(args),
        _ => Err(CommandError::Unknown(id.to_owned())),
    },
    available: |session, _, _| {
        let all = &session.history.state().constructions;
        match all.count(|own| matches!(own, Recipe::Walls(_))) {
            0 => Err(not_available(
                "There are no walls yet.",
                "Es gibt noch keine Wände.",
            )),
            _ => Ok(()),
        }
    },
};

/// The situations at which elements can be screwed together, in the order of [`ScrewRule::situations`].
static SCREWED: [Choice; 7] = [
    choice("joint", "Joint between elements", "Elementstoß"),
    choice("corner", "Corner", "Ecke"),
    choice("inner_corner", "Inner corner", "Innenecke"),
    choice("tee", "Wall at a wall", "T-Stoß"),
    choice("foot", "Foot", "Wandfuß"),
    choice("on_wall", "Wall on a wall", "Wand auf Wand"),
    choice("head", "Head", "Wandkopf"),
];
static FROM: [Choice; 2] = [
    choice("usual", "The usual side", "Übliche Seite"),
    choice("other", "The other side", "Andere Seite"),
];
static BORES: [Choice; 3] = [
    choice("none", "None", "Keine"),
    choice("first", "First timber", "Erstes Holz"),
    choice("both", "Both timbers", "Beide Hölzer"),
];
static MADE: [Choice; 2] = [
    choice("site", "On the building site", "Auf der Baustelle"),
    choice("workshop", "In the workshop", "In der Werkstatt"),
];

pub(crate) const SCREW: ParamSpec = p(
    "screw",
    "Screw between elements, such as 8 or 8x110 (“usual” for the preset, “none” for none)",
    "Schraube zwischen Elementen, etwa 8 oder 8x110 („üblich“ für die Vorgabe, „ohne“ für keine)",
    ParamKind::Text,
    Fallback::Optional,
);
pub(crate) const SCREW_HEAD: ParamSpec = one_of(
    "screw_head",
    "Head of the screw",
    "Schraubenkopf",
    &SCREW_HEADS,
);
pub(crate) const SCREW_SPACING: ParamSpec = length(
    "screw_spacing",
    "Largest spacing of the screws",
    "Größter Schraubenabstand",
);
pub(crate) const SCREW_ENDS: ParamSpec = length(
    "screw_ends",
    "First screw from the end",
    "Erste Schraube vom Ende",
);
pub(crate) const SCREW_ROWS: ParamSpec = count(
    "screw_rows",
    "Rows of screws (1 or 2)",
    "Schraubenreihen (1 oder 2)",
);
pub(crate) const SCREW_STAGGERED: ParamSpec = flag(
    "screw_staggered",
    "Second row between the screws of the first",
    "Zweite Reihe versetzt",
);
pub(crate) const SCREW_FROM: ParamSpec =
    one_of("screw_from", "Screwed from", "Geschraubt von", &FROM);
pub(crate) const SCREW_BORE: ParamSpec =
    one_of("screw_bore", "Bored for the screws", "Vorgebohrt", &BORES);
pub(crate) const SCREW_MADE: ParamSpec =
    one_of("screw_made", "Screwed together", "Verschraubt wird", &MADE);

/// The names of the values above.
pub(crate) const VALUES: [&str; 9] = [
    SCREW.name,
    SCREW_HEAD.name,
    SCREW_SPACING.name,
    SCREW_ENDS.name,
    SCREW_ROWS.name,
    SCREW_STAGGERED.name,
    SCREW_FROM.name,
    SCREW_BORE.name,
    SCREW_MADE.name,
];

static SPECS: &[CommandSpec] = &[spec(
    "wall.screws",
    t("elementscrews", "elementschrauben"),
    t("Screw elements together", "Elemente verschrauben"),
    t(
        "Sets by which rule the elements of walls are screwed to each other, at corners, at other walls and to the floor above, and at joints, floors and walls below if these are named. The screws follow the timbers. All values are presets and prove nothing. Without a value it says what there is; `follow` gives rows that were changed or deleted by hand back to the rule. Without elements, all walls are meant.",
        "Legt fest, nach welcher Regel die Elemente von Wänden miteinander verschraubt werden: an Ecken, an anderen Wänden und mit der Decke darüber, an Elementstößen, auf Decken und auf Wänden nur, wenn sie genannt sind. Die Schrauben folgen den Hölzern. Alle Werte sind Vorgaben und kein Nachweis. Ohne einen Wert sagt der Befehl, was es gibt; `follow` gibt von Hand geänderte oder gelöschte Reihen wieder der Regel. Ohne Hölzer sind alle Wände gemeint.",
    ),
    CommandGroup::Modify,
    None,
    &[
        ELEMENTS,
        WALLS,
        one_of(
            "situation",
            "Situation (without one all that get screws by preset or have a rule)",
            "Stelle (ohne sie alle, die nach Vorgabe Schrauben bekommen oder eine Regel haben)",
            &SCREWED,
        ),
        SCREW,
        SCREW_HEAD,
        SCREW_SPACING,
        SCREW_ENDS,
        SCREW_ROWS,
        SCREW_STAGGERED,
        SCREW_FROM,
        SCREW_BORE,
        SCREW_MADE,
        flag("follow", "Follow the rule again", "Wieder der Regel folgen"),
        p(
            "joint",
            "Only this row",
            "Nur diese Reihe",
            ParamKind::Joint,
            Fallback::Optional,
        ),
    ],
)];

// ---- the values ----

/// What `screw` says.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Screw {
    /// No rule.
    None,
    /// As the preset has it.
    Usual,
    Size(f64, Option<f64>),
}

pub(crate) fn screw_of(text: &str) -> Option<Screw> {
    let text = text.trim().to_lowercase().replace(',', ".");
    match text.as_str() {
        "none" | "no" | "ohne" | "keine" | "nein" => return Some(Screw::None),
        "usual" | "preset" | "üblich" | "ueblich" | "vorgabe" => return Some(Screw::Usual),
        _ => {}
    }
    let size = |text: &str| {
        text.trim()
            .parse::<f64>()
            .ok()
            .filter(|own| own.is_finite())
    };
    match text.split_once(['x', '×']) {
        Some((diameter, length)) => Some(Screw::Size(size(diameter)?, Some(size(length)?))),
        None => Some(Screw::Size(size(&text)?, None)),
    }
}

/// The values that somebody gave for rules, each within its limits.
pub(crate) struct Given<'a> {
    screw: Option<Screw>,
    args: &'a Args,
}

pub(crate) fn within(name: &str, value: f64, (low, high): (f64, f64)) -> Result<(), CommandError> {
    if (low..=high).contains(&value) {
        return Ok(());
    }
    let (low, high) = (
        short(low, Language::English),
        short(high, Language::English),
    );
    Err(bad(
        name,
        format!("must be from {low} to {high}"),
        format!("möglich ist {low} bis {high}"),
    ))
}

impl<'a> Given<'a> {
    /// Refuses what is outside its limits.
    pub fn of(args: &'a Args) -> Result<Self, CommandError> {
        let screw = args.text(SCREW.name).map(|text| {
            screw_of(text).ok_or_else(|| {
                bad(
                    SCREW.name,
                    "write it like 8 or 8x110, “usual” for the preset or “none” for no screws",
                    "So schreiben wie 8 oder 8x110, „üblich“ für die Vorgabe oder „ohne“ für keine Schrauben",
                )
            })
        });
        let screw = screw.transpose()?;
        if let Some(Screw::Size(diameter, length)) = screw {
            within(SCREW.name, diameter, ScrewRule::DIAMETERS)?;
            if let Some(length) = length {
                within(SCREW.name, length, ScrewRule::LENGTHS)?;
            }
        }
        for (name, limits) in [
            (SCREW_SPACING.name, ScrewRule::SPACINGS),
            (SCREW_ENDS.name, ScrewRule::ENDS),
        ] {
            if let Some(value) = args.number(name) {
                within(name, value, limits)?;
            }
        }
        if let Some(rows) = args.count(SCREW_ROWS.name) {
            within(SCREW_ROWS.name, rows as f64, (1.0, 2.0))?;
        }
        Ok(Self { screw, args })
    }

    pub fn is_any(&self) -> bool {
        VALUES.iter().any(|name| self.args.given(name))
    }

    fn is_none(&self) -> bool {
        self.screw == Some(Screw::None)
    }

    /// Changes the rule for a situation. What is not given stays, or is as the preset has it.
    pub fn change(&self, details: &mut Details, situation: Situation) {
        let Some(preset) = ScrewRule::preset(situation).filter(|_| self.is_any()) else {
            return;
        };
        if self.is_none() {
            details.screws.remove(&situation);
            return;
        }
        let rule = details.screws.entry(situation).or_insert(preset);
        match self.screw {
            Some(Screw::Size(diameter, length)) => {
                (rule.diameter, rule.length) = (diameter, length);
            }
            Some(Screw::Usual) => {
                (rule.diameter, rule.length) = (preset.diameter, preset.length);
                rule.head = preset.head;
            }
            Some(Screw::None) | None => {}
        }
        let args = self.args;
        match args.choice(SCREW_HEAD.name) {
            Some("flange") => rule.head = ScrewHead::Flange,
            Some(_) => rule.head = ScrewHead::Countersunk,
            None => {}
        }
        if let Some(spacing) = args.number(SCREW_SPACING.name) {
            rule.spacing = spacing;
        }
        if let Some(ends) = args.number(SCREW_ENDS.name) {
            rule.ends = ends;
        }
        if let Some(rows) = args.count(SCREW_ROWS.name) {
            rule.rows = if rows > 1 { 2 } else { 1 };
        }
        if let Some(is_staggered) = args.flag(SCREW_STAGGERED.name) {
            rule.is_staggered = is_staggered;
        }
        if let Some(from) = args.choice(SCREW_FROM.name) {
            rule.is_from_other = from == "other";
        }
        match args.choice(SCREW_BORE.name) {
            Some("none") => rule.bore = Some(ScrewBore::None),
            Some("first") => rule.bore = Some(ScrewBore::First),
            Some(_) => rule.bore = Some(ScrewBore::Both),
            None => {}
        }
        if let Some(made) = args.choice(SCREW_MADE.name) {
            rule.is_in_workshop = made == "workshop";
        }
    }
}

/// The values of a rule as the commands take them.
pub(crate) fn written(rule: &ScrewRule) -> Map<String, Value> {
    let size = |value: f64| {
        let text = format!("{value:.2}");
        text.trim_end_matches('0').trim_end_matches('.').to_owned()
    };
    let screw = match rule.length {
        Some(length) => format!("{}x{}", size(rule.diameter), size(length)),
        None => size(rule.diameter),
    };
    let head = match rule.head {
        ScrewHead::Countersunk => "countersunk",
        ScrewHead::Flange => "flange",
    };
    let bore = match rule.bore() {
        ScrewBore::None => "none",
        ScrewBore::First => "first",
        ScrewBore::Both => "both",
    };
    let is_other = rule.is_from_other;
    let values = [
        (SCREW, json!(screw)),
        (SCREW_HEAD, json!(head)),
        (SCREW_SPACING, json!(rule.spacing)),
        (SCREW_ENDS, json!(rule.ends)),
        (SCREW_ROWS, json!(rule.rows)),
        (SCREW_STAGGERED, json!(rule.is_staggered)),
        (SCREW_FROM, json!(if is_other { "other" } else { "usual" })),
        (SCREW_BORE, json!(bore)),
        (
            SCREW_MADE,
            json!(if rule.is_in_workshop {
                "workshop"
            } else {
                "site"
            }),
        ),
    ];
    let values = values.into_iter();
    values
        .map(|(own, value)| (own.name.to_owned(), value))
        .collect()
}

// ---- the command ----

/// Which rows a command is about.
struct Meant {
    walls: BTreeSet<u32>,
    situation: Option<Situation>,
    /// Without elements and without a wall all of them are meant.
    is_all: bool,
}

impl Meant {
    fn has(&self, key: &str, situation: Situation) -> bool {
        let is_own = self.situation.is_none_or(|own| own == situation);
        let walls = walls_in(key).unwrap_or_default();
        is_own && walls.iter().any(|wall| self.walls.contains(wall))
    }

    /// How the walls are typed.
    fn typed(&self) -> String {
        let mut walls = self.walls.iter();
        match (self.is_all, walls.next(), walls.next()) {
            (false, Some(wall), None) => format!("wall={wall} "),
            _ => String::new(),
        }
    }
}

impl Session {
    fn wall_screws(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let given = Given::of(args)?;
        let is_all =
            !args.given("wall") && args.elements("elements").unwrap_or_default().is_empty();
        let walls = self.meant_walls(args, Otherwise::All)?;
        let meant = Meant {
            walls: walls.into_iter().map(|wall| wall.0).collect(),
            situation: args.choice("situation").and_then(situation_of),
            is_all,
        };
        let joint = args.joint("joint");
        let follows = args.flag("follow") == Some(true);
        if let Some(joint) = joint.filter(|_| !follows)
            && given.is_any()
        {
            return Err(bad(
                "joint",
                format!(
                    "a rule is for all rows of a situation; “change {joint}” changes this one alone"
                ),
                format!(
                    "Eine Regel gilt für alle Reihen einer Stelle; „ändern {joint}“ ändert nur diese"
                ),
            ));
        }
        if !given.is_any() && !follows {
            return Ok(told(self.history.state(), &meant));
        }
        let name = Message::new("Screw elements together", "Elemente verschrauben");
        let before = self.history.snapshot();
        let mut outcome = self.edit(name, None, |doc, outcome| {
            if given.is_any() {
                change_rules(doc, &meant, &given, outcome)?;
            }
            if follows {
                // Where no rule wants a row, giving it back would only take it away.
                let wants = doc.constructions.iter().flat_map(|own| &own.screws);
                let wants: BTreeSet<&str> = wants.map(|want| want.key.as_str()).collect();
                let mut has_no_rule = false;
                let is_meant = |key: &str, row: &ScrewRow| {
                    let is_own = match joint {
                        Some(joint) => row.joint == Some(joint),
                        None => meant.has(key, row.situation),
                    };
                    let is_wanted = wants.contains(base_of(key));
                    has_no_rule |= is_own && !is_wanted;
                    is_own && is_wanted
                };
                if doc.element_screws.follow_again(is_meant) == 0 {
                    outcome.notes.push(match has_no_rule {
                        true => Message::new(
                            "No rule wants a row there. It stays as it is.",
                            "Dort verlangt keine Regel eine Reihe. Sie bleibt, wie sie ist.",
                        ),
                        false => Message::new(
                            "No row there was changed or deleted by hand.",
                            "Dort ist keine Reihe von Hand geändert oder gelöscht.",
                        ),
                    });
                }
            }
            Ok(())
        })?;
        let doc = self.history.state();
        outcome.value = value(doc, &meant);
        let worked = worked(doc);
        let has_rows = worked
            .rows
            .iter()
            .any(|(key, own)| meant.has(key, own.want.situation));
        let mut remarks = worked.remarks.iter();
        let mut marks = doc.element_screws.iter();
        let is_said = remarks.any(|own| meant.has(&own.key, own.situation))
            || marks.any(|(key, row)| meant.has(key, row.situation));
        if given.is_any() && !given.is_none() && !has_rows && !is_said {
            outcome.notes.push(Message::new(
                "There is no such place at these walls yet. The screws come with it.",
                "Eine solche Stelle gibt es an diesen Wänden noch nicht. Die Schrauben kommen mit ihr.",
            ));
        } else if !given.is_any() {
            let is_own = |key: &str, own: &Placed<'_>| {
                let row = doc.element_screws.iter().find(|(other, _)| *other == key);
                match joint {
                    Some(joint) => row.is_some_and(|(_, row)| row.joint == Some(joint)),
                    None => meant.has(key, own.want.situation),
                }
            };
            let rows = worked.rows.iter().filter(|(key, own)| is_own(key, own));
            outcome.notes.extend(sums(rows));
        }
        if given.is_any() {
            outcome.notes.extend(say_others(doc, &meant, &given));
            if let Some(own) = say_by_hand(doc, &meant) {
                // It names these rows as well.
                let known = say_stays(&before, doc);
                outcome.notes.retain(|note| known.as_ref() != Some(note));
                outcome.notes.push(own);
            }
        }
        Ok(outcome)
    }
}

fn change_rules(
    doc: &mut Doc,
    meant: &Meant,
    given: &Given<'_>,
    outcome: &mut Outcome,
) -> Result<(), CommandError> {
    let mut plans = doc.constructions.plans();
    let mut left_out = false;
    let walls = plans_mut(&mut plans).flat_map(|plan| &mut plan.set.walls);
    for wall in walls.filter(|wall| meant.walls.contains(&wall.id.0)) {
        let was = wall.details.clone();
        let before = &was.screws;
        let mut taken: Vec<Situation> = Vec::new();
        for situation in ScrewRule::situations() {
            let is_meant = match meant.situation {
                Some(own) => own == situation,
                None => ScrewRule::is_usual(situation) || before.contains_key(&situation),
            };
            if is_meant {
                given.change(&mut wall.details, situation);
                taken.extend(given.is_none().then_some(situation));
            } else if before.is_empty() && meant.situation.is_none() {
                left_out = true;
            }
        }
        note_screws(wall, &was, &taken);
        if wall.details.screws != *before {
            let names = VALUES.into_iter().filter(|name| given.args.given(name));
            note_changed(&mut wall.group, names);
        }
    }
    if left_out && !given.is_none() {
        outcome.notes.push(Message::new(
            "Joints, walls on floors and walls on walls get no screws by preset: other things hold them. Whoever wants some names the situation.",
            "Elementstöße, Wände auf Decken und Wände auf Wänden bekommen nach Vorgabe keine Schrauben, dort hält anderes. Wer welche will, nennt die Stelle.",
        ));
    }
    rework(doc, Change::to(plans), &mut outcome.notes)
}

/// Where the rule of another wall decides although one of these was meant.
fn say_others(doc: &Doc, meant: &Meant, given: &Given<'_>) -> Option<Message> {
    if meant.is_all || given.is_none() {
        return None;
    }
    let wants = doc.constructions.iter().flat_map(|own| &own.screws);
    let wants = wants.filter(|want| meant.has(&want.key, want.situation));
    let mut others = BTreeSet::new();
    let mut own = BTreeSet::new();
    for want in wants {
        let list = if meant.walls.contains(&want.by) {
            &mut own
        } else {
            &mut others
        };
        list.insert((want.situation, want.by));
    }
    let is_met = |situation: Situation| own.iter().any(|(own, _)| *own == situation);
    let between = [Situation::Corner, Situation::InnerCorner, Situation::Tee];
    let asked = meant.situation.filter(|own| between.contains(own));
    if others.is_empty() && asked.is_none_or(is_met) {
        return None;
    }
    let names = |language: Language| {
        let names = others.iter().map(|(situation, wall)| {
            let name = wall_name(doc, *wall, language);
            format!("{name} ({})", situation_name(*situation).get(language))
        });
        let names = names.collect::<Vec<_>>().join(", ");
        if names.is_empty() {
            String::new()
        } else {
            format!(": {names}")
        }
    };
    Some(Message::new(
        format!(
            "Between two walls the rule of one of them decides: at a corner that of the wall that runs through, at a tee that of the wall it stands against. There the rule of another wall counts{}.",
            names(Language::English)
        ),
        format!(
            "Zwischen zwei Wänden entscheidet die Regel von einer: an der Ecke die der durchlaufenden, am T-Stoß die der Wand, an die gestoßen wird. Dort gilt die Regel einer anderen Wand{}.",
            names(Language::German)
        ),
    ))
}

/// The rows that a changed rule does not reach.
fn say_by_hand(doc: &Doc, meant: &Meant) -> Option<Message> {
    let rows = doc.element_screws.iter();
    let rows = rows.filter(|(key, row)| meant.has(key, row.situation));
    let (mut changed, mut deleted) = (Vec::new(), 0);
    for (_, row) in rows {
        match row.state {
            RowState::Rule => {}
            RowState::ByHand => changed.extend(row.joint.map(|joint| joint.to_string())),
            RowState::Deleted => deleted += 1,
        }
    }
    if changed.is_empty() && deleted == 0 {
        return None;
    }
    let count = changed.len() + deleted;
    let names = match changed.is_empty() {
        true => String::new(),
        false => format!(" ({})", changed.join(", ")),
    };
    let wall = meant.typed();
    Some(Message::new(
        format!(
            "{count} {} changed or deleted by hand and {} so{}. “elementscrews {wall}follow=yes” gives {} back to the rule.",
            plural(count, "row was", "rows were"),
            plural(count, "stays", "stay"),
            names,
            plural(count, "it", "them")
        ),
        format!(
            "{count} {} von Hand geändert oder gelöscht und {} so{}. „elementschrauben {wall}folgen=ja“ gibt sie wieder der Regel.",
            plural(count, "Reihe ist", "Reihen sind"),
            plural(count, "bleibt", "bleiben"),
            names
        ),
    ))
}

/// What there is at these walls.
fn told(doc: &Doc, meant: &Meant) -> Outcome {
    let worked = worked(doc);
    let rows: BTreeMap<&String, &Placed<'_>> = worked
        .rows
        .iter()
        .filter(|(key, own)| meant.has(key, own.want.situation))
        .collect();
    let mut notes: Vec<Message> = Vec::new();
    match sums(rows.into_iter()) {
        Some(sums) => notes.push(sums),
        None if rules(doc, meant).is_empty() => notes.push(Message::new(
            "These elements are not screwed together by rule. “elementscrews screw=usual” takes the presets.",
            "Diese Elemente sind nicht nach einer Regel verschraubt. „elementschrauben schraube=üblich“ nimmt die Vorgaben.",
        )),
        None => notes.push(Message::new(
            "There is a rule, but no row of screws follows from it.",
            "Es gibt eine Regel, aber aus ihr folgt keine Schraubenreihe.",
        )),
    }
    let is_meant = |own: &Remark| meant.has(&own.key, own.situation);
    notes.extend(said_about(doc, &worked.remarks, is_meant));
    notes.extend(say_by_hand(doc, meant));
    Outcome {
        value: value(doc, meant),
        notes,
        ..Outcome::default()
    }
}

fn rules(doc: &Doc, meant: &Meant) -> Vec<Value> {
    let plans = doc
        .constructions
        .iter()
        .filter_map(|own| match &own.recipe {
            Recipe::Walls(plan) => Some(plan),
            _ => None,
        });
    let walls = plans.flat_map(|plan| &plan.set.walls);
    let walls = walls.filter(|wall| meant.walls.contains(&wall.id.0));
    let rules = walls.flat_map(|wall| {
        let own = wall.details.screws.iter();
        let own = own.filter(|(own, _)| meant.situation.is_none_or(|meant| meant == **own));
        own.map(|(situation, rule)| {
            let mut out = written(rule);
            out.insert("wall".to_owned(), json!(wall.id.0));
            out.insert("situation".to_owned(), json!(situation_key(*situation)));
            Value::Object(out)
        })
    });
    rules.collect()
}

/// The walls, their rules and the rows with their joints.
fn value(doc: &Doc, meant: &Meant) -> Value {
    let rows = doc.element_screws.iter();
    let rows = rows.filter(|(key, row)| meant.has(key, row.situation));
    let rows = rows.map(|(key, row)| {
        json!({
            "key": key,
            "situation": situation_key(row.situation),
            "joint": row.joint.map(|joint| joint.0),
            "state": row.state,
        })
    });
    json!({
        "walls": meant.walls,
        "rules": rules(doc, meant),
        "rows": rows.collect::<Vec<_>>(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn screws_as_they_are_typed() {
        for (text, screw) in [
            ("8", Some(Screw::Size(8.0, None))),
            (" 8 x 110 ", Some(Screw::Size(8.0, Some(110.0)))),
            ("4,5×60", Some(Screw::Size(4.5, Some(60.0)))),
            ("Ohne", Some(Screw::None)),
            ("üblich", Some(Screw::Usual)),
            ("8x", None),
            ("x110", None),
            ("inf", None),
            ("8x110x2", None),
            ("", None),
        ] {
            assert_eq!(screw_of(text), screw, "{text}");
        }
    }
}
