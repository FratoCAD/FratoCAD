//! Bolts, screws and steel parts on kept plans: how a plan, a view and a joint are to show them, and what the drawing says
//! of each of them. How they look is described in `docs/specs/plans.md`, "Fasteners".

use std::collections::{BTreeMap, BTreeSet};

use frato_command::{Fallback, Language, Message, ParamKind, ParamSpec, plural};
use frato_drawing::{
    Drilled, FastenerLook, FastenerShape, FastenersMeasured, PlanFastener, PlanFasteners, Thing,
    ThingKind,
};
use frato_geom::Aabb;
use frato_timber::FastenerKind;
use serde::{Deserialize, Serialize};

use super::seen::Seen;
use super::stored::{Change, Drawing, source_of, view_of};
use crate::hardware::{Article, FastenerItem, Hardware, Hole};
use crate::params::Args;
use crate::specs::{choice, p};

/// So many joints are named in an answer, the others are counted.
const MOST_JOINTS: usize = 3;

/// How fasteners are shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Look {
    True,
    Symbol,
    None,
}

/// Which distances between them are written.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Measured {
    #[default]
    No,
    Groups,
    All,
}

impl Measured {
    /// The choice that says it.
    pub fn key(self) -> &'static str {
        match self {
            Self::No => "no",
            Self::Groups => "groups",
            Self::All => "each",
        }
    }
}

impl Measured {
    fn is_no(&self) -> bool {
        *self == Self::No
    }
}

/// What a plan is asked for about its fasteners.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct Ask {
    /// Without it they are drawn with their shape and nothing is said of them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    look: Option<Look>,
    #[serde(default, skip_serializing_if = "Measured::is_no")]
    measured: Measured,
    /// That of single views and joints, by their keys. The plan keeps it with its views and with what was changed by
    /// hand.
    #[serde(skip)]
    pub looks: BTreeMap<String, Look>,
}

pub(crate) const FASTENERS: &str = "fasteners";
pub(crate) const MEASURED: &str = "fasteners_measured";

static LOOKS: [frato_command::Choice; 3] = [
    frato_command::Choice {
        also: &["echt", "form", "wahr", "echte form", "shape"],
        ..choice("true", "True shape", "Wahre Form")
    },
    frato_command::Choice {
        also: &["sign", "ja", "yes"],
        ..choice("symbol", "Symbols", "Zeichen")
    },
    frato_command::Choice {
        also: &["keine", "ohne", "off", "nein", "no"],
        ..choice("none", "Not shown", "Aus")
    },
];

static MEASURES: [frato_command::Choice; 3] = [
    frato_command::Choice {
        also: &["nein", "none", "keine"],
        ..choice("no", "None", "Keine")
    },
    frato_command::Choice {
        also: &["gruppen"],
        ..choice(
            "groups",
            "First and last of a joint",
            "Erstes und letztes je Verbindung",
        )
    },
    // Not `all`: that word means all parts on the line of `drawing.new`.
    frato_command::Choice {
        also: &["jedes", "jeden", "jede"],
        ..choice("each", "Every single one", "Jedes einzelne")
    },
];

/// The parameters for a new plan.
pub(super) const NEW_LOOK: ParamSpec = ParamSpec {
    fallback: Fallback::Text("symbol"),
    ..LOOK
};
pub(super) const NEW_MEASURED: ParamSpec = ParamSpec {
    fallback: Fallback::Text("no"),
    ..MEASURE
};

/// The same for one that is there.
pub(super) const LOOK: ParamSpec = p(
    FASTENERS,
    "Fasteners",
    "Verbindungsmittel",
    ParamKind::Choice(&LOOKS),
    Fallback::Optional,
);
pub(super) const MEASURE: ParamSpec = p(
    MEASURED,
    "Distances of the fasteners",
    "Abstände der Verbindungsmittel",
    ParamKind::Choice(&MEASURES),
    Fallback::Optional,
);

impl Look {
    pub fn of(args: &Args) -> Option<Self> {
        Some(match args.choice(FASTENERS)? {
            "true" => Self::True,
            "none" => Self::None,
            _ => Self::Symbol,
        })
    }

