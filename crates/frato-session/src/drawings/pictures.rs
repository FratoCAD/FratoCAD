//! The pictures that lie on plans, as they came from their files. The file of the drawing has each of them once, however
//! often it is used.

use std::collections::BTreeMap;
use std::sync::Arc;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use frato_drawing::{Logo, LogoError};
use serde_json::Value;

/// Most bytes of one picture, and of all in one drawing.
pub(super) const MOST_BYTES: usize = 5 * 1024 * 1024;
const MOST_IN_ALL: usize = 50 * 1024 * 1024;
/// So many different ones, with so many pixels that are kept, have room in the memory.
const MOST: usize = 200;
const MOST_PIXELS: u64 = 150_000_000;

/// Pictures by the names under which things on plans know them.
pub(super) type Kept = BTreeMap<String, Arc<Picture>>;

#[derive(Debug)]
pub(crate) struct Picture {
    /// It is found by it in the file.
    pub name: String,
    /// The file as it was read.
    bytes: Vec<u8>,
    pub logo: Arc<Logo>,
}

impl PartialEq for Picture {
    /// No two in a drawing have the same name.
    fn eq(&self, other: &Self) -> bool {
        self.name == other.name
    }
}

/// Why a picture is not taken.
pub(super) enum Refused {
    /// It is none, or too large for one.
    Bad(LogoError),
    /// There are too many already.
    Full,
}

/// What of the room for pictures is used.
#[derive(Default)]
struct Used {
    count: usize,
    bytes: usize,
    pixels: u64,
}

impl Used {
    /// Whether a file can be one more. That is asked before it is unpacked.
    fn have_room(&self, bytes: &[u8]) -> bool {
        self.count < MOST && self.bytes.saturating_add(bytes.len()) <= MOST_IN_ALL
    }

    /// Counts a picture, unless it is one too many. Putting one and opening a drawing go by this same sum, so what was
    /// taken is there after opening.
    fn take(&mut self, own: &Picture) -> bool {
        let [width, height] = own.logo.size();
        let pixels = self.pixels + u64::from(width) * u64::from(height);
        if !self.have_room(&own.bytes) || pixels > MOST_PIXELS {
            return false;
        }
        self.count += 1;
        self.bytes += own.bytes.len();
        self.pixels = pixels;
        true
    }
}

/// A name that tells what a file is made of (FNV-1a).
fn name_of(bytes: &[u8]) -> String {
    let mix = |hash: u64, byte: &u8| (hash ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3);
    let hash = bytes.iter().fold(0xcbf2_9ce4_8422_2325, mix);
    format!("{hash:016x}")
}

/// The picture of a file beside those that are there. The same file twice is one picture.
pub(super) fn take(all: &Kept, bytes: Vec<u8>) -> Result<Arc<Picture>, Refused> {
    take_beside(all, bytes, Used::default())
}

fn take_beside(all: &Kept, bytes: Vec<u8>, mut used: Used) -> Result<Arc<Picture>, Refused> {
    if let Some(own) = all.values().find(|own| own.bytes == bytes) {
        return Ok(Arc::clone(own));
    }
    if bytes.len() > MOST_BYTES {
        return Err(Refused::Bad(LogoError::TooLarge));
    }
    let is_full = !all.values().all(|own| used.take(own));
    if is_full || !used.have_room(&bytes) {
        return Err(Refused::Full);
    }
    let logo = Logo::read_picture(&bytes).map_err(Refused::Bad)?;
    let mut name = name_of(&bytes);
    while all.contains_key(&name) {
        name.push('x');
    }
    let own = Picture {
        name,
        bytes,
        logo: Arc::new(logo),
    };
    if used.take(&own) {
        Ok(Arc::new(own))
    } else {
        Err(Refused::Full)
    }
}

/// A picture from elsewhere, such as a symbol, beside those that are there. None if there is no room for it.
pub(super) fn join(all: &Kept, own: &Picture) -> Option<Arc<Picture>> {
    take(all, own.bytes.clone()).ok()
}

/// The pictures for a file.
pub(super) fn to_file(all: &Kept) -> Option<Value> {
    let own = all.iter();
    let own = own.map(|(name, own)| (name.clone(), Value::from(STANDARD.encode(&own.bytes))));
    (!all.is_empty()).then(|| Value::Object(own.collect()))
}

/// Whether a file has the bytes of such a picture. What they show is only looked at when it is put on a plan.
pub(super) fn has(value: Option<&Value>, name: &str) -> bool {
    let text = value.and_then(|all| all.get(name)?.as_str());
    let bytes = text.and_then(|text| STANDARD.decode(text).ok());
    bytes.is_some_and(|bytes| !bytes.is_empty() && bytes.len() <= MOST_BYTES)
}

/// The pictures of a file without those that are none.
pub(super) fn from_file(value: Option<&Value>) -> Kept {
    read_beside(value, Used::default())
}

fn read_beside(value: Option<&Value>, mut used: Used) -> Kept {
    let mut all = Kept::new();
    for (name, item) in value.and_then(Value::as_object).into_iter().flatten() {
        let text = item.as_str();
        let text = text.filter(|text| text.len() <= MOST_BYTES * 4 / 3 + 4 && name.len() <= 100);
        let bytes = text.and_then(|text| STANDARD.decode(text).ok());
        let read = bytes.filter(|bytes| used.have_room(bytes));
        let read = read.and_then(|bytes| Some((Logo::read_picture(&bytes).ok()?, bytes)));
        if let Some((logo, bytes)) = read {
            let own = Picture {
                name: name.clone(),
                bytes,
                logo: Arc::new(logo),
            };
            if used.take(&own) {
                all.insert(name.clone(), Arc::new(own));
            }
        }
    }
    all
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    /// 4 by 2 pixels.
    const RED: &str = "iVBORw0KGgoAAAANSUhEUgAAAAQAAAACCAIAAADwyuo0AAAAEElEQVR4nGP4z8AARwzIHABvqgf5gNwAKAAAAABJRU5ErkJggg==";

    #[test]
    fn a_picture_that_was_taken_at_the_limit_is_there_after_opening() {
        for (left, has_room) in [(8, true), (7, false)] {
            let used = || Used {
                pixels: MOST_PIXELS - left,
                ..Used::default()
            };
            let taken = take_beside(&Kept::new(), STANDARD.decode(RED).unwrap(), used());
            assert_eq!(taken.is_ok(), has_room, "{left}");
            let file = serde_json::json!({ "zz": RED });
            let read = read_beside(Some(&file), used());
            assert_eq!(read.contains_key("zz"), has_room, "{left}");
        }
    }
}
