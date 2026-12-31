//! What there is to say about rows of screws that follow from a rule: where there are none and why, and how many there
//! are after a rule was changed. Specification: `docs/specs/element-screws.md`, section 5.

use std::collections::{BTreeMap, BTreeSet};

use frato_command::{Language, Message, Text, number, plural};
use frato_timber::screw_rows::{Found, InTheWay, Lack};
use frato_timber::{ElementId, ScrewHead};
use frato_wall::{Backing, ScrewBore, ScrewRule, Situation, Wall};

use crate::boards::short;
use crate::checks::{Finding, Severity};
use crate::detail_groups::situation_name;
use crate::doc::Doc;
use crate::element_screws::{Placed, RowState, Worked, base_of, told};
use crate::element_screws_list::say_open;
use crate::flat_studs::FlatStuds;
use crate::recipe::Recipe;
use crate::screw_sides::{is_of_place, no_way, other_side, thinner_screw, way_for_one_end};
use crate::screw_tries::Tried;
use crate::screw_wants::Want;
use crate::wall_plan::WallPlan;
use crate::{foot_batten_rules, foot_battens, screw_rules, screwless};

/// The thread that is wanted in the last timber, in diameters, see `docs/specs/fasteners.md`, section "Length".
const THREAD: f64 = 6.0;
/// Above this diameter the wood is bored.
const BORED_ABOVE: f64 = 6.0;

/// What is not as the rule wants it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum What {
    /// There is no row, or a piece of it is missing.
    Lack(Lack),
    /// A wall that stands on nothing that holds a screw.
    NoTimber,
    /// The timbers lie further apart than the rule allows.
    Wide { is: f64, wanted: f64 },
    /// One row where two were wanted, as they would be only so far apart.
    Single(f64),
    /// Beside other timbers or bores there is no screw for so long.
    Parted { is: f64, wanted: f64 },
    /// Along so much of the plate there is no timber for the row.
    Bare(f64),
    /// So many screws of the timber beside the bottom plate have only the sheet below them.
    Open { is: u32, of: u32 },
    /// At so many places of its screws there is neither a timber nor a sheet below, and so no screw.
    Air { is: u32, of: u32 },
    /// Less thread in the last timber than is usual.
    Thin(Thin),
    /// There were screws, and a change took away what they went into. Only told, no finding.
    Gone,
}

/// Rows that hold with less of their thread than is usual.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Thin {
    /// None if they have several.
    length: Option<f64>,
    /// From the least to the most.
    holds: (f64, f64),
    needed: f64,
    /// A screw that would hold with all of it, by its diameter, and its length if that is the same for all.
    better: Option<(f64, Option<f64>)>,
    /// The program chose this screw, and nobody else.
    is_preset: bool,
    /// Beside a bottom plate the usual screw is like that, and nobody has to choose another one.
    is_batten: bool,
    /// The rule is that of a detail which was chosen for this place: one for the wall changes nothing here.
    is_of_place: bool,
}

impl Thin {
    /// One for both.
    fn and(self, other: Self) -> Self {
        let better = self.better.zip(other.better).map(|(own, other)| {
            let length = own.1.filter(|_| own == other);
            (own.0.min(other.0), length)
        });
        Self {
            length: self.length.filter(|own| other.length == Some(*own)),
            holds: (
                self.holds.0.min(other.holds.0),
                self.holds.1.max(other.holds.1),
            ),
            better,
            is_preset: self.is_preset && other.is_preset,
            ..self
        }
    }

    fn said(&self, language: Language) -> String {
        // 47.5 is less than 48 and must not read like it.
        let thread = |value: f64| short((value * 10.0 + 1e-6).floor() / 10.0, language);
        let german = language == Language::German;
        let (least, most) = (thread(self.holds.0), thread(self.holds.1));
        let holds = match (least == most, german) {
            (true, _) => least,
            (false, true) => format!("{least} bis {most}"),
            (false, false) => format!("{least} to {most}"),
        };
        let needed = short(self.needed, language);
        let length = self.length.map(|own| short(own, language));
        let mut said = match (length, german) {
            (Some(length), true) => {
                format!("die Schraube mit {length} hält mit {holds} Gewinde, üblich sind {needed}")
            }
            (Some(length), false) => format!(
                "the screw of {length} holds with {holds} of its thread, {needed} are usual"
            ),
            (None, true) => {
                format!("die Schrauben halten mit {holds} Gewinde, üblich sind {needed}")
            }
            (None, false) => {
                format!("the screws hold with {holds} of their thread, {needed} are usual")
            }
        };
        if self.is_batten {
            return said;
        }
        if self.is_preset {
            said += if german {
                ". So ist die Vorgabe"
            } else {
                ". That is the preset"
            };
        }
        let better = self.better.map(|(diameter, length)| {
            let d = short(diameter, language);
            let word = match language {
                Language::German => "schraube",
                Language::English => screw_rules::SCREW.name,
            };
            let typed = format!("{word}={d}");
            let typed = match (self.is_of_place, german) {
                (true, _) => String::new(),
                (false, true) => format!(": „{typed}“"),
                (false, false) => format!(": “{typed}”"),
            };
            let size = length.map(|own| format!("{d} x {}", short(own, language)));
            match (size, german) {
                (Some(size), true) => format!("Das ganze Gewinde hätte {size}{typed}"),
                (Some(size), false) => {
                    format!("All of its thread would hold with {size}{typed}")
                }
                (None, true) => format!("Das ganze Gewinde hätten Schrauben mit {d}{typed}"),
                (None, false) => {
                    format!("All of the thread would hold with screws of {d}{typed}")
                }
            }
        });
        let none = if german {
            "Für das ganze Gewinde einer üblichen Schraube ist das Holz zu dünn"
        } else {
            "The timber is too thin for all of the thread of any usual screw"
        };
        said + ". " + better.as_deref().unwrap_or(none)
    }
}

/// What there is, in whole millimetres: 395.7 is not 396 if that is what is needed.
pub(crate) fn at_most(value: f64) -> f64 {
    (value + 1e-6).floor()
}