    fn drawn(self) -> FastenerLook {
        match self {
            Self::True => FastenerLook::True,
            Self::Symbol => FastenerLook::Symbol,
            Self::None => FastenerLook::None,
        }
    }
}

impl Ask {
    pub fn of(args: &Args) -> Self {
        Self {
            look: Look::of(args),
            measured: measured(args).unwrap_or_default(),
            looks: BTreeMap::new(),
        }
    }

    /// Whether the plan says nothing of them.
    pub fn is_plain(&self) -> bool {
        *self == Self::default()
    }

    /// What the drawing needs to know.
    pub fn drawn(&self, items: Vec<PlanFastener>) -> PlanFasteners {
        let looks = self.looks.iter();
        PlanFasteners {
            items: items.into_iter().map(Into::into).collect(),
            look: self.look.map(Look::drawn),
            looks: looks
                .map(|(key, look)| (key.clone(), look.drawn()))
                .collect(),
            measured: match self.measured {
                Measured::No => FastenersMeasured::No,
                Measured::Groups => FastenersMeasured::Groups,
                Measured::All => FastenersMeasured::All,
            },
        }
    }
}

pub(super) fn measured(args: &Args) -> Option<Measured> {
    Some(match args.choice(MEASURED)? {
        "groups" => Measured::Groups,
        "each" => Measured::All,
        _ => Measured::No,
    })
}

/// The keys of the fasteners that a thing on a plan stands for: its own, or those of all joints whose label it is.
pub(super) fn meant_by(thing: &Thing) -> Vec<String> {
    match thing.kind {
        ThingKind::Fastener => vec![thing.key.clone()],
        ThingKind::Fastening => {
            let keys = std::iter::once(&thing.key).chain(&thing.also);
            let mut keys: Vec<String> = keys.filter_map(|key| of_label(key)).collect();
            keys.sort_unstable();
            keys.dedup();
            keys
        }
        _ => Vec::new(),
    }
}

/// `front/fastener/j4` for `front/fastening/j4/bolt`, also in the view of a further source.
fn of_label(key: &str) -> Option<String> {
    let view = view_of(key);
    let joint = key.get(view.len()..)?.split('/').nth(2)?;
    Some(format!("{view}/fastener/{joint}"))
}

/// What the joints of these keys hold, for all of it is shown in the same way: `Verbindung #1: 2 Bolzen, 1 Blech`.
pub(super) fn said_of(keys: &BTreeSet<String>, seen: &Seen) -> Message {
    let joints: BTreeSet<(u64, u64)> = keys
        .iter()
        .filter_map(|key| {
            let (source, key) = source_of(key);
            let joint = key.split('/').nth(2)?.strip_prefix('j')?;
            Some((source, joint.parse().ok()?))
        })
        .collect();
    let named = joints.iter().take(MOST_JOINTS).map(|(source, joint)| {
        let mut counts: BTreeMap<FastenerShape, usize> = BTreeMap::new();
        let input = seen.input_of(*source);
        let all = input.into_iter().flat_map(|input| &input.fasteners.items);
        for own in all.filter(|own| own.joint == *joint) {
            *counts.entry(own.shape).or_default() += 1;
        }
        let words = counts.into_iter().map(|(shape, count)| {
            let (en, de) = shape_names(shape, count);
            (format!("{count} {en}"), format!("{count} {de}"))
        });
        let (en, de): (Vec<String>, Vec<String>) = words.unzip();
        (
            format!("Joint #{joint}: {}", en.join(", ")),
            format!("Verbindung #{joint}: {}", de.join(", ")),
        )
    });
    let (mut en, mut de): (Vec<String>, Vec<String>) = named.unzip();
    let more = joints.len().saturating_sub(MOST_JOINTS);
    if more > 0 {
        en.push(format!("{more} more {}", plural(more, "joint", "joints")));
        de.push(format!(
            "{more} weitere {}",
            plural(more, "Verbindung", "Verbindungen")
        ));
    }
    let count = joints.len();
    Message::new(
        format!(
            "This counts for all fasteners of the {}. {}.",
            plural(count, "joint", "joints"),
            en.join("; ")
        ),
        format!(
            "Das gilt für alle Verbindungsmittel der {}. {}.",
            plural(count, "Verbindung", "Verbindungen"),
            de.join("; ")
        ),
    )
}

