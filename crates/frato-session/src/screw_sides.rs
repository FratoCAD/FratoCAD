//! What is said about the ways that help where a rule wants a row and there is none: the other side or a thinner screw, best
//! at this one end of a wall. The lines that are named can be typed as they stand, and each way was tried.
//! Specification: `docs/specs/element-screws.md`, section 5.

use frato_command::{Language, Message};
use frato_timber::screw_rows::Lack;
use frato_wall::{Chosen, ScrewRule, Situation, Wall, WallId};
use serde_json::{Value, json};

use crate::boards::short;
use crate::detail_groups::{Group, MAX_DETAILS, situation_key, situation_name};
use crate::detail_use::situation_at;
use crate::doc::Doc;
use crate::onward;
use crate::screw_remarks::{screw_name, wall_name, wall_of};
use crate::screw_rules::{self, written};
use crate::screw_tries::{Tried, Way};
use crate::screw_wants::Want;
use crate::wall_plan::WallPlan;

/// Which places of a wall its own rule is for, where these are not all meant by the word alone.
fn all_places(situation: Situation) -> Option<(&'static str, &'static str)> {
    match situation {
        Situation::Corner => Some(("corners of", "Ecken")),
        Situation::InnerCorner => Some(("inner corners of", "Innenecken")),
        Situation::Tee => Some(("walls that end at", "T-Stößen")),
        _ => None,
    }
}

/// Whether the rule of the wall itself decides there, and not a detail that was chosen for one place.
fn is_of_wall(doc: &Doc, want: &Want) -> bool {
    let own = wall_of(doc, want.by).and_then(|(_, wall)| wall.details.screws.get(&want.situation));
    own == Some(&want.rule) && !is_of_place(doc, want)
}

/// How the screws come from the other side, if that helps.
pub(crate) fn other_side(doc: &Doc, want: &Want, lack: Lack, tried: &Tried) -> Option<Message> {
    let way = tried.other.as_ref()?.as_ref().ok()?;
    // Which timber is in the way is told where it is known.
    let (room, platz) = match lack {
        Lack::Blocked(None) => (
            "The driver needs room behind the heads as well. ",
            "Auch der Schrauber braucht hinter den Köpfen Platz. ",
        ),
        _ => ("", ""),
    };
    if let Some(lines) = way_for_one_end(doc, want, &way.rule) {
        return Some(Message::new(
            format!(
                "{room}At this place alone the screws come from the other side with {}.",
                lines.en
            ),
            format!(
                "{platz}Nur an dieser Stelle wird von der anderen Seite geschraubt mit {}.",
                lines.de
            ),
        ));
    }
    if !way.is_for_all || !is_of_wall(doc, want) {
        return None;
    }
    let line = |language| from_side(&way.rule, language);
    let (side, seite) = (line(Language::English), line(Language::German));
    let Some((all, alle)) = all_places(want.situation) else {
        return Some(Message::new(
            format!("{room}“{side}” drives them from the other side."),
            format!("{platz}Mit „{seite}“ wird von der anderen Seite geschraubt."),
        ));
    };
    let wall = |language| wall_name(doc, want.by, language);
    Some(Message::new(
        format!(
            "{room}“{side}” drives them from the other side, but then at all {all} {}.",
            wall(Language::English)
        ),
        format!(
            "{platz}Mit „{seite}“ wird von der anderen Seite geschraubt, dann aber an allen {alle} von {}.",
            wall(Language::German)
        ),
    ))
}

/// Which thinner screw fits, if one does: from the side of the rule or else from the other one.
pub(crate) fn thinner_screw(doc: &Doc, want: &Want, tried: &Tried) -> Option<Message> {
    let mut ways = [&tried.thinner, &tried.both]
        .into_iter()
        .flatten()
        .flatten();
    ways.find_map(|way| with_screw(doc, want, way))
}

fn with_screw(doc: &Doc, want: &Want, way: &Way) -> Option<Message> {
    let is_turned = way.rule.is_from_other != want.rule.is_from_other;
    let (from, von) = match is_turned {
        true => (" from the other side", " von der anderen Seite"),
        false => ("", ""),
    };
    let size = |language| screw_name(way.screw.diameter, way.screw.length, None, language);
    let (en, de) = (size(Language::English), size(Language::German));
    if let Some(lines) = way_for_one_end(doc, want, &way.rule) {
        return Some(Message::new(
            format!(
                "At this place alone screws {en} fit{from} with {}. Check the load then.",
                lines.en
            ),
            format!(
                "Nur an dieser Stelle passen Schrauben {de}{von} mit {}. Dann ist die Last zu prüfen.",
                lines.de
            ),
        ));
    }
    if !way.is_for_all || !is_of_wall(doc, want) {
        return None;
    }
    let typed = |language| {
        let d = short(way.screw.diameter, language);
        let side = match is_turned {
            true => format!(" {}", from_side(&way.rule, language)),
            false => String::new(),
        };
        let screw = onward::named(SCREWS, screw_rules::SCREW.name, &json!(0), language);
        let name = screw.split('=').next().unwrap_or_default();
        format!("{name}={d}{side}")
    };
    let wall = |language| wall_name(doc, want.by, language);
    let (all, alle) = all_places(want.situation).map_or_else(Default::default, |(all, alle)| {
        (
            format!(", but then at all {all} {}", wall(Language::English)),
            format!(", dann aber an allen {alle} von {}", wall(Language::German)),
        )
    });
    Some(Message::new(
        format!(
            "Screws {en} fit{from} with “{}”{all}. Check the load then.",
            typed(Language::English)
        ),
        format!(
            "Schrauben {de} passen{von} mit „{}“{alle}. Dann ist die Last zu prüfen.",
            typed(Language::German)
        ),
    ))
}

