//! Screws of fixing battens that a drawing holds from an earlier version of the program and that the rule does not set any
//! more: they go at the first change, and that is told. Specification: `docs/specs/element-screws.md`, section 11.4.

use std::collections::BTreeMap;

use frato_command::{Language, Message, plural};
use frato_timber::screw_rows::Air;
use frato_timber::{Fastener, JointParams, Model};
use frato_wall::Situation;

use crate::boards::short;
use crate::doc::Doc;
use crate::element_screws::{RowState, Worked, base_of, places_of, room_of};
use crate::screw_remarks::wall_name;
use crate::screw_wants::Want;

/// So many walls are named, the others are counted.
const MOST_NAMED: usize = 5;
/// Two screws no further apart than this stand at one place.
const SAME: f64 = 1.0;

/// Why a screw is not set any more.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Why {
    /// Two sheets are so many tenths of a millimetre apart.
    Gap(i64),
    Edge,
    Nothing,
    /// Somebody changed the one that stands there.
    ByHand,
}

impl Why {
    fn of(air: Air) -> Self {
        match air {
            Air::Gap(gap) => Self::Gap((gap * 10.0).round() as i64),
            Air::Edge => Self::Edge,
            Air::Nothing => Self::Nothing,
        }
    }

    fn said(self, language: Language) -> String {
        let own = match (self, language) {
            (Self::Gap(gap), _) => {
                let gap = short(gap as f64 / 10.0, language);
                return match language {
                    Language::German => format!("über einer Fuge von {gap} mm"),
                    _ => format!("over a gap of {gap} mm"),
                };
            }
            (Self::Edge, Language::German) => "neben einer einzelnen Plattenkante",
            (Self::Edge, _) => "beside a single edge of a sheet",
            (Self::Nothing, Language::German) => "ohne Holz und Platte darunter",
            (Self::Nothing, _) => "with neither timber nor sheet below",
            (Self::ByHand, Language::German) => "neben einer von Hand geänderten",
            (Self::ByHand, _) => "beside one that was changed by hand",
        };
        own.to_owned()
    }
}

/// The places of the rows down that belong to a want and that the rule set, or else that somebody changed.
fn held<'a>(doc: &'a Doc, want: &'a Want, state: RowState) -> impl Iterator<Item = &'a Fastener> {
    let rows = doc.element_screws.iter();
    let rows = rows.filter(move |(key, row)| row.state == state && base_of(key) == want.key);
    rows.filter_map(|(_, row)| match &doc.model.joint(row.joint?)?.params {
        JointParams::Fastener(row) => Some(row.as_ref()),
        _ => None,
    })
}

/// Where the rule sets them.
fn set(model: &Model, worked: &Worked<'_>, want: &Want) -> Vec<f64> {
    let along = want.along.normalize_or_zero();
    let rows = worked.rows.iter();
    let rows = rows.filter(|(key, _)| base_of(key) == want.key);
    rows.flat_map(|(_, own)| places_of(model, &own.row.fastener, along))
        .collect()
}

fn is_among(places: &[f64], at: f64) -> bool {
    places.iter().any(|own| (own - at).abs() < SAME)
}

/// The screws of a want that were there only because the drawing is older, and that go now.
fn gone(before: &Doc, was: &Worked<'_>, want: &Want, (doc, now): (&Doc, &Worked<'_>)) -> Vec<Why> {
    let along = want.along.normalize_or_zero();
    let there: Vec<f64> = held(before, want, RowState::Rule)
        .flat_map(|row| places_of(&before.model, row, along))
        .collect();
    let meant = set(&before.model, was, want);
    let left = set(&doc.model, now, want);
    let found = was.known.get(&want.key).map(|own| &own.found);
    let by_hand = |at: f64| {
        let mut rows = held(before, want, RowState::ByHand);
        rows.any(|row| {
            let room = room_of(row, want.rule.spacing);
            let places = places_of(&before.model, row, along);
            places.iter().any(|own| (own - at).abs() < room)
        })
    };
    let why = |at: f64| {
        let Some(found) = found else {
            return Some(Why::Nothing);
        };
        let mut airs = found.airs.iter();
        let air = airs.find(|(place, _)| (place.dot(along) - at).abs() < SAME);
        let air = air.map(|(_, air)| Why::of(*air));
        air.or_else(|| by_hand(at).then_some(Why::ByHand))
    };
    let lost = there
        .iter()
        .filter(|at| !is_among(&meant, **at) && !is_among(&left, **at));
    lost.filter_map(|at| why(*at))
        // The change itself can have given some of them hold at another place.
        .take(there.len().saturating_sub(left.len()))
        .collect()
}

/// Says once how many screws go and why, by walls.
pub(crate) fn say_older(
    before: &Doc,
    was: &Worked<'_>,
    doc: &Doc,
    now: &Worked<'_>,
) -> Option<Message> {
    let mut walls: BTreeMap<u32, BTreeMap<Why, usize>> = BTreeMap::new();
    let wants = was.wants.iter();
    for want in wants.filter(|own| own.situation == Situation::BattenFloor) {
        if !now.wants.iter().any(|own| own.key == want.key) {
            continue;
        }
        for why in gone(before, was, want, (doc, now)) {
            *walls.entry(want.by).or_default().entry(why).or_default() += 1;
        }
    }
    let total: usize = walls.values().flat_map(BTreeMap::values).sum();
    let listed = |language: Language| {
        let named = walls.iter().take(MOST_NAMED).map(|(wall, all)| {
            let all = all
                .iter()
                .map(|(why, count)| format!("{count} ({})", why.said(language)));
            let all = all.collect::<Vec<_>>().join(", ");
            format!("{}: {all}", wall_name(doc, *wall, language))
        });
        let mut named: Vec<String> = named.collect();
        let others = walls.values().skip(MOST_NAMED);
        let count = others.clone().count();
        if count > 0 {
            let screws: usize = others.flat_map(BTreeMap::values).sum();
            named.push(match language {
                Language::German => format!(
                    "{count} {}: {screws}",
                    plural(count, "weitere Wand", "weitere Wände")
                ),
                _ => format!(
                    "{count} {}: {screws}",
                    plural(count, "other wall", "other walls")
                ),
            });
        }
        named.join("; ")
    };
    (total > 0).then(|| {
        Message::new(
            format!(
                "{total} {} down from fixing battens, set by an earlier version of the program, {} taken away: {}.",
                plural(total, "screw", "screws"),
                plural(total, "is", "are"),
                listed(Language::English)
            ),
            format!(
                "{total} {} von Anschlaghölzern nach unten, von einer früheren Programmversion gesetzt, {} weg: {}.",
                plural(total, "Schraube", "Schrauben"),
                plural(total, "fällt", "fallen"),
                listed(Language::German)
            ),
        )
    })
}