/// The name of so many of them.
pub(super) fn shape_names(shape: FastenerShape, n: usize) -> (&'static str, &'static str) {
    match shape {
        FastenerShape::Bolt => (plural(n, "bolt", "bolts"), "Bolzen"),
        FastenerShape::Rod => (
            plural(n, "threaded rod", "threaded rods"),
            plural(n, "Gewindestange", "Gewindestangen"),
        ),
        FastenerShape::Screw => (
            plural(n, "screw", "screws"),
            plural(n, "Schraube", "Schrauben"),
        ),
        FastenerShape::Peg => (
            plural(n, "wooden peg", "wooden pegs"),
            plural(n, "Holznagel", "Holznägel"),
        ),
        FastenerShape::Dowel => (plural(n, "dowel", "dowels"), "Stabdübel"),
        FastenerShape::Hole => (
            plural(n, "hole", "holes"),
            plural(n, "Bohrung", "Bohrungen"),
        ),
        FastenerShape::Plate => (plural(n, "plate", "plates"), plural(n, "Platte", "Platten")),
        FastenerShape::Folded => (
            plural(n, "hanger or bracket", "hangers or brackets"),
            plural(n, "Balkenschuh oder Winkel", "Balkenschuhe oder Winkel"),
        ),
    }
}

/// Whether a key is that of the fasteners of a joint in a view.
fn is_joint(key: &str) -> bool {
    let mut pieces = source_of(key).1.split('/').skip(1);
    pieces.next() == Some("fastener") && pieces.next().is_some()
}

impl Change {
    /// How it wants the fasteners of its joint. Hidden ones do not cover what lies behind them either.
    fn look(&self) -> Option<Look> {
        if self.hidden {
            Some(Look::None)
        } else {
            self.fasteners
        }
    }
}

impl Drawing {
    /// How single views and joints of a source show their fasteners, by the keys these have there.
    pub(super) fn fastener_looks(&self, source: u64) -> BTreeMap<String, Look> {
        let views = self.views.iter();
        let views = views.filter_map(|view| Some((view.id.clone(), view.fasteners?)));
        let joints = self.changes.iter().filter(|(key, _)| is_joint(key));
        let joints = joints.filter_map(|(key, change)| Some((key.clone(), change.look()?)));
        let own = views.chain(joints).filter_map(|(key, look)| {
            let (of, key) = source_of(&key);
            (of == source).then(|| (key.to_owned(), look))
        });
        own.collect()
    }

    /// Whether the view of this key leaves out all fasteners that say nothing else.
    pub(super) fn leaves_out_fasteners(&self, key: &str) -> bool {
        let view = self.view(view_of(key));
        let of_plan = || self.request().and_then(|request| request.fasteners.look);
        view.and_then(|view| view.fasteners).or_else(of_plan) == Some(Look::None)
    }

    /// How the plan shows its fasteners and which distances it writes.
    pub(super) fn fasteners(&self) -> (Look, Measured) {
        let own = self.request().map(|request| request.fasteners.clone());
        let own = own.unwrap_or_default();
        (own.look.unwrap_or(Look::True), own.measured)
    }

    /// How it shows those of the first joint that a thing stands for.
    pub(super) fn look_of(&self, thing: &Thing) -> Option<Look> {
        let key = meant_by(thing).into_iter().next()?;
        let own = self.changes.get(&key).and_then(Change::look);
        let view = self.view(view_of(&key));
        let of_view = || view.and_then(|view| view.fasteners);
        Some(own.or_else(of_view).unwrap_or(self.fasteners().0))
    }
}

// ---- what the drawing says of each ----

/// `M12 x 240` as a label writes it: without room around the sign, so that it is short.
fn short(text: &str) -> String {
    text.replace(" x ", "×")
}

