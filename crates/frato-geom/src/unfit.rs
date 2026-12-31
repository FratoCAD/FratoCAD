//! Single values of a file that must not cost the whole part when they are of no use.

use serde::de::{Deserialize, Deserializer, IgnoredAny};

/// A value that stands for one that could not be read, until somebody looks for it and takes it away.
pub trait Unfit {
    const UNFIT: Self;
}

impl Unfit for f64 {
    const UNFIT: Self = Self::NAN;
}

#[derive(serde::Deserialize)]
#[serde(untagged)]
enum Read<T> {
    Fit(T),
    Unfit(IgnoredAny),
}

/// For `deserialize_with`: what is of another kind, or a word that nobody knows, becomes [`Unfit::UNFIT`].
pub fn or_unfit<'de, D, T>(source: D) -> std::result::Result<Option<T>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de> + Unfit,
{
    let read = Option::<Read<T>>::deserialize(source)?;
    Ok(read.map(|read| match read {
        Read::Fit(value) => value,
        Read::Unfit(_) => T::UNFIT,
    }))
}
