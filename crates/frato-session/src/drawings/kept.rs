//! Values of a file with what only a newer version knows of them: an older one gives all of it back
//! as it was.

use std::ops::{Deref, DerefMut};

use serde::de::{DeserializeOwned, Error};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::Value;

/// A value and the fields that this version does not know, also those inside of it.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Kept<T> {
    own: T,
    rest: Option<Value>,
}

impl<T> From<T> for Kept<T> {
    fn from(own: T) -> Self {
        Self { own, rest: None }
    }
}

impl<T> Deref for Kept<T> {
    type Target = T;

    fn deref(&self) -> &T {
        &self.own
    }
}

impl<T> DerefMut for Kept<T> {
    fn deref_mut(&mut self) -> &mut T {
        &mut self.own
    }
}

impl<'de, T: DeserializeOwned + Serialize> Deserialize<'de> for Kept<T> {
    fn deserialize<D: Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
        let value = Value::deserialize(from)?;
        let own = T::deserialize(&value).map_err(D::Error::custom)?;
        let known = serde_json::to_value(&own).map_err(D::Error::custom)?;
        let rest = unknown(&value, &known);
        Ok(Self { own, rest })
    }
}

impl<T: Serialize> Serialize for Kept<T> {
    fn serialize<S: Serializer>(&self, to: S) -> Result<S::Ok, S::Error> {
        let Some(rest) = &self.rest else {
            return self.own.serialize(to);
        };
        let mut value = serde_json::to_value(&self.own).map_err(serde::ser::Error::custom)?;
        give_back(&mut value, rest);
        value.serialize(to)
    }
}

/// What of an object is not in the known one. The items of a list look after themselves.
pub(super) fn unknown(value: &Value, known: &Value) -> Option<Value> {
    let (value, known) = (value.as_object()?, known.as_object()?);
    let rest = value.iter().filter_map(|(key, own)| {
        let rest = match known.get(key) {
            None => own.clone(),
            Some(known) => unknown(own, known)?,
        };
        Some((key.clone(), rest))
    });
    let rest: serde_json::Map<String, Value> = rest.collect();
    (!rest.is_empty()).then_some(Value::Object(rest))
}

/// Puts back what was not known. What is known counts.
pub(super) fn give_back(value: &mut Value, rest: &Value) {
    let (Some(value), Some(rest)) = (value.as_object_mut(), rest.as_object()) else {
        return;
    };
    for (key, rest) in rest {
        match value.get_mut(key) {
            Some(own) => give_back(own, rest),
            None => {
                value.insert(key.clone(), rest.clone());
            }
        }
    }
}