fn pick(language: Language, en: &str, de: &str) -> String {
    match language {
        Language::German => de,
        Language::English => en,
    }
    .to_owned()
}

/// What a label says of a fastener behind the number: its kind where the measures do not tell it, the measures, and the
/// washers if they are not the usual ones.
fn text(article: &Article, hardware: &Hardware, language: Language) -> String {
    let measures = short(&article.measures(language));
    let (kind, washers) = match hardware {
        Hardware::Fastener { kind, washers, .. } => (*kind, washers.len()),
        _ => return format!("{} {measures}", article.title(language)),
    };
    let own = match kind {
        FastenerKind::Bolt | FastenerKind::Screw => measures,
        _ => format!("{} {measures}", article.title(language)),
    };
    let has_nut = matches!(kind, FastenerKind::Bolt | FastenerKind::Rod);
    let said = match (has_nut, washers) {
        (true, 0) => pick(language, "without washers", "ohne Scheiben"),
        (true, 1) => pick(language, "1 washer", "1 Scheibe"),
        (false, 1..) => pick(language, "with washer", "mit Scheibe"),
        _ => return own,
    };
    format!("{own}, {said}")
}

fn drilled(wood: &[(u64, f64, f64)]) -> Vec<Drilled> {
    let wood = wood.iter().copied();
    wood.map(|(part, from, to)| Drilled { part, from, to })
        .collect()
}

/// One of the model as the drawing takes it. `part` is the place of its body among the parts of the plan.
pub(crate) fn planned(
    item: &FastenerItem,
    part: usize,
    language: Language,
) -> Option<PlanFastener> {
    let article = &item.pieces.first()?.article;
    let text = text(article, &item.hardware, language);
    let world = |at| item.frame.point_to_world(at);
    let (shape, diameter, ends) = match &item.hardware {
        Hardware::Fastener {
            kind,
            diameter,
            length,
            ..
        } => {
            let shape = match kind {
                FastenerKind::Bolt => FastenerShape::Bolt,
                FastenerKind::Rod => FastenerShape::Rod,
                FastenerKind::Screw => FastenerShape::Screw,
                FastenerKind::Dowel => FastenerShape::Dowel,
                FastenerKind::Peg => FastenerShape::Peg,
                FastenerKind::Bore => FastenerShape::Hole,
            };
            let ends = [0.0, *length].map(|at| world(frato_geom::DVec3::Z * at));
            (shape, *diameter, ends)
        }
        sheet => {
            let around = Aabb::around(item.mesh.positions.iter().copied())?;
            let middle = world((around.min + around.max) / 2.0);
            let shape = match sheet {
                Hardware::Plate { .. } => FastenerShape::Plate,
                _ => FastenerShape::Folded,
            };
            (shape, 0.0, [middle; 2])
        }
    };
    Some(PlanFastener {
        joint: item.joint,
        line: item.line,
        shape,
        diameter,
        ends,
        seats: item.seats(),
        joins: item.elements.clone(),
        wood: drilled(&item.wood),
        part: Some(part),
        text,
    })
}

/// A hole in which nothing sits.
pub(crate) fn planned_hole(hole: &Hole, language: Language) -> PlanFastener {
    let diameter = frato_command::number(hole.diameter, 1, language);
    let tenth = diameter.strip_suffix(",0").or(diameter.strip_suffix(".0"));
    let diameter = tenth.unwrap_or(&diameter);
    PlanFastener {
        joint: hole.joint,
        line: hole.line,
        shape: FastenerShape::Hole,
        diameter: hole.diameter,
        ends: hole.ends,
        seats: Vec::new(),
        joins: hole.elements.clone(),
        wood: drilled(&hole.wood),
        part: None,
        text: format!("Ø{diameter}"),
    }
}

/// Where a plan says something of its fasteners there has to be a joint for it.
pub(super) fn not_one() -> Message {
    Message::new(
        "These are not the bolts, screws or steel parts of a joint; plancontents find=fastener lists them.",
        "Das sind keine Bolzen, Schrauben oder Stahlteile einer Verbindung; „planinhalt suchen=fastener“ listet sie auf.",
    )
}
