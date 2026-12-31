//! The values of the timber beside the bottom plate, for `detail.rule`, and whether a drawing has any. Specification:
//! `docs/specs/element-screws.md`, section 11.1.

use frato_command::{Choice, CommandError, Fallback, Language, ParamKind, ParamSpec};
use frato_wall::{Details, FootBatten, ScrewHead, ScrewRule, Situation, Wall};
use serde_json::{Map, Value, json};

use crate::boards::short;
use crate::detail_groups::Group;
use crate::doc::Doc;
use crate::fasteners::SCREW_HEADS;
use crate::params::{Args, bad};
use crate::recipe::Recipe;
use crate::screw_rules::{Screw, screw_of, within};
use crate::specs::{choice, p};
use crate::walls::{length, one_of};

static ON: [Choice; 2] = [
    choice("any", "On whatever it stands", "Auf jedem Untergrund"),
    choice("floor", "Only on a floor", "Nur auf einer Decke"),
];

pub(crate) const BATTEN: ParamSpec = p(
    "foot_batten",
    "Fixing batten beside the bottom plate, width x height such as 60x60 (“none” for none)",
    "Anschlagholz neben der Schwelle, Breite x Höhe wie 60x60 („ohne“ für keines)",
    ParamKind::Text,
    Fallback::Optional,
);
pub(crate) const LONGEST: ParamSpec = length(
    "foot_batten_longest",
    "Longest piece of the fixing batten",
    "Längstes Stück des Anschlagholzes",
);
pub(crate) const WHERE: ParamSpec = one_of("foot_batten_on", "Fixing batten", "Anschlagholz", &ON);
pub(crate) const SCREW: ParamSpec = p(
    "foot_batten_screw",
    "Screw of the fixing batten, such as 8x120",
    "Schraube des Anschlagholzes, etwa 8x120",
    ParamKind::Text,
    Fallback::Optional,
);
pub(crate) const HEAD: ParamSpec = one_of(
    "foot_batten_head",
    "Head of these screws",
    "Schraubenkopf am Anschlagholz",
    &SCREW_HEADS,
);
pub(crate) const SPACING: ParamSpec = length(
    "foot_batten_spacing",
    "Largest spacing of these screws",
    "Größter Schraubenabstand am Anschlagholz",
);
pub(crate) const ENDS: ParamSpec = length(
    "foot_batten_ends",
    "First of these screws from the end",
    "Erste Schraube vom Ende des Anschlagholzes",
);

/// The names of the values above.
pub(crate) const VALUES: [&str; 7] = [
    BATTEN.name,
    LONGEST.name,
    WHERE.name,
    SCREW.name,
    HEAD.name,
    SPACING.name,
    ENDS.name,
];

/// The section as it is typed; none for no timber.
fn section_of(text: &str) -> Option<Option<(f64, f64)>> {
    let text = text.trim().to_lowercase().replace(',', ".");
    if ["none", "no", "ohne", "kein", "keines", "nein", "0"].contains(&text.as_str()) {
        return Some(None);
    }
    let (width, height) = text.split_once(['x', '×'])?;
    let size = |text: &str| text.trim().parse::<f64>().ok();
    Some(Some((size(width)?, size(height)?)))
}

/// Changes the timber of a detail for the foot as far as values are given. What is not given stays, or is as the preset has
/// it. Refuses what is outside its limits.
pub(crate) fn change(
    details: &mut Details,
    situation: Situation,
    args: &Args,
) -> Result<(), CommandError> {
    if situation != Situation::Foot || !VALUES.iter().any(|name| args.given(name)) {
        return Ok(());
    }
    let mut rule = details.foot_batten.unwrap_or_default();
    if let Some(text) = args.text(BATTEN.name) {
        let section = section_of(text).ok_or_else(|| {
            bad(
                BATTEN.name,
                "write it like 60x60, or “none” for no timber",
                "So schreiben wie 60x60, oder „ohne“ für kein Holz",
            )
        })?;
        let Some((width, height)) = section else {
            details.foot_batten = None;
            return Ok(());
        };
        within(BATTEN.name, width, FootBatten::SECTIONS)?;
        within(BATTEN.name, height, FootBatten::SECTIONS)?;
        (rule.width, rule.height) = (width, height);
    }
    for (name, limits, slot) in [
        (LONGEST.name, FootBatten::LONGEST, &mut rule.longest),
        (SPACING.name, ScrewRule::SPACINGS, &mut rule.screw.spacing),
        (ENDS.name, ScrewRule::ENDS, &mut rule.screw.ends),
    ] {
        if let Some(value) = args.number(name) {
            within(name, value, limits)?;
            *slot = value;
        }
    }
    if let Some(on) = args.choice(WHERE.name) {
        rule.only_on_floor = on == "floor";
    }
    if let Some(text) = args.text(SCREW.name) {
        let usual = FootBatten::default().screw;
        (rule.screw.diameter, rule.screw.length) = match screw_of(text) {
            Some(Screw::Size(diameter, length)) => (diameter, length),
            Some(Screw::Usual) => (usual.diameter, usual.length),
            // Without screws it holds nothing.
            Some(Screw::None) | None => {
                return Err(bad(
                    SCREW.name,
                    "write it like 8 or 8x120, or “usual” for the preset",
                    "So schreiben wie 8 oder 8x120, oder „üblich“ für die Vorgabe",
                ));
            }
        };
        within(SCREW.name, rule.screw.diameter, ScrewRule::DIAMETERS)?;
        if let Some(length) = rule.screw.length {
            within(SCREW.name, length, ScrewRule::LENGTHS)?;
        }
    }
    if let Some(head) = args.choice(HEAD.name) {
        rule.screw.head = if head == "flange" {
            ScrewHead::Flange
        } else {
            ScrewHead::Countersunk
        };
    }
    details.foot_batten = Some(rule);
    Ok(())
}

/// The values as the command takes them.
pub(crate) fn written(rule: &FootBatten) -> Map<String, Value> {
    let size = |value: f64| short(value, Language::English);
    let screw = &rule.screw;
    let length = screw.length.map(|length| format!("x{}", size(length)));
    let values = [
        (
            BATTEN,
            json!(format!("{}x{}", size(rule.width), size(rule.height))),
        ),
        (LONGEST, json!(rule.longest)),
        (
            WHERE,
            json!(if rule.only_on_floor { "floor" } else { "any" }),
        ),
        (
            SCREW,
            json!(size(screw.diameter) + &length.unwrap_or_default()),
        ),
        (
            HEAD,
            json!(match screw.head {
                ScrewHead::Countersunk => "countersunk",
                ScrewHead::Flange => "flange",
            }),
        ),
        (SPACING, json!(screw.spacing)),
        (ENDS, json!(screw.ends)),
    ];
    let values = values.into_iter();
    values
        .map(|(spec, value)| (spec.name.to_owned(), value))
        .collect()
}

/// Whether a detail of the group has such a timber.
pub(crate) fn has_batten(group: &Group) -> bool {
    let mut details = group.details.iter();
    details.any(|own| own.details.foot_batten.is_some())
}

impl Doc {
    /// Whether a wall or a group has one, which an older program would lose.
    pub fn has_foot_battens(&self) -> bool {
        let is_there = |wall: &Wall| wall.details.foot_batten.is_some() || wall.stand.is_some();
        self.details.groups.iter().any(has_batten)
            || self.constructions.iter().any(|own| match &own.recipe {
                Recipe::Walls(plan) => plan.set.walls.iter().any(is_there),
                _ => false,
            })
    }
}
