//! One fastener for every place where the chosen timbers cross. The rules are in
//! `docs/specs/frames.md`, section 2.

use std::collections::BTreeMap;

use frato_command::{
    Choice, CommandError, CommandGroup, CommandSpec, Fallback, Language, Message, Outcome,
    ParamKind, plural,
};
use frato_timber::crossing::{Fastened, Through, Unfastened, fasten, places};
use frato_timber::{
    ElementId, FastenerKind, FastenerParts, HoldingScrew, IssueKind, JointParams, Model, ModelError,
};
use serde_json::json;

use crate::braces::{listed, mm};
use crate::commands::{model_error, refused};
use crate::fasteners::{KINDS, WASHERS, depth, length};
use crate::hardware::Article;
use crate::modules::Module;
use crate::params::{Args, bad, need};
use crate::session::Session;
use crate::specs::{choice, p, spec, t};

pub(crate) static MODULE: Module = Module {
    specs: SPECS,
    run: |session, id, args| match id {
        "fastener.crossings" => session.fastener_crossings(args),
        _ => Err(CommandError::Unknown(id.to_owned())),
    },
    available: |session, _, _| session.need_elements(),
};

/// Most fasteners one command sets.
const MOST: usize = 1_000;

static WAYS: [Choice; 2] = [
    choice(
        "square",
        "Square to the lower timber",
        "Rechtwinklig zum unteren Holz",
    ),
    choice("plumb", "Plumb", "Lotrecht"),
];

static SPECS: &[CommandSpec] = &[spec(
    "fastener.crossings",
    t("fasten", "verschrauben"),
    t("Fasten crossings", "Kreuzungen verschrauben"),
    t(
        "Puts one bolt, screw or threaded rod into every place where the chosen timbers cross, such as rafters on purlins, from above through all that cross there. The length follows from the timbers. Places that have a fastener already are left alone.",
        "Setzt an jede Stelle, wo sich die gewählten Hölzer kreuzen, etwa Sparren auf Pfetten, einen Bolzen, eine Schraube oder eine Gewindestange, von oben durch alle Hölzer, die sich dort kreuzen. Die Länge folgt aus den Hölzern. Wo schon etwas sitzt, bleibt es dabei.",
    ),
    CommandGroup::Joint,
    None,
    &[
        p(
            "elements",
            "Elements (all that cross)",
            "Hölzer (alle, die sich kreuzen)",
            ParamKind::Elements,
            Fallback::Optional,
        ),
        p(
            "kind",
            "Kind",
            "Art",
            ParamKind::Choice(&KINDS),
            Fallback::Text("bolt"),
        ),
        length(
            "diameter",
            "Diameter (usual one if left out)",
            "Durchmesser (ohne Angabe der übliche)",
        ),
        length(
            "length",
            "Length (fits the timbers if left out)",
            "Länge (ohne Angabe passend zu den Hölzern)",
        ),
        p(
            "direction",
            "Direction",
            "Richtung",
            ParamKind::Choice(&WAYS),
            Fallback::Text("square"),
        ),
        p(
            "washers",
            "Washers",
            "Unterlegscheiben",
            ParamKind::Choice(&WASHERS),
            Fallback::Optional,
        ),
        depth(
            "head_depth",
            "Countersink for the head (depth)",
            "Kopfsenkung (Tiefe)",
        ),
        depth(
            "nut_depth",
            "Countersink for the nut (depth)",
            "Muttersenkung (Tiefe)",
        ),
    ],
)];

/// The name of so many fasteners.
pub(crate) fn kind_names(kind: FastenerKind, n: usize) -> (&'static str, &'static str) {
    match kind {
        FastenerKind::Bolt => (plural(n, "bolt", "bolts"), "Bolzen"),
        FastenerKind::Screw => (
            plural(n, "timber screw", "timber screws"),
            plural(n, "Holzschraube", "Holzschrauben"),
        ),
        FastenerKind::Peg => (
            plural(n, "wooden peg", "wooden pegs"),
            plural(n, "Holznagel", "Holznägel"),
        ),
        FastenerKind::Dowel => (plural(n, "dowel", "dowels"), "Stabdübel"),
        FastenerKind::Rod => (
            plural(n, "threaded rod", "threaded rods"),
            plural(n, "Gewindestange", "Gewindestangen"),
        ),
        FastenerKind::Bore => (
            plural(n, "hole", "holes"),
            plural(n, "Bohrung", "Bohrungen"),
        ),
    }
}