/// What is needed.
pub(crate) fn at_least(value: f64) -> f64 {
    (value - 1e-6).ceil()
}

/// One of these at one place.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Remark {
    /// The key of the row that is meant, without what counts its pieces.
    pub key: String,
    pub situation: Situation,
    /// Walls and place, such as `Wand 5 an Süd`.
    pub place: Message,
    pub what: What,
    /// Why there is no row, or what is wrong with it: the end of a sentence.
    why: Message,
    /// There are screws at this place, only not everywhere.
    is_partly: bool,
    /// The line that helps, if one does.
    help: Option<Message>,
    /// A stud lying flat behind it may help instead. That is tried when it is told: see [`FlatStuds`].
    may_lie_flat: bool,
}

/// The plan with a wall, and the wall.
pub(crate) fn wall_of(doc: &Doc, number: u32) -> Option<(&WallPlan, &Wall)> {
    doc.constructions.iter().find_map(|own| match &own.recipe {
        Recipe::Walls(plan) => Some((plan, plan.wall(number)?)),
        _ => None,
    })
}

pub(crate) fn wall_name(doc: &Doc, number: u32, language: Language) -> String {
    let plan = wall_of(doc, number).map(|(plan, _)| plan);
    plan.map_or_else(
        || number.to_string(),
        |plan| plan.wall_name(number, language),
    )
}

/// Walls and place of a row.
pub(crate) fn place_of(doc: &Doc, want: &Want) -> Message {
    let name = |language: Language| {
        let german = language == Language::German;
        let (own, other) = want.walls;
        let own = wall_name(doc, own, language);
        match (want.situation, other) {
            (Situation::Tee, Some(other)) => {
                let other = wall_name(doc, other, language);
                format!("{own} {} {other}", if german { "an" } else { "at" })
            }
            (_, Some(other)) => format!("{own} / {}", wall_name(doc, other, language)),
            (_, None) => match want.place {
                Some(place) => {
                    let place = number(place, 0, language);
                    format!("{own} {} {place}", if german { "bei" } else { "at" })
                }
                None => own,
            },
        }
    };
    Message::new(name(Language::English), name(Language::German))
}

/// `8 x 110`, or `10 x 120 with a wide flange`.
pub(crate) fn screw_name(
    diameter: f64,
    length: f64,
    head: Option<ScrewHead>,
    language: Language,
) -> String {
    let size = format!(
        "{} x {}",
        short(diameter, language),
        short(length, language)
    );
    match (head, language) {
        (Some(ScrewHead::Flange), Language::English) => size + " with a wide flange",
        (Some(ScrewHead::Flange), Language::German) => size + " mit Tellerkopf",
        _ => size,
    }
}

impl What {
    /// Those of one kind are the same remark, whatever the numbers are.
    fn kind(&self) -> u8 {
        match self {
            Self::Lack(lack) => match lack {
                Lack::NoSecond => 0,
                Lack::Apart(_) => 1,
                Lack::Thick(_) => 2,
                Lack::Slant(_) => 3,
                Lack::Narrow { .. } => 4,
                Lack::Thin { .. } => 5,
                Lack::Deep { .. } => 6,
                Lack::Short { .. } => 7,
                Lack::Blocked(_) => 8,
                Lack::TooMany => 9,
                Lack::AtEnd { .. } => 19,
            },
            Self::NoTimber => 10,
            Self::Wide { .. } => 11,
            Self::Single(_) => 12,
            Self::Thin(_) => 13,
            Self::Gone => 14,
            Self::Parted { .. } => 15,
            Self::Bare(_) => 16,
            Self::Open { .. } => 17,
            Self::Air { .. } => 18,
        }
    }

