//! Colours as people write them: `#a0522d`, or a usual name in German or English.

use crate::{Message, Text};

/// A colour with a name, to be offered and to be typed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NamedColour {
    pub name: Text,
    pub rgb: [u8; 3],
}

const fn named(en: &'static str, de: &'static str, rgb: [u8; 3]) -> NamedColour {
    NamedColour {
        name: Text::new(en, de),
        rgb,
    }
}

/// The colours to choose from. They can be told apart on a light and on a dark ground.
pub const COLOURS: [NamedColour; 14] = [
    named("Red", "Rot", [0xd3, 0x2f, 0x2f]),
    named("Orange", "Orange", [0xf0, 0x7d, 0x1a]),
    named("Yellow", "Gelb", [0xf2, 0xc9, 0x1e]),
    named("Light green", "Hellgrün", [0x8f, 0xc7, 0x4a]),
    named("Green", "Grün", [0x2e, 0x8b, 0x3d]),
    named("Turquoise", "Türkis", [0x1f, 0xa3, 0x9b]),
    named("Light blue", "Hellblau", [0x5b, 0xb0, 0xe8]),
    named("Blue", "Blau", [0x1f, 0x5f, 0xc4]),
    named("Violet", "Violett", [0x7b, 0x3f, 0xb0]),
    named("Pink", "Rosa", [0xe8, 0x7f, 0xae]),
    named("Brown", "Braun", [0x8a, 0x55, 0x2c]),
    named("White", "Weiß", [0xf5, 0xf5, 0xf5]),
    named("Grey", "Grau", [0x8c, 0x8c, 0x8c]),
    named("Black", "Schwarz", [0x26, 0x26, 0x26]),
];

/// Other words for some of [`COLOURS`], in the spelling of [`plain`].
const ALSO: [(&str, &str); 6] = [
    ("lila", "violet"),
    ("purple", "violet"),
    ("pink", "rosa"),
    ("gray", "grey"),
    ("hellgruen", "lightgreen"),
    ("dunkelgruen", "green"),
];

/// The words for no colour of its own.
const NONE: [&str; 4] = ["ohne", "keine", "none", "no"];

/// Small letters without umlauts, spaces and hyphens, so that `Hell-Grün` and `hellgruen` are one word.
fn plain(text: &str) -> String {
    let mut plain = String::new();
    for letter in text.chars().flat_map(char::to_lowercase) {
        match letter {
            'ä' => plain.push_str("ae"),
            'ö' => plain.push_str("oe"),
            'ü' => plain.push_str("ue"),
            'ß' => plain.push_str("ss"),
            '-' => {}
            letter if letter.is_whitespace() => {}
            letter => plain.push(letter),
        }
    }
    plain
}

/// `#rrggbb` as numbers.
pub fn from_hex(text: &str) -> Option<[u8; 3]> {
    let digits = text.trim().strip_prefix('#')?;
    if digits.len() != 6 || !digits.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    let [_, r, g, b] = u32::from_str_radix(digits, 16).ok()?.to_be_bytes();
    Some([r, g, b])
}

/// `#rrggbb`, in small letters.
pub fn to_hex([r, g, b]: [u8; 3]) -> String {
    format!("#{r:02x}{g:02x}{b:02x}")
}

/// The name of one of [`COLOURS`].
pub fn name_of(rgb: [u8; 3]) -> Option<Text> {
    let found = COLOURS.iter().find(|colour| colour.rgb == rgb);
    found.map(|colour| colour.name)
}

/// The colour that a text means, `None` for no colour: nothing, `ohne`, `none`.
pub fn read(text: &str) -> Result<Option<[u8; 3]>, Message> {
    // No name of a colour is longer, and nobody waits for a letter by letter look at a whole book.
    const LONGEST: usize = 40;
    let refused = || {
        Message::new(
            "The colour must look like #a0522d or be a usual name such as red, blue or green; `none` takes it away.",
            "Die Farbe muss wie #a0522d aussehen oder ein üblicher Name wie Rot, Blau oder Grün sein; „ohne“ nimmt sie weg.",
        )
    };
    if text.len() > LONGEST {
        return Err(refused());
    }
    let word = plain(text);
    if word.is_empty() || NONE.contains(&word.as_str()) {
        return Ok(None);
    }
    if let Some(rgb) = from_hex(text) {
        return Ok(Some(rgb));
    }
    let find = |word: &str| {
        let is = |name: &str| plain(name) == word;
        let found = COLOURS.iter().find(|c| is(c.name.en) || is(c.name.de));
        found.map(|colour| colour.rgb)
    };
    let other = ALSO.iter().find(|(also, _)| *also == word);
    find(&word)
        .or_else(|| find(other?.1))
        .map(Some)
        .ok_or_else(refused)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `#a0522d` is 160, 82, 45. Umlauts, spaces, hyphens and capitals do not matter; `lila` is the
    /// everyday word for violet.
    #[test]
    fn a_colour_is_read_as_people_write_it() {
        let red = COLOURS[0].rgb;
        for (text, colour) in [
            ("#a0522d", Some([160, 82, 45])),
            (" #A0522D ", Some([160, 82, 45])),
            ("rot", Some(red)),
            ("Red", Some(red)),
            ("hell-grün", Some([0x8f, 0xc7, 0x4a])),
            ("GRUEN", Some([0x2e, 0x8b, 0x3d])),
            ("lila", Some([0x7b, 0x3f, 0xb0])),
            ("weiss", Some([0xf5, 0xf5, 0xf5])),
            ("ohne", None),
            ("", None),
        ] {
            assert_eq!(read(text), Ok(colour), "{text}");
        }
        for text in [
            "#a0522",
            "#a0522g",
            "#+a0522",
            "Fichte",
            "#äöü",
            &"r".repeat(90),
        ] {
            assert!(read(text).is_err(), "{text}");
        }
    }
}