/// `8 × 240 mm`, with the number of each if there are several lengths.
pub(crate) fn sizes(parts: &FastenerParts, lengths: &[f64]) -> Message {
    let mut by_length: BTreeMap<u64, (f64, usize)> = BTreeMap::new();
    for length in lengths {
        // To a tenth of a millimetre; the key keeps the lengths in their order.
        let key = (length * 10.0).round().max(0.0) as u64;
        by_length.entry(key).or_insert((*length, 0)).1 += 1;
    }
    let sizes = |language: Language, pieces: &str| {
        let each = by_length.values().map(|(length, count)| {
            let article = Article::fastener(parts.kind, parts.diameter, *length);
            let size = format!("{} mm", article.measures_on_paper(language));
            if by_length.len() == 1 {
                size
            } else {
                format!("{size} ({count}{pieces})")
            }
        });
        each.collect::<Vec<_>>()
    };
    Message::new(
        listed(&sizes(Language::English, ""), "more lengths"),
        listed(&sizes(Language::German, " Stück"), "weitere Längen"),
    )
}

/// How many were set, by length.
fn summary(parts: &FastenerParts, lengths: &[f64]) -> Message {
    let n = lengths.len();
    let (en, de) = kind_names(parts.kind, n);
    let sizes = sizes(parts, lengths);
    Message::new(
        format!("{n} {en} {} set: {}.", plural(n, "was", "were"), sizes.en),
        format!(
            "{n} {de} {} gesetzt: {}.",
            plural(n, "wurde", "wurden"),
            sizes.de
        ),
    )
}

/// So many crossings got none, and why.
fn left_free(n: usize, en: &str, de: &str) -> Message {
    let (en, de) = (en.trim_end_matches('.'), de.trim_end_matches('.'));
    Message::new(
        format!("{n} {} got none: {en}.", plural(n, "crossing", "crossings")),
        format!(
            "{n} {} frei: {de}.",
            plural(n, "Kreuzung bleibt", "Kreuzungen bleiben")
        ),
    )
}

/// The crossings that got none, by reason.
#[derive(Default)]
struct LeftOut {
    fastened: usize,
    /// What sits where the head would be, and what where the nut would be.
    no_space: [Vec<ElementId>; 2],
    /// What the fastener is too short for, with the length needed most.
    too_short: Vec<ElementId>,
    enough: Option<(f64, Option<HoldingScrew>)>,
    no_wood: Vec<ElementId>,
    unfit: Vec<IssueKind>,
}

impl LeftOut {
    fn count(&self) -> usize {
        let no_space: usize = self.no_space.iter().map(Vec::len).sum();
        self.fastened + no_space + self.too_short.len() + self.no_wood.len() + self.unfit.len()
    }