    /// Whether one sentence is enough for both although their numbers differ. What only counts is added up.
    fn is_told_with(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Open { .. }, Self::Open { .. }) | (Self::Air { .. }, Self::Air { .. }) => true,
            (Self::Parted { wanted, .. }, Self::Parted { wanted: also, .. }) => wanted == also,
            (Self::Thin(own), Self::Thin(other)) => {
                (own.needed, own.is_of_place) == (other.needed, other.is_of_place)
            }
            _ => false,
        }
    }

    fn is_none(&self) -> bool {
        matches!(self, Self::Lack(_) | Self::NoTimber)
    }

    /// Why there is no row, or what is wrong with it: the end of a sentence.
    fn said(&self, doc: &Doc) -> Message {
        let round = |value: f64, language| number(value, 0, language);
        let is_only = |value: f64, language| number(at_most(value), 0, language);
        let is_even = |value: f64, language| number(at_least(value), 0, language);
        let with = |en: &dyn Fn(Language) -> String, de: &dyn Fn(Language) -> String| {
            Message::new(en(Language::English), de(Language::German))
        };
        match *self {
            Self::Lack(Lack::NoSecond) => Message::new(
                "there is no timber behind the first one",
                "hinter dem ersten Holz liegt keins",
            ),
            Self::Lack(Lack::Apart(air)) => with(
                &|l| format!("there are {} mm of air between the timbers", round(air, l)),
                &|l| format!("zwischen den Hölzern sind {} mm Luft", round(air, l)),
            ),
            Self::Lack(Lack::Thick(thick)) => with(
                &|l| {
                    format!(
                        "{} mm lie between the timbers, 100 are the most",
                        is_even(thick, l)
                    )
                },
                &|l| {
                    format!(
                        "zwischen den Hölzern liegen {} mm, höchstens 100 gehen",
                        is_even(thick, l)
                    )
                },
            ),
            Self::Lack(Lack::Slant(angle)) => with(
                &|l| {
                    format!(
                        "the timbers meet {}° off the square, 45° are the most",
                        is_even((angle.to_degrees() * 1e3).round() / 1e3, l)
                    )
                },
                &|l| {
                    format!(
                        "die Hölzer treffen sich {}° schräg, höchstens 45° gehen",
                        is_even((angle.to_degrees() * 1e3).round() / 1e3, l)
                    )
                },
            ),
            Self::Lack(Lack::Narrow { is, needed }) => with(
                &|l| {
                    format!(
                        "the timbers cover each other by {} only, {} are needed",
                        is_only(is, l),
                        is_even(needed, l)
                    )
                },
                &|l| {
                    format!(
                        "die Hölzer decken sich nur {}, nötig sind {}",
                        is_only(is, l),
                        is_even(needed, l)
                    )
                },
            ),
            Self::Lack(Lack::Thin { holds, needed }) => with(
                &|l| {
                    format!(
                        "only {} of the thread would hold, {} are needed",
                        is_only(holds, l),
                        is_even(needed, l)
                    )
                },
                &|l| {
                    format!(
                        "vom Gewinde würden nur {} halten, nötig sind {}",
                        is_only(holds, l),
                        is_even(needed, l)
                    )
                },
            ),
            Self::Lack(Lack::Deep { by }) => with(
                &|l| {
                    format!(
                        "the screw is {} too long for the timber where it ends",
                        round(by.ceil(), l)
                    )
                },
                &|l| {
                    format!(
                        "die Schraube ist für das Holz, in dem sie endet, {} zu lang",
                        round(by.ceil(), l)
                    )
                },
            ),
            Self::Lack(Lack::Short { is, needed }) => with(
                &|l| {
                    format!(
                        "the timbers have only {} in common along the row, {} are needed",
                        is_only(is, l),
                        is_even(needed, l)
                    )
                },
                &|l| {
                    format!(
                        "die Hölzer haben entlang der Reihe nur {} gemeinsam, nötig sind {}",
                        is_only(is, l),
                        is_even(needed, l)
                    )
                },
            ),
            Self::Lack(Lack::AtEnd { of, is, needed }) => with(
                &|l| {
                    format!(
                        "they would sit only {} from the end of {}, {} are needed",
                        is_only(is, l),
                        doc.model.called(of),
                        is_even(needed, l)
                    )
                },
                &|l| {
                    format!(
                        "sie säßen nur {} vom Ende von {}, nötig sind {}",
                        is_only(is, l),
                        doc.model.called(of),
                        is_even(needed, l)
                    )
                },
            ),
            Self::Lack(Lack::Blocked(None)) => Message::new(
                "other timbers or bores are in the way",
                "andere Hölzer oder Bohrungen sind im Weg",
            ),
            Self::Lack(Lack::Blocked(Some(InTheWay::Timber { id, is, needed }))) => with(
                &|l| {
                    format!(
                        "{} is in the way behind the heads: there is room for {}, screw and driver need {}",
                        doc.model.called(id),
                        is_only(is, l),
                        is_even(needed, l)
                    )
                },
                &|l| {
                    format!(
                        "hinter den Köpfen ist {} im Weg: Platz ist für {}, Schraube und Schrauber brauchen {}",
                        doc.model.called(id),
                        is_only(is, l),
                        is_even(needed, l)
                    )
                },
            ),
            Self::Lack(Lack::Blocked(Some(InTheWay::Round { joint, is, needed }))) => with(
                &|l| {
                    let what = joint.map_or("another row of screws".to_owned(), |joint| {
                        format!("joint {joint}")
                    });
                    format!(
                        "{what} is in the way: {} from the screws, {} are needed",
                        is_only(is, l),
                        is_even(needed, l)
                    )
                },
                &|l| {
                    let what = joint.map_or("eine andere Schraubenreihe".to_owned(), |joint| {
                        format!("Verbindung {joint}")
                    });
                    format!(
                        "{what} ist im Weg: {} von den Schrauben, nötig sind {}",
                        is_only(is, l),
                        is_even(needed, l)
                    )
                },
            ),
            Self::Lack(Lack::TooMany) => Message::new(
                "a row may have 500 screws at most",
                "eine Reihe darf höchstens 500 Schrauben haben",
            ),
            Self::NoTimber => Message::new(
                "no timber of a floor lies below. On concrete a wall is anchored in another way",
                "darunter liegt kein Holz einer Decke. Auf Beton wird eine Wand anders verankert",
            ),
            Self::Wide { is, wanted } => with(
                &|l| {
                    format!(
                        "the timbers lie {} apart, more than the spacing of {}",
                        is_even(is, l),
                        round(wanted, l)
                    )
                },
                &|l| {
                    format!(
                        "die Hölzer liegen {} auseinander, weiter als der Abstand von {}",
                        is_even(is, l),
                        round(wanted, l)
                    )
                },
            ),
            Self::Parted { is, wanted } => with(
                &|l| {
                    format!(
                        "other timbers or bores leave up to {} without a screw, more than the spacing of {}",
                        is_even(is, l),
                        round(wanted, l)
                    )
                },
                &|l| {
                    format!(
                        "an anderen Hölzern oder Bohrungen bleiben bis zu {} ohne Schraube, mehr als der Abstand von {}",
                        is_even(is, l),
                        round(wanted, l)
                    )
                },
            ),
            Self::Bare(long) => with(
                &|l| {
                    format!(
                        "under {} of the plate there is no timber for the row",
                        round(long, l)
                    )
                },
                &|l| {
                    format!(
                        "unter {} der Schwelle liegt kein Holz für die Reihe",
                        round(long, l)
                    )
                },
            ),
            Self::Open { is, of } => Message::new(
                format!("at {is} of {of} screws there is only the sheet below"),
                format!("bei {is} von {of} Schrauben liegt nur die Platte darunter"),
            ),
            Self::Air { is, of } => {
                let set = of.saturating_sub(is);
                Message::new(
                    format!(
                        "{set} of {of} screws down set; at the other {is} there is no timber below"
                    ),
                    format!(
                        "{set} von {of} Schrauben nach unten gesetzt, {} fehlt unten das Holz",
                        match is {
                            1 => "bei der anderen".to_owned(),
                            many => format!("bei den anderen {many}"),
                        }
                    ),
                )
            }
            Self::Single(apart) => with(
                &|l| {
                    format!(
                        "one row instead of two, which would be only {} apart",
                        round(apart, l)
                    )
                },
                &|l| {
                    format!(
                        "eine Reihe statt zwei, die nur {} auseinander wären",
                        round(apart, l)
                    )
                },
            ),
            Self::Thin(thin) => {
                Message::new(thin.said(Language::English), thin.said(Language::German))
            }
            Self::Gone => Message::new(
                "the screws are gone, as there is nothing left to screw together there",
                "die Schrauben sind entfallen, denn dort gibt es nichts mehr zu verschrauben",
            ),
        }
    }
}

