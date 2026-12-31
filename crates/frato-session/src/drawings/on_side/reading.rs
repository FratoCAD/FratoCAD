//! How a [`OnSide`](super::OnSide) comes out of a file. What a newer version may have written is told from what is
//! damaged, because only the first is kept.

use serde_json::Value;

use super::super::kept::unknown;
use super::{MOST_LAYERS, OnSide};
use crate::tied::is_near;

/// What this version has in a place.
enum Form {
    /// The number of a wall and the like.
    Id,
    /// The place of a layer, from 1 on.
    Place,
    Length,
    /// Two lengths.
    Pair,
    Flag,
    Text,
    /// A word out of a list, or an object with such words as keys. Which ones there are does not matter here: a word
    /// that is not known is a newer one.
    Word(&'static [(&'static str, Form)]),
}

use Form::{Flag, Id, Length, Pair, Place, Text, Word};

const LAYER: Form = Word(&[("place", Place), ("role", Word(&[])), ("material", Text)]);
const SLOPE: Form = Word(&[("roof", Id), ("side", Id), ("part", Id), ("end", Word(&[]))]);
const UP: Form = Word(&[
    ("at", Word(&[])),
    ("wall", Id),
    ("opening", Id),
    ("floor", Id),
    ("roof", Id),
    ("side", Id),
    ("part", Id),
    ("layer", LAYER),
    ("by", Length),
    ("is_upper", Flag),
    ("edge", Word(&[])),
]);
const ON_WALL: Form = Word(&[
    ("id", Id),
    (
        "along",
        Word(&[("at", Word(&[])), ("by", Length), ("opening", Id)]),
    ),
    (
        "across",
        Word(&[
            ("at", Word(&[])),
            ("by", Length),
            ("place", Place),
            ("role", Word(&[])),
            ("material", Text),
            ("is_outer", Flag),
        ]),
    ),
]);
const NEAR: Form = Word(&[
    ("wall", Id),
    ("from", Word(&[("opening", Id)])),
    ("is_outer", Flag),
    ("by", Pair),
]);
const SIDE: Form = Word(&[
    ("up", UP),
    (
        "along",
        Word(&[
            ("wall", ON_WALL),
            ("edge", SLOPE),
            ("near", NEAR),
            ("free", Pair),
        ]),
    ),
    ("at_cut", Flag),
]);

impl Form {
    fn is_damaged(&self, value: &Value) -> bool {
        let is_length = |value: &Value| value.as_f64().is_some_and(|at| is_near(&[at, 0.0, 0.0]));
        let is_good = match self {
            Self::Id => value.as_u64().is_some_and(|id| u32::try_from(id).is_ok()),
            Self::Place => {
                let place = value.as_u64().and_then(|at| usize::try_from(at).ok());
                place.is_some_and(|at| (1..=MOST_LAYERS).contains(&at))
            }
            Self::Length => is_length(value),
            Self::Pair => {
                let pair = value.as_array();
                pair.is_some_and(|pair| pair.len() == 2 && pair.iter().all(is_length))
            }
            Self::Flag => value.is_boolean(),
            Self::Text => value.is_string(),
            Self::Word(known) => match value {
                Value::String(_) => true,
                Value::Object(own) => !known.iter().any(|(key, form)| {
                    let own = own.get(*key);
                    own.is_some_and(|own| form.is_damaged(own))
                }),
                _ => false,
            },
        };
        !is_good
    }
}

/// Whether no version writes this: a number out of range, or something else than what belongs there.
pub(in super::super) fn is_damaged(value: &Value) -> bool {
    !value.is_object() || SIDE.is_damaged(value)
}

/// None if something in it is not known here, however deep, because it could change what the rest means.
pub(in super::super) fn read(value: &Value) -> Option<OnSide> {
    let own: OnSide = serde_json::from_value(value.clone()).ok()?;
    let mut known = serde_json::to_value(&own).ok()?;
    // Serde checked the values, but leaves out some keys when writing their defaults.
    // Count those keys only on the exact form that reads them (e.g. by on a foot, never on a sill).
    let mut allow = |path: &str, keys: &[&str]| {
        if let Some(fields) = known.pointer_mut(path).and_then(Value::as_object_mut) {
            for key in keys {
                fields.entry(*key).or_insert(Value::Null);
            }
        }
    };
    allow("", &["at_cut"]);
    match own.up {
        super::Up::Foot { .. } => allow("/up", &["layer", "by"]),
        super::Up::Top { .. } | super::Up::Floor { .. } => allow("/up", &["layer"]),
        super::Up::Roof { .. } => allow("/up", &["layer", "part", "edge"]),
        super::Up::Sill { .. } | super::Up::Head { .. } => {}
    }
    allow("/up/layer", &["material"]);
    allow("/along/edge", &["part"]);
    match value
        .pointer("/along/wall/across/at")
        .and_then(Value::as_str)
    {
        Some("inner" | "outer") => allow("/along/wall/across", &["by"]),
        Some("layer") => allow("/along/wall/across", &["material"]),
        _ => {}
    }
    unknown(value, &known).is_none().then_some(own)
}