    fn notes(&self, model: &Model, parts: &FastenerParts) -> Vec<Message> {
        let mut notes = Vec::new();
        let names = |ids: &[ElementId], more: &str| {
            let mut names: Vec<String> = Vec::new();
            for id in ids {
                let name = model.called(*id);
                if !names.contains(&name) {
                    names.push(name);
                }
            }
            listed(&names, more)
        };
        let [head, nut] = &self.no_space;
        for (ids, en, de) in [
            (head, "the head", "den Kopf"),
            (nut, "the nut", "die Mutter"),
        ] {
            if ids.is_empty() {
                continue;
            }
            notes.push(left_free(
                ids.len(),
                &format!("there is no room for {en}, {} is there", names(ids, "more")),
                &format!(
                    "Für {de} ist kein Platz, dort sitzt {}",
                    names(ids, "weitere")
                ),
            ));
        }
        if !nut.is_empty() {
            notes.push(Message::new(
                "Timber screws need no nut: give the same command once more with kind=screw.",
                "Holzschrauben brauchen keine Mutter: denselben Befehl noch einmal mit art=holzschraube geben.",
            ));
        }
        if let Some((needed, holds)) = self.enough {
            let length = parts.length.unwrap_or_default();
            let say = |language| {
                let mm = |value| mm(value, language);
                let needed = mm(needed);
                let (en, de) = match holds {
                    Some(one) if one.diameter < parts.diameter => {
                        let (d, l) = (mm(one.diameter), mm(one.length));
                        (
                            format!(
                                "it takes at least {needed} mm, which is too long for the wood; one of {d} x {l} mm holds"
                            ),
                            format!(
                                "nötig sind mindestens {needed} mm, dafür ist das Holz zu dünn; halten würde eine mit {d} x {l} mm"
                            ),
                        )
                    }
                    Some(one) => {
                        let sold = mm(one.length);
                        (
                            format!(
                                "it takes at least {needed} mm, the next usual length is {sold} mm"
                            ),
                            format!(
                                "nötig sind mindestens {needed} mm, die nächste übliche Länge ist {sold} mm"
                            ),
                        )
                    }
                    None if parts.kind != FastenerKind::Screw => (
                        format!("it takes at least {needed} mm"),
                        format!("nötig sind mindestens {needed} mm"),
                    ),
                    None => (
                        format!(
                            "it takes at least {needed} mm, and the wood is too thin for every usual screw"
                        ),
                        format!(
                            "nötig sind mindestens {needed} mm, und für jede übliche Schraube ist das Holz zu dünn"
                        ),
                    ),
                };
                match language {
                    Language::German => format!(
                        "Mit {} mm Länge reicht es nicht bis in {}: {de}",
                        mm(length),
                        names(&self.too_short, "weitere")
                    ),
                    Language::English => format!(
                        "with a length of {} mm it does not get into {}: {en}",
                        mm(length),
                        names(&self.too_short, "more")
                    ),
                }
            };
            notes.push(left_free(
                self.too_short.len(),
                &say(Language::English),
                &say(Language::German),
            ));
        }
        if !self.no_wood.is_empty() {
            notes.push(left_free(
                self.no_wood.len(),
                &format!(
                    "{} has no wood at the middle of the crossing, a cut or a notch has taken it. Set the fastener beside it, on two points",
                    names(&self.no_wood, "more")
                ),
                &format!(
                    "In der Mitte der Kreuzung hat {} kein Holz, dort ist ein Schnitt oder eine Kerbe. Das Verbindungsmittel daneben mit zwei Punkten setzen",
                    names(&self.no_wood, "weitere")
                ),
            ));
        }
        if let Some(first) = self.unfit.first() {
            let why = Message::from(first);
            notes.push(left_free(self.unfit.len(), &why.en, &why.de));
        }
        if self.fastened > 0 {
            let n = self.fastened;
            notes.push(Message::new(
                format!(
                    "{n} {} a fastener already.",
                    plural(n, "crossing has", "crossings have")
                ),
                format!(
                    "{n} {} schon ein Verbindungsmittel.",
                    plural(n, "Kreuzung hat", "Kreuzungen haben")
                ),
            ));
        }
        notes
    }
}

/// Doubts that hold for several fasteners are said once, with the worst of them.
pub(crate) fn advice(set: &[Fastened]) -> Vec<Message> {
    let measure = |kind: &IssueKind| match kind {
        IssueKind::FastenerNotFlat { needed } => *needed,
        IssueKind::FastenerSticksOut { by } => *by,
        IssueKind::FastenerTooShort { needed, .. } => *needed,
        IssueKind::ThreadTooShort { sits, needed, .. } => needed - sits,
        _ => 0.0,
    };
    let mut worst: Vec<(&IssueKind, usize)> = Vec::new();
    for kind in set.iter().flat_map(|one| &one.advice) {
        let same = std::mem::discriminant(kind);
        match worst
            .iter_mut()
            .find(|(known, _)| std::mem::discriminant(*known) == same)
        {
            Some((known, n)) => {
                *n += 1;
                if measure(kind) > measure(known) {
                    *known = kind;
                }
            }
            None => worst.push((kind, 1)),
        }
    }
    let say = |(kind, n): (&IssueKind, usize)| {
        let why = Message::from(kind);
        Message::new(
            format!("For {n} of them: {}", why.en),
            format!("Bei {n} davon: {}", why.de),
        )
    };
    worst.into_iter().map(say).collect()
}