/// Whether the wall that is hit has a stud lying flat there already.
fn is_flat(doc: &Doc, want: &Want) -> bool {
    let at_start = want
        .key
        .starts_with(&format!("tee/w{}-start/", want.walls.0));
    let guest = wall_of(doc, want.walls.0).and_then(|(_, wall)| wall.chosen(at_start));
    let host = want.walls.1.and_then(|wall| wall_of(doc, wall));
    let host = host.map(|(_, wall)| wall.tee_rules());
    let rules = guest.and_then(|own| own.details.tee).or(host);
    rules.is_some_and(|own| own.base == Backing::Flat)
}

fn is_narrow(what: What) -> bool {
    matches!(
        what,
        What::Lack(Lack::NoSecond | Lack::Narrow { .. } | Lack::Apart(_))
    )
}

/// The line that helps against a remark. What depends on where the timbers are was tried.
fn help(doc: &Doc, want: &Want, what: What, tried: &Tried) -> Option<Message> {
    let is_batten = Situation::BATTENS.contains(&want.situation);
    // Where a timber is in the way of the driver, a line for this place alone comes before one for the whole wall.
    if let What::Lack(lack @ Lack::Blocked(_)) = what
        && !is_batten
        && let Some(other) = other_side(doc, want, lack, tried)
    {
        return Some(other);
    }
    if matches!(what, What::Lack(_)) && tried.is_free {
        let d = |language| short(want.rule.diameter, language);
        let (name, wort) = match is_batten {
            true => (foot_batten_rules::SCREW.name, "anschlagholz_schraube"),
            false => (screw_rules::SCREW.name, "schraube"),
        };
        return Some(Message::new(
            format!(
                "With “{name}={}” and no length the program looks for one that fits.",
                d(Language::English)
            ),
            format!(
                "Mit „{wort}={}“ ohne Länge sucht das Programm eine, die passt.",
                d(Language::German)
            ),
        ));
    }
    if let What::Thin(Thin {
        is_of_place: true,
        better: Some((diameter, _)),
        ..
    }) = what
    {
        let rule = ScrewRule {
            diameter,
            length: None,
            ..want.rule
        };
        let lines = way_for_one_end(doc, want, &rule)?;
        return Some(Message::new(
            format!("This place has a detail of its own, so with {}.", lines.en),
            format!(
                "Diese Stelle hat ein eigenes Detail, darum mit {}.",
                lines.de
            ),
        ));
    }
    let is_narrow = is_narrow(what);
    match want.situation {
        Situation::BattenFloor if what == What::Lack(Lack::NoSecond) => {
            return Some(Message::new(
                "Where it lies between two joists, a blocking below it gives the screws hold.",
                "Liegt es zwischen zwei Balken, gibt ein Füllholz darunter den Schrauben Halt.",
            ));
        }
        Situation::BattenFloor if matches!(what, What::Air { .. }) => {
            return Some(Message::new(
                "Blocking between the joists gives these hold, or put screws into the joists by hand.",
                "Füllhölzer zwischen den Balken geben diesen Halt, oder man setzt von Hand Schrauben in die Balken.",
            ));
        }
        Situation::Foot | Situation::Head
            if !tried.has_rim
                && (is_narrow
                    || matches!(what, What::Lack(Lack::Blocked(_) | Lack::AtEnd { .. }))) =>
        {
            return Some(Message::new(
                "A rim gives the plate timber all along.",
                "Eine Randbohle gibt der Schwelle auf ganzer Länge Holz.",
            ));
        }
        _ => {}
    }
    let What::Lack(lack) = what else { return None };
    // Its screws have no side to choose.
    if is_batten {
        return (lack == Lack::Blocked(None)).then(|| {
            Message::new(
                "The driver needs room behind the heads as well.",
                "Auch der Schrauber braucht hinter den Köpfen Platz.",
            )
        });
    }
    if !tried.is_any
        || matches!(
            lack,
            Lack::NoSecond | Lack::Apart(_) | Lack::Thick(_) | Lack::TooMany
        )
    {
        return None;
    }
    let other = other_side(doc, want, lack, tried);
    let thinner = || thinner_screw(doc, want, tried);
    other
        .or_else(thinner)
        .or_else(|| no_way(want, lack, tried, |lack| What::Lack(lack).said(doc)))
}

impl Remark {
    pub fn new(doc: &Doc, want: &Want, what: What, tried: &Tried) -> Self {
        Self {
            key: want.key.clone(),
            situation: want.situation,
            place: place_of(doc, want),
            what,
            why: what.said(doc),
            is_partly: false,
            help: help(doc, want, what, tried),
            may_lie_flat: want.situation == Situation::Tee
                && is_narrow(what)
                && !is_flat(doc, want),
        }
    }

    /// The same with the way that helps, now that somebody hears it.
    fn with_way(&self, doc: &Doc, studs: &mut FlatStuds) -> Self {
        let mut own = self.clone();
        if std::mem::take(&mut own.may_lie_flat) {
            own.help = studs.way(doc, &own.key).or(own.help);
        }
        own
    }

    /// What is wrong with it, without the place.
    pub fn why(&self, language: Language) -> String {
        self.why.get(language).to_owned()
    }

    fn is_thin(&self) -> bool {
        matches!(self.what, What::Thin(_))
    }

    /// The usual screw at the usual timber: that is told where somebody asks, and not at every change.
    fn is_usual(&self) -> bool {
        self.is_thin() && Situation::BATTENS.contains(&self.situation)
    }