/// That neither way helps, and what is left.
pub(crate) fn no_way(
    want: &Want,
    lack: Lack,
    tried: &Tried,
    said: impl Fn(Lack) -> Message,
) -> Option<Message> {
    if tried.is_partly {
        return None;
    }
    let mut out = Message::new("", "");
    let mut add = |en: &str, de: &str| {
        out.en += en;
        out.de += de;
    };
    if let Some(Ok(_)) = &tried.other {
        add(
            "From the other side it would work here, but not with one rule for the whole wall. ",
            "Von der anderen Seite ginge es hier, aber nicht mit einer Regel für die ganze Wand. ",
        );
    }
    if let Some(Err(other)) = &tried.other {
        let (own, why) = (said(lack), said(*other));
        if own == why {
            add(
                "From the other side it is the same. ",
                "Von der anderen Seite ist es genauso. ",
            );
        } else {
            add(
                &format!("From the other side it does not work either: {}. ", why.en),
                &format!("Von der anderen Seite geht es auch nicht: {}. ", why.de),
            );
        }
    }
    match (&tried.thinner, &tried.both) {
        (Some(None), Some(None)) => add(
            "No thinner screw fits either, from neither side. ",
            "Auch keine dünnere Schraube passt, von keiner Seite. ",
        ),
        (Some(None), Some(Some(_))) => add(
            "Thinner screws from the other side would fit here, but not with one rule for the whole wall. ",
            "Dünnere Schrauben von der anderen Seite gingen hier, aber nicht mit einer Regel für die ganze Wand. ",
        ),
        (Some(None), None) => add(
            "No thinner screw fits either. ",
            "Auch keine dünnere Schraube passt. ",
        ),
        _ => {}
    }
    let is_corner = matches!(want.situation, Situation::Corner | Situation::InnerCorner);
    let is_slant = |own: &Lack| matches!(own, Lack::Slant(_));
    let other = tried.other.as_ref().and_then(|own| own.as_ref().err());
    if is_corner && (is_slant(&lack) || other.is_some_and(is_slant)) {
        add(
            "No rule holds at this angle: set the screws by hand, best into a corner post that is cut to the angle.",
            "Bei diesem Winkel hält keine Regel: Schrauben von Hand setzen, am besten in einen Eckpfosten, der auf den Winkel geschnitten ist.",
        );
    } else {
        add(
            "What is left here are screws that are set by hand.",
            "Hier bleiben Schrauben, die man von Hand setzt.",
        );
    }
    Some(out)
}

/// The command that the values for screws are typed with.
const SCREWS: &str = "wall.screws";

/// The value that says from which side the screws of the rule come, as somebody types it.
fn from_side(rule: &ScrewRule, language: Language) -> String {
    let side = if rule.is_from_other { "other" } else { "usual" };
    onward::named(SCREWS, screw_rules::SCREW_FROM.name, &json!(side), language)
}

/// The end of a wall that can have a detail of its own, and the one that it has or would be like.
pub(crate) struct OwnEnd<'a> {
    group: &'a Group,
    situation: Situation,
    wall: WallId,
    at_start: bool,
    like: &'a Chosen,
    /// The name of the one that was chosen here already.
    name: Option<&'a str>,
}

impl<'a> OwnEnd<'a> {
    /// None if a detail would change anything else as well, or if there is no group to keep it.
    pub fn of(doc: &'a Doc, want: &Want) -> Option<Self> {
        let situation = want.situation;
        let (plan, wall, at_start) = end_of(doc, want)?;
        let group = doc.details.by_id(&wall.group.as_ref()?.id)?;
        let own = wall.chosen(at_start);
        let is_own = own.is_some_and(|own| own.details.screws.contains_key(&situation));
        let (like, built) = match own {
            Some(own) if is_own => (group.find(&[situation], &own.name)?, &own.details),
            // Another detail that was chosen here would be lost.
            Some(_) => return None,
            None => (
                group.of(situation).next()?,
                &wall_of(doc, want.by)?.1.details,
            ),
        };
        let bare = |details: &frato_wall::Details| {
            let mut details = details.only(situation);
            details.screws.clear();
            details
        };
        let is_full = own.is_none() && group.of(situation).count() >= MAX_DETAILS;
        let is_free = !is_full
            && bare(&like.details) == bare(built)
            && situation_at(plan, wall, at_start) == situation;
        is_free.then(|| Self {
            group,
            situation,
            wall: wall.id,
            at_start,
            like,
            name: own.map(|own| own.name.as_str()),
        })
    }

