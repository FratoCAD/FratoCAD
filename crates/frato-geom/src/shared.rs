use std::collections::hash_map::DefaultHasher;
use std::fmt;
use std::hash::Hasher;
use std::ops::Deref;
use std::sync::Arc;

use serde::{Deserialize, Deserializer, Serialize, Serializer, de};

use crate::brep::Content;
use crate::{Aabb, Brep, Result};

/// A boundary that passed [`Brep::check`] and does not change any more. Everything with this shape
/// shares it, and telling two of them apart costs nothing.
#[derive(Clone)]
pub struct SharedBrep(Arc<Sealed>);

struct Sealed {
    brep: Brep,
    closed: bool,
    bounds: Option<Aabb>,
    /// Made from everything in `brep`, so two with the same one are the same.
    digest: u128,
}

impl SharedBrep {
    pub fn new(brep: Brep) -> Result<Self> {
        brep.check()?;
        Ok(Self::seal(brep))
    }

    fn seal(brep: Brep) -> Self {
        let content = Content::of(&brep);
        let half = |start: u8| {
            let mut hasher = DefaultHasher::new();
            hasher.write_u8(start);
            for link in &content.links {
                hasher.write_u64(*link);
            }
            for number in &content.numbers {
                // Zero is the same with either sign.
                hasher.write_u64((number + 0.0).to_bits());
            }
            u128::from(hasher.finish())
        };
        Self(Arc::new(Sealed {
            closed: brep.is_closed(),
            bounds: brep.bounds(),
            digest: (half(0) << 64) | half(1),
            brep,
        }))
    }

    /// As [`Brep::is_closed`], found once.
    pub fn is_closed(&self) -> bool {
        self.0.closed
    }

    /// As [`Brep::bounds`], found once.
    pub fn bounds(&self) -> Option<Aabb> {
        self.0.bounds
    }

    /// A number that only equal boundaries share. It can change from one version of the program to
    /// the next, so it has no place in a file.
    pub fn digest(&self) -> u128 {
        self.0.digest
    }
}

impl Default for SharedBrep {
    /// A boundary with nothing in it.
    fn default() -> Self {
        Self::seal(Brep::default())
    }
}

impl Deref for SharedBrep {
    type Target = Brep;

    fn deref(&self) -> &Brep {
        &self.0.brep
    }
}

impl PartialEq for SharedBrep {
    fn eq(&self, other: &Self) -> bool {
        self.0.digest == other.0.digest
    }
}

/// Only the digest: the session tells parts apart by this text, and writing all faces each time
/// would take longer than moving the part.
impl fmt::Debug for SharedBrep {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "SharedBrep({:032x})", self.0.digest)
    }
}

impl Serialize for SharedBrep {
    fn serialize<S: Serializer>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error> {
        self.0.brep.serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for SharedBrep {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        Self::new(Brep::deserialize(deserializer)?).map_err(de::Error::custom)
    }
}