    /// Whether nobody needs to hear it who knows the other one. That a joist lies elsewhere is so beside about every second
    /// wall: for the timbers of a drawing it is told once, and `model.check` has all of them.
    fn is_heard(&self, known: &Self) -> bool {
        let is_counted = matches!(self.what, What::Open { .. } | What::Air { .. })
            && Situation::BATTENS.contains(&self.situation);
        let is_same = self.situation == known.situation && self.what.kind() == known.what.kind();
        self.is_like(known) || (is_counted && is_same)
    }

    fn is_like(&self, other: &Self) -> bool {
        self.key == other.key && self.what.kind() == other.what.kind()
    }

    /// One finding of `model.check` for it.
    fn finding(&self, places: &[&Message]) -> Finding {
        let severity = if self.what.is_none() && !self.is_partly {
            Severity::Warning
        } else {
            Severity::Hint
        };
        let said = said_of(self, places);
        Finding::new("element_screws", severity, said)
    }
}

/// What came up when the timbers of a want were looked at. `is_partly` says that there are screws at this place.
pub(crate) fn remarks_of(
    doc: &Doc,
    want: &Want,
    found: &Found,
    is_partly: bool,
    tried: &Tried,
) -> Vec<Remark> {
    let mut all: Vec<What> = found.lacks.iter().map(|lack| What::Lack(*lack)).collect();
    if let Some(is) = found.is_wide {
        let wanted = want.rule.spacing;
        all.push(What::Wide { is, wanted });
    }
    if let Some(is) = found.is_parted {
        let wanted = want.rule.spacing;
        all.push(What::Parted { is, wanted });
    }
    all.extend(found.is_bare.map(What::Bare));
    all.extend(found.is_single.map(What::Single));
    all.extend(found.is_open.map(|(is, of)| What::Open { is, of }));
    all.extend(found.is_air.map(|(is, of)| What::Air { is, of }));
    let needed = THREAD * want.rule.diameter;
    let thin = found.rows.iter().filter(|row| row.holds < needed - 0.05);
    // What has no timber behind it at any place says nothing about the length.
    let has_wood = found.is_open.is_none_or(|(is, of)| is < of);
    let thin = thin.filter(|_| has_wood);
    let thin = thin.min_by(|a, b| a.holds.total_cmp(&b.holds));
    let preset = ScrewRule::preset(want.situation);
    let is_preset = preset
        .is_some_and(|own| (own.diameter, own.length) == (want.rule.diameter, want.rule.length));
    all.extend(thin.map(|row| {
        What::Thin(Thin {
            length: Some(row.length),
            holds: (row.holds, row.holds),
            needed,
            better: row.better.map(|own| (own.diameter, Some(own.length))),
            is_preset,
            is_batten: Situation::BATTENS.contains(&want.situation),
            is_of_place: is_of_place(doc, want),
        })
    }));
    let mut out: Vec<Remark> = Vec::new();
    for what in all {
        let mut own = Remark::new(doc, want, what, tried);
        own.is_partly = is_partly;
        if !out.iter().any(|other| other.is_like(&own)) {
            out.push(own);
        }
    }
    out
}

/// One sentence about several places that have the same.
fn said_of(remark: &Remark, places: &[&Message]) -> Message {
    let named = |of: fn(&Message) -> &str| {
        let mut names: Vec<&str> = Vec::new();
        for place in places {
            if !names.contains(&of(place)) {
                names.push(of(place));
            }
        }
        names.join(", ")
    };
    let (en, de) = (named(|place| &place.en), named(|place| &place.de));
    let Text {
        en: situation_en,
        de: situation_de,
    } = situation_name(remark.situation);
    let why = &remark.why;
    let (none_en, none_de) = match (remark.what.is_none(), remark.is_partly) {
        (true, false) => ("no screws, ", "keine Schrauben, "),
        (true, true) => (
            "no screws in some places, ",
            "stellenweise keine Schrauben, ",
        ),
        _ => ("", ""),
    };
    let help = |of: fn(&Message) -> &str| {
        let help = remark.help.as_ref().map(|help| format!(" {}", of(help)));
        help.unwrap_or_default()
    };
    Message::new(
        format!(
            "{situation_en} ({en}): {none_en}{}.{}",
            why.en,
            help(|m| &m.en)
        ),
        format!(
            "{situation_de} ({de}): {none_de}{}.{}",
            why.de,
            help(|m| &m.de)
        ),
    )
}

/// Those that say the same, the first one with the numbers of all.
fn grouped<'a>(doc: &Doc, remarks: &[&'a Remark]) -> Vec<(Remark, Vec<&'a Remark>)> {
    let mut groups: Vec<(Remark, Vec<&Remark>)> = Vec::new();
    for remark in remarks {
        let is_same = |(own, _): &&mut (Remark, Vec<&Remark>)| {
            own.situation == remark.situation
                && (own.what.is_told_with(&remark.what) || own.why == remark.why)
                && own.is_partly == remark.is_partly
                && own.help == remark.help
        };
        let Some((own, all)) = groups.iter_mut().find(is_same) else {
            groups.push(((*remark).clone(), vec![*remark]));
            continue;
        };
        match (&mut own.what, remark.what) {
            (What::Open { is, of }, What::Open { is: more, of: all })
            | (What::Air { is, of }, What::Air { is: more, of: all }) => {
                (*is, *of) = (is.saturating_add(more), of.saturating_add(all));
            }
            (What::Parted { is, .. }, What::Parted { is: more, .. }) => *is = is.max(more),
            (What::Thin(own), What::Thin(other)) => *own = own.and(other),
            _ => {}
        }
        if own.what.is_told_with(&remark.what) {
            own.why = own.what.said(doc);
        }
        all.push(*remark);
    }
    groups
}

fn places<'a>(remarks: &[&'a Remark]) -> Vec<&'a Message> {
    remarks.iter().map(|own| &own.place).collect()
}

/// Those that say the same are one sentence.
fn gathered(doc: &Doc, remarks: &[&Remark]) -> Vec<Message> {
    let mut studs = FlatStuds::default();
    let all = remarks.iter().map(|own| own.with_way(doc, &mut studs));
    let all: Vec<Remark> = all.collect();
    let groups = grouped(doc, &all.iter().collect::<Vec<_>>()).into_iter();
    let said = groups.map(|(first, all)| said_of(&first, &places(&all)));
    said.collect()
}