    pub fn detail(&self) -> &Chosen {
        self.like
    }

    pub fn place(&self) -> (WallId, bool) {
        (self.wall, self.at_start)
    }

    /// The two lines that give this end such a detail with these values.
    pub fn lines(&self, values: &[(String, Value)]) -> Message {
        let (situation, group) = (self.situation, &self.group.name);
        let id = self.wall.0;
        let (end, ende) = if self.at_start {
            ("start_detail", "detail_anfang")
        } else {
            ("end_detail", "detail_ende")
        };
        let of = |language: Language| {
            let name = match self.name {
                Some(name) => name.to_owned(),
                None => free_name(self.group, situation, self.place(), language),
            };
            let values = values.iter().map(|(name, value)| {
                format!(" {}", onward::named("detail.rule", name, value, language))
            });
            (name, values.collect::<String>())
        };
        let ((en, values_en), (de, values_de)) = (of(Language::English), of(Language::German));
        let (key, place) = (situation_key(situation), situation_name(situation).de);
        Message::new(
            format!(
                "“detailrule \"{group}\" {key} detail=\"{en}\"{values_en}” and then “walldata {id} {end}=\"{en}\"”"
            ),
            format!(
                "„detailregel \"{group}\" {place} detail=\"{de}\"{values_de}“ und dann „wanddaten {id} {ende}=\"{de}\"“"
            ),
        )
    }
}

/// The lines that let this rule count at this end alone.
pub(crate) fn way_for_one_end(doc: &Doc, want: &Want, wanted: &ScrewRule) -> Option<Message> {
    let end = OwnEnd::of(doc, want)?;
    let own = end.like.details.screws.get(&want.situation).copied();
    let before = written(&own.or_else(|| ScrewRule::preset(want.situation))?);
    // A detail without a rule gets one only from a line that names a value.
    let is_new = own.is_none();
    let values = written(wanted).into_iter().filter(|(name, value)| {
        (is_new && name == screw_rules::SCREW.name) || before.get(name) != Some(value)
    });
    Some(end.lines(&values.collect::<Vec<_>>()))
}

/// Whether a detail that was chosen for one end has the rule that counts there.
pub(crate) fn is_of_place(doc: &Doc, want: &Want) -> bool {
    let own = end_of(doc, want).and_then(|(_, wall, at_start)| wall.chosen(at_start));
    own.is_some_and(|own| own.details.screws.contains_key(&want.situation))
}

/// The end of a wall whose chosen detail counts before the rule that made the row: see `chosen_rule`.
fn end_of<'a>(doc: &'a Doc, want: &Want) -> Option<(&'a WallPlan, &'a Wall, bool)> {
    let (one, other) = (want.walls.0, want.walls.1?);
    let (plan, _) = wall_of(doc, one)?;
    let junctions = frato_wall::junctions(&plan.set).ok()?;
    let word = |at_start: bool| if at_start { "start" } else { "end" };
    let ends = junctions.iter().find_map(|own| {
        let (runs, butts) = (own.runs_through.0, own.butts.0);
        let at = word(own.butts_at_start);
        let is_it = match own.runs_at_start {
            None => want.key == format!("tee/w{butts}-{at}/w{runs}"),
            Some(runs_at) => {
                let mut names = [(runs, word(runs_at)), (butts, at)];
                names.sort_unstable();
                let [(low, low_end), (high, high_end)] = names;
                want.key == format!("corner/w{low}-{low_end}/w{high}-{high_end}")
            }
        };
        let is_theirs = [one, other].contains(&runs) && [one, other].contains(&butts);
        (is_it && is_theirs).then_some((
            own.runs_at_start.map(|at| (runs, at)),
            (butts, own.butts_at_start),
        ))
    });
    let (runs, butts) = ends?;
    let runs = runs.filter(|_| want.situation == Situation::Corner);
    let has_own = |(id, at_start): &(u32, bool)| {
        let own = plan.wall(*id).and_then(|wall| wall.chosen(*at_start));
        own.is_some_and(|own| own.details.screws.contains_key(&want.situation))
    };
    let mut both = runs.into_iter().chain([butts]);
    let (id, at_start) = both.find(has_own).unwrap_or(runs.unwrap_or(butts));
    Some((plan, plan.wall(id)?, at_start))
}

/// `Ecke Wand 1 Ende`, or with a number behind it if there is one.
fn free_name(
    group: &Group,
    situation: Situation,
    (wall, at_start): (WallId, bool),
    language: Language,
) -> String {
    let place = situation_name(situation).get(language);
    let (word, end) = match (language, at_start) {
        (Language::German, true) => ("Wand", "Anfang"),
        (Language::German, false) => ("Wand", "Ende"),
        (Language::English, true) => ("wall", "start"),
        (Language::English, false) => ("wall", "end"),
    };
    let first = format!("{place} {word} {} {end}", wall.0);
    let more = (2..=MAX_DETAILS + 1).map(|number| format!("{first} {number}"));
    let mut names = std::iter::once(first.clone()).chain(more);
    let free = names.find(|name| group.find(&[situation], name).is_none());
    free.unwrap_or(first)
}