impl Session {
    fn fastener_crossings(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let mut ids = need(args.elements("elements"), "elements")?.to_vec();
        ids.sort();
        ids.dedup();
        if ids.len() < 2 {
            return Err(bad(
                "elements",
                "it takes at least two timbers that cross",
                "Es braucht mindestens zwei Hölzer, die sich kreuzen",
            ));
        }
        let parts = self.new_fasteners(args)?;
        let through = match args.choice("direction") {
            Some("plumb") => Through::Plumb,
            _ => Through::Square,
        };
        self.edit(
            Message::new("Fasten crossings", "Kreuzungen verschrauben"),
            None,
            move |doc, outcome| {
                let model = doc.model_with_roles();
                let places = places(&model, &ids, through, MOST).ok_or_else(|| {
                    bad(
                        "elements",
                        format!("these cross in more than {MOST} places; choose fewer"),
                        format!("Das sind mehr als {MOST} Kreuzungen; weniger Hölzer wählen"),
                    )
                })?;
                if places.is_empty() {
                    return Err(refused(
                        "No two of these timbers lie across each other. A timber that ends at another one needs a joint instead, or a bolt on two points.",
                        "Keine zwei dieser Hölzer liegen quer übereinander. Ein Holz, das an einem anderen endet, braucht eine Verbindung oder einen Bolzen mit zwei Punkten.",
                    ));
                }
                let mut set = Vec::new();
                let mut left_out = LeftOut::default();
                for result in fasten(&model, &places, &parts) {
                    match result {
                        Ok(one) => set.push(one),
                        Err(Unfastened::Fastened) => left_out.fastened += 1,
                        Err(Unfastened::NoSpace { timber, is_head }) => {
                            let [head, nut] = &mut left_out.no_space;
                            if is_head { head } else { nut }.push(timber);
                        }
                        Err(Unfastened::TooShort {
                            timber,
                            needed,
                            holds,
                        }) => {
                            left_out.too_short.push(timber);
                            if left_out.enough.is_none_or(|(most, _)| needed > most) {
                                left_out.enough = Some((needed, holds));
                            }
                        }
                        Err(Unfastened::NoWood(timber)) => left_out.no_wood.push(timber),
                        Err(Unfastened::Other(ModelError::Unfit(kind))) => {
                            left_out.unfit.push(kind);
                        }
                        Err(Unfastened::Other(error)) => return Err(model_error(error)),
                    }
                }
                let reasons = left_out.notes(&model, &parts);
                if set.is_empty() {
                    let list = |pick: fn(&Message) -> &String| {
                        let all: Vec<&str> = reasons.iter().map(|m| pick(m).as_str()).collect();
                        all.join(" ")
                    };
                    return Err(refused(list(|m| &m.en), list(|m| &m.de)));
                }
                let lengths: Vec<f64> = set.iter().map(|one| one.length).collect();
                outcome.notes.push(summary(&parts, &lengths));
                outcome.notes.extend(advice(&set));
                outcome.notes.extend(reasons);
                let mut joints = Vec::with_capacity(set.len());
                for one in set {
                    let params = JointParams::Fastener(Box::new(one.fastener));
                    let id = doc.model.add_joint(params).map_err(model_error)?;
                    if parts.kind == FastenerKind::Bolt {
                        doc.centred_bolts.insert(id);
                    }
                    joints.push(id.0);
                }
                outcome.value = json!({"joints": joints, "left_out": left_out.count()});
                Ok(())
            },
        )
    }
}