/// Everything there is to say about some walls, as one sentence for all places that have the same.
pub(crate) fn said_about(
    doc: &Doc,
    remarks: &[Remark],
    is_meant: impl Fn(&Remark) -> bool,
) -> Vec<Message> {
    let own: Vec<&Remark> = remarks.iter().filter(|own| is_meant(own)).collect();
    gathered(doc, &own)
}

/// The rules that a wall has for a situation: everywhere, at its start and at its end.
fn rules_of(doc: &Doc, wall: u32, situation: Situation) -> Option<[Option<ScrewRule>; 3]> {
    let (_, wall) = wall_of(doc, wall)?;
    if Situation::BATTENS.contains(&situation) {
        return Some([wall.details.foot_batten.map(|own| own.screw); 3]);
    }
    let of = |at: Option<bool>| wall.screw_rule(situation, at).copied();
    Some([of(None), of(Some(true)), of(Some(false))])
}

/// How many screws there are where: `Corner, 4 places: 24 screws 10 x 120, spacing up to 444. On the site.`
pub(crate) fn sums<'a>(
    rows: impl Iterator<Item = (&'a String, &'a Placed<'a>)>,
) -> Option<Message> {
    #[derive(Default)]
    struct Sum {
        places: BTreeSet<String>,
        /// By diameter and length in hundredths, and the head.
        screws: BTreeMap<(i64, i64, Option<ScrewHead>), u32>,
        spacing: f64,
        made: BTreeSet<bool>,
    }
    let hundredths = |value: f64| (value * 100.0).round() as i64;
    let mut all: Vec<(Situation, Sum)> = Vec::new();
    for (key, placed) in rows {
        let situation = placed.want.situation;
        let index = all.iter().position(|(own, _)| *own == situation);
        let index = index.unwrap_or_else(|| {
            all.push((situation, Sum::default()));
            all.len() - 1
        });
        let Some((_, sum)) = all.get_mut(index) else {
            continue;
        };
        let parts = &placed.row.fastener.parts;
        let size = (
            hundredths(parts.diameter),
            hundredths(placed.row.length),
            parts.screw_head,
        );
        *sum.screws.entry(size).or_default() += placed.row.count();
        sum.places.insert(base_of(key).to_owned());
        sum.spacing = sum.spacing.max(placed.row.spacing);
        sum.made.insert(placed.want.rule.is_in_workshop);
    }
    if all.is_empty() {
        return None;
    }
    all.sort_by_key(|(situation, _)| {
        let mut order = ScrewRule::situations().chain(Situation::BATTENS);
        order.position(|own| own == *situation)
    });
    let made: BTreeSet<bool> = all.iter().flat_map(|(_, sum)| &sum.made).copied().collect();
    let said = |language: Language| {
        let german = language == Language::German;
        let lines = all.iter().map(|(situation, sum)| {
            let screws = sum.screws.iter().map(|((d, length, head), count)| {
                let size = screw_name(*d as f64 / 100.0, *length as f64 / 100.0, *head, language);
                let word = match german {
                    true => plural(*count as usize, "Schraube", "Schrauben"),
                    false => plural(*count as usize, "screw", "screws"),
                };
                format!("{count} {word} {size}")
            });
            let screws = screws.collect::<Vec<_>>().join(", ");
            let places = sum.places.len();
            let name = situation_name(*situation).get(language);
            let word = match german {
                true => plural(places, "Stelle", "Stellen"),
                false => plural(places, "place", "places"),
            };
            let spacing = number(sum.spacing.round(), 0, language);
            let spacing = match (sum.spacing > 0.0, german) {
                (false, _) => String::new(),
                (true, true) => format!(", Abstand bis {spacing}"),
                (true, false) => format!(", spacing up to {spacing}"),
            };
            format!("{name}, {places} {word}: {screws}{spacing}.")
        });
        let lines = lines.collect::<Vec<_>>().join(" ");
        let mut made = made.iter();
        let made = match (made.next(), made.next(), german) {
            (Some(_), Some(_), true) => "Teils in der Werkstatt, teils auf der Baustelle.",
            (Some(_), Some(_), false) => "Some in the workshop, some on the site.",
            (Some(true), _, true) => "In der Werkstatt.",
            (Some(true), _, false) => "In the workshop.",
            (_, _, true) => "Auf der Baustelle.",
            (_, _, false) => "On the site.",
        };
        let proof = match german {
            true => "Vorgaben, kein Nachweis.",
            false => "Presets, not a proof.",
        };
        format!("{lines} {made} {proof}")
    };
    Some(Message::new(
        said(Language::English),
        said(Language::German),
    ))
}

/// The timbers that these rows bore.
fn bored<'a>(rows: impl Iterator<Item = &'a Placed<'a>>) -> BTreeSet<ElementId> {
    let own = rows.flat_map(|placed| {
        let bore = placed.want.rule.bore();
        let elements = placed.row.fastener.elements.iter().copied();
        elements.filter(move |id| match bore {
            ScrewBore::None => false,
            ScrewBore::First => !placed.last.contains(id),
            ScrewBore::Both => true,
        })
    });
    own.collect()
}

/// The situations of walls that had rows and lost the last one because their place went, not their rule: a floor that is
/// lifted off the wall, or a wall that no longer meets another one.
/// What was changed or deleted by hand did not go, `by_hand` are the keys of those places.
fn gone(before: &Doc, doc: &Doc, worked: &Worked<'_>, by_hand: &BTreeSet<&str>) -> Vec<Remark> {
    let was = before.constructions.iter().flat_map(|own| &own.screws);
    let was: BTreeMap<&str, &Want> = was.map(|want| (want.key.as_str(), want)).collect();
    let rows = before.element_screws.iter();
    let rows = rows.filter(|(_, row)| row.state == RowState::Rule);
    let rows = rows.filter_map(|(key, _)| was.get(base_of(key)).copied());
    let is_still = |want: &Want| {
        let is = |own: &Want| (own.walls.0, own.situation) == (want.walls.0, want.situation);
        let mut remarks = worked.remarks.iter();
        by_hand.contains(want.key.as_str())
            || worked.rows.values().any(|own| is(own.want))
            || remarks.any(|own| own.key == want.key)
    };
    let mut lost: BTreeMap<&str, &Want> = BTreeMap::new();
    for want in rows {
        let (own, other) = want.walls;
        let are_there = [Some(own), other].into_iter().flatten();
        let mut are_there = are_there.map(|wall| wall_of(doc, wall).is_some());
        if are_there.all(|is_there| is_there)
            && rules_of(doc, want.by, want.situation)
                .is_some_and(|own| own.iter().any(Option::is_some))
            && !is_still(want)
        {
            lost.insert(want.key.as_str(), want);
        }
    }
    let lost = lost.into_values();
    lost.map(|want| Remark::new(before, want, What::Gone, &Tried::default()))
        .collect()
}

/// Says how many rows went because no rule is left for them, where the walls are still there.
fn say_taken(before: &Doc, doc: &Doc) -> Option<Message> {
    let was = before.constructions.iter().flat_map(|own| &own.screws);
    let was: BTreeMap<&str, &Want> = was.map(|want| (want.key.as_str(), want)).collect();
    let rows = before.element_screws.iter();
    let rows = rows.filter(|(_, row)| row.state == RowState::Rule);
    let taken = rows.filter_map(|(key, _)| {
        let want = was.get(base_of(key)).copied()?;
        let (own, other) = want.walls;
        let mut walls = [Some(own), other, Some(want.by)].into_iter().flatten();
        let is_there = walls.all(|wall| wall_of(doc, wall).is_some());
        let rules = rules_of(doc, want.by, want.situation).filter(|_| is_there)?;
        rules.iter().all(Option::is_none).then_some(want)
    });
    let taken: Vec<&Want> = taken.collect();
    let count = taken.len();
    let names = |language: Language| {
        let mut all: Vec<(Situation, Vec<String>)> = Vec::new();
        for want in &taken {
            let place = place_of(before, want).get(language).to_owned();
            match all.iter_mut().find(|(own, _)| *own == want.situation) {
                Some((_, places)) if places.contains(&place) => {}
                Some((_, places)) => places.push(place),
                None => all.push((want.situation, vec![place])),
            }
        }
        let all = all.iter().map(|(situation, places)| {
            let name = situation_name(*situation).get(language);
            format!("{name} ({})", places.join(", "))
        });
        all.collect::<Vec<_>>().join(", ")
    };
    (count > 0).then(|| {
        Message::new(
            format!(
                "{count} {} of screws taken away: no rule wants {} any more. {}.",
                plural(count, "row", "rows"),
                plural(count, "it", "them"),
                names(Language::English)
            ),
            format!(
                "{count} {} entfernt: Keine Regel verlangt sie mehr. {}.",
                plural(count, "Schraubenreihe", "Schraubenreihen"),
                names(Language::German)
            ),
        )
    })
}

/// Says what is new after a change: how many screws there are where a rule was changed, and what is not as it wants it.
pub(crate) fn say_new(
    before: &Doc,
    doc: &Doc,
    worked: &Worked<'_>,
    known: &[Remark],
    by_hand: &BTreeSet<&str>,
    notes: &mut Vec<Message>,
) {
    let mut changed: BTreeMap<(u32, Situation), bool> = BTreeMap::new();
    for want in &worked.wants {
        changed.entry((want.by, want.situation)).or_insert_with(|| {
            let was = rules_of(before, want.by, want.situation);
            was.is_some() && was != rules_of(doc, want.by, want.situation)
        });
    }
    // Where a floor comes on walls that have a rule for it, nobody has heard of these screws yet.
    let had: BTreeSet<Situation> = before
        .element_screws
        .iter()
        .map(|(_, row)| row.situation)
        .collect();
    let is_changed = |want: &Want| {
        !had.contains(&want.situation) || changed.get(&(want.by, want.situation)) == Some(&true)
    };
    notes.extend(sums(
        worked.rows.iter().filter(|(_, own)| is_changed(own.want)),
    ));
    let rows = worked.rows.values().filter(|own| is_changed(own.want));
    let on_site = rows.filter(|own| !own.want.rule.is_in_workshop);
    notes.extend(say_open(doc, on_site.map(|own| &own.row.fastener)));
    notes.extend(say_taken(before, doc));
    let gone = gone(before, doc, worked, by_hand);
    let new = worked.remarks.iter();
    let new = new.filter(|own| !own.is_usual() && !known.iter().any(|old| own.is_heard(old)));
    let new: Vec<&Remark> = new.chain(&gone).collect();
    notes.extend(gathered(doc, &new));
    let had_rows = before.element_screws.iter().next().is_some();
    if !had_rows && worked.rows.values().any(|own| is_changed(own.want)) {
        let count = bored(worked.rows.values()).len();
        if count > 0 {
            notes.push(Message::new(
                format!(
                    "{count} {} for them, so {} another production number.",
                    plural(count, "part is bored", "parts are bored"),
                    plural(count, "it gets", "they get")
                ),
                format!(
                    "{count} {} dafür gebohrt und {} eine andere Produktionsnummer.",
                    plural(count, "Teil wird", "Teile werden"),
                    plural(count, "bekommt", "bekommen")
                ),
            ));
        }
    }
    let wants_second =
        |rule: &ScrewRule| rule.diameter > BORED_ABOVE && rule.bore() == ScrewBore::First;
    let mut known = before.constructions.iter().flat_map(|own| &own.screws);
    let rows = worked.rows.values().map(|own| own.want);
    let new = rows.filter(|want| is_changed(want) && wants_second(&want.rule));
    let new: BTreeSet<Situation> = new.map(|want| want.situation).collect();
    // The timber beside the bottom plate has no such value, and the one of the foot is about other screws.
    let has_value = |own: &Situation| !Situation::BATTENS.contains(own);
    let is_open = new.iter().any(has_value);
    let is_known = had_rows
        && known.any(|want| wants_second(&want.rule) && (!is_open || has_value(&want.situation)));
    if !is_known && !new.is_empty() {
        let (en, de) = match is_open {
            true => (" (“screw_bore=both”)", " („vorgebohrt=beide“)"),
            false => ("", ""),
        };
        notes.push(Message::new(
            format!("Above 6 mm the second timber needs a bore as well, unless the approval of the screw says otherwise{en}."),
            format!("Über 6 mm braucht auch das zweite Holz eine Bohrung, wenn die Zulassung der Schraube nichts anderes sagt{de}."),
        ));
    }
}

/// The findings of `model.check`.
pub(crate) fn check(doc: &Doc, is_in_scope: impl Fn(u64) -> bool + Copy) -> Vec<Finding> {
    let remarks = told(doc);
    let wants = doc.constructions.iter().flat_map(|own| {
        let wants = own.screws.iter();
        wants.map(move |want| (want.key.as_str(), (own, want)))
    });
    let wants: BTreeMap<&str, _> = wants.collect();
    let parts = |remark: &Remark| -> Vec<ElementId> {
        let want = wants.get(remark.key.as_str());
        let ids = want.into_iter().flat_map(|(own, want)| {
            let keys = want.first.iter().chain(&want.second);
            keys.filter_map(|key| own.part(key))
        });
        ids.collect()
    };
    let is_meant = |own: &&Remark| parts(own).iter().any(|id| is_in_scope(id.0));
    let mut studs = FlatStuds::default();
    let meant = remarks.iter().filter(is_meant);
    let meant: Vec<Remark> = meant.map(|own| own.with_way(doc, &mut studs)).collect();
    // Beside every wall of a storey lies such a timber: what they have in common is one finding.
    let is_batten = |own: &&Remark| Situation::BATTENS.contains(&own.situation);
    let meant = meant.iter().filter(|own| !own.is_usual());
    let (battens, others): (Vec<&Remark>, Vec<&Remark>) = meant.partition(is_batten);
    // That a screw holds with less than its whole thread is about the rule and not about one place.
    let (thin, others): (Vec<&Remark>, Vec<&Remark>) =
        others.into_iter().partition(|own| own.is_thin());
    let others = others.into_iter().map(|own| (own.clone(), vec![own]));
    let groups = others.chain(grouped(doc, &thin));
    let groups = groups.chain(grouped(doc, &battens));
    let found = groups.map(|(first, all)| {
        let mut finding = first.finding(&places(&all));
        let mut ids: Vec<ElementId> = Vec::new();
        for id in all.into_iter().flat_map(parts) {
            if !ids.contains(&id) {
                ids.push(id);
            }
        }
        let place = ids.first().and_then(|id| doc.model.element(*id));
        finding.place = place.and_then(|own| Some(own.bounds()?.centre()));
        finding.elements = ids.into_iter().map(|id| id.0).collect();
        finding
    });
    let mut found: Vec<Finding> = found.collect();
    found.extend(screwless::check(doc, &remarks, is_in_scope));
    found.extend(thin_battens(doc, &remarks, is_in_scope));
    found.extend(foot_battens::check(doc, is_in_scope));
    found
}

/// One finding for all rows beside bottom plates that hold with less thread than is usual.
fn thin_battens(
    doc: &Doc,
    remarks: &[Remark],
    is_in_scope: impl Fn(u64) -> bool,
) -> Option<Finding> {
    let wants = doc.constructions.iter().flat_map(|own| {
        let wants = own.screws.iter();
        wants.map(move |want| (want.key.as_str(), (own, want)))
    });
    let wants: BTreeMap<&str, _> = wants.collect();
    let mut elements: Vec<ElementId> = Vec::new();
    let mut places: Vec<&Message> = Vec::new();
    let (mut least, mut most, mut usual) = (f64::MAX, 0.0_f64, 0.0_f64);
    for remark in remarks.iter().filter(|own| own.is_usual()) {
        let Some((own, want)) = wants.get(remark.key.as_str()) else {
            continue;
        };
        let first = want.first.iter().filter_map(|key| own.part(key));
        let first: Vec<ElementId> = first.filter(|id| is_in_scope(id.0)).collect();
        let What::Thin(Thin { holds, needed, .. }) = remark.what else {
            continue;
        };
        if first.is_empty() {
            continue;
        }
        (least, most, usual) = (least.min(holds.0), most.max(holds.1), usual.max(needed));
        elements.extend(
            first
                .iter()
                .filter(|id| !elements.contains(id))
                .copied()
                .collect::<Vec<_>>(),
        );
        if !places.contains(&&remark.place) {
            places.push(&remark.place);
        }
    }
    let place = elements.first().and_then(|id| doc.model.element(*id));
    let place = place.and_then(|own| Some(own.bounds()?.centre()));
    let threads = |language: Language| {
        let tenth = |value: f64| short((value * 10.0 + 1e-6).floor() / 10.0, language);
        let (low, high) = (tenth(least), tenth(most));
        let to = match language {
            Language::German => "bis",
            Language::English => "to",
        };
        if low == high {
            low
        } else {
            format!("{low} {to} {high}")
        }
    };
    let named = |of: fn(&Message) -> &str| {
        let names = places.iter().map(|own| of(own));
        names.collect::<Vec<_>>().join(", ")
    };
    (!elements.is_empty()).then(|| {
        let said = Message::new(
            format!(
                "Fixing batten ({}): the screws hold with {} of their thread, {} are usual.",
                named(|own| &own.en),
                threads(Language::English),
                short(usual, Language::English)
            ),
            format!(
                "Anschlagholz ({}): die Schrauben halten mit {} Gewinde, üblich sind {}.",
                named(|own| &own.de),
                threads(Language::German),
                short(usual, Language::German)
            ),
        );
        let mut finding = Finding::new("element_screws", Severity::Hint, said);
        finding.place = place;
        finding.elements = elements.into_iter().map(|id| id.0).collect();
        finding
    })
}
