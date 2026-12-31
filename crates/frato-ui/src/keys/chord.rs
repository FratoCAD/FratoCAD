//! One key press, as it is written in the settings and as it is printed on the keyboard.

use std::fmt;

use egui::{Event, Key, Modifiers};
use frato_command::Language;

use super::KeyPlace;

/// Most key presses one after the other that make one entry.
const LONGEST: usize = 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Name {
    /// What the key writes, letters in upper case. The character counts and not the place on the
    /// keyboard: `/` is Shift+7 on a German one.
    Char(char),
    /// A key that writes nothing, and the space bar.
    Key(Key),
}

/// A key with what is held down beside it. Ctrl and Alt together are AltGr and never one of these.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct Chord {
    ctrl: bool,
    shift: bool,
    alt: bool,
    name: Name,
}

/// The signs that egui knows a key for.
const SIGNS: &str = ",.-+/?:;=!'`\\|[]{}";

/// What a German keyboard writes with AltGr. The system hides that AltGr was held, so these never get a job.
const WITH_ALTGR: &str = "@€[]{}\\|~²³µ\u{39c}";

fn char_of(key: Key) -> Option<char> {
    let mut chars = key.name().chars();
    match (chars.next(), chars.next()) {
        (Some(only), None) => Some(only),
        _ => SIGNS
            .chars()
            .find(|sign| Key::from_name(sign.encode_utf8(&mut [0; 4])) == Some(key)),
    }
}

impl Chord {
    const fn plain(name: Name) -> Self {
        Self {
            ctrl: false,
            shift: false,
            alt: false,
            name,
        }
    }

    pub const ESCAPE: Self = Self::plain(Name::Key(Key::Escape));
    pub const ENTER: Self = Self::plain(Name::Key(Key::Enter));
    pub const BACKSPACE: Self = Self::plain(Name::Key(Key::Backspace));
    pub const SPACE: Self = Self::plain(Name::Key(Key::Space));
    pub const UP: Self = Self::plain(Name::Key(Key::ArrowUp));
    pub const DOWN: Self = Self::plain(Name::Key(Key::ArrowDown));

    /// Reads `Ctrl+Shift+S`, `F5` or `+`.
    pub fn read(text: &str) -> Option<Self> {
        let mut chord = Self::plain(Name::Key(Key::Space));
        let mut rest = text;
        loop {
            let (held, after) = match rest.split_once('+') {
                Some(("Ctrl", after)) => (&mut chord.ctrl, after),
                Some(("Shift", after)) => (&mut chord.shift, after),
                Some(("Alt", after)) => (&mut chord.alt, after),
                _ => break,
            };
            if std::mem::replace(held, true) {
                return None;
            }
            rest = after;
        }
        let mut chars = rest.chars();
        chord.name = match (chars.next(), chars.next()) {
            (Some(only), None) if !only.is_whitespace() && !only.is_control() => {
                Name::Char(upper(only))
            }
            _ => {
                let key = Key::from_name(rest)?;
                char_of(key).map_or(Name::Key(key), Name::Char)
            }
        };
        // Shift makes another sign of a sign, so it says nothing beside it.
        let is_silent = chord.shift && chord.written().is_some_and(|sign| !sign.is_alphabetic());
        (!is_silent && !(chord.ctrl && chord.alt)).then_some(chord)
    }

    /// The letter, digit or sign that is written by this alone.
    pub fn written(self) -> Option<char> {
        match self.name {
            Name::Char(sign) if !self.ctrl && !self.alt => Some(sign),
            _ => None,
        }
    }

    fn is_function_key(self) -> bool {
        let Name::Key(key) = self.name else {
            return false;
        };
        let number = key.name().strip_prefix('F');
        number.is_some_and(|number| number.parse::<u8>().is_ok())
    }

    pub fn place(self) -> KeyPlace {
        match self.name {
            Name::Char(sign) if self.written().is_some() && !self.shift => {
                if sign.is_alphanumeric() {
                    KeyPlace::Plain
                } else {
                    KeyPlace::Sign
                }
            }
            _ if self.is_function_key() => KeyPlace::Function,
            _ if self.ctrl => KeyPlace::Ctrl,
            _ if self.alt => KeyPlace::Alt,
            Name::Char(_) => KeyPlace::Plain,
            Name::Key(_) => KeyPlace::Sign,
        }
    }

    /// Whether somebody may give this key a job. Enter, Tab and the like belong to the line and to
    /// lists, the clipboard to texts, and some are taken by Windows.
    pub fn can_be_given(self) -> bool {
        let is_held = self.ctrl || self.alt;
        match self.name {
            Name::Char(sign) if WITH_ALTGR.contains(sign) => false,
            Name::Char(key) => !(self.ctrl && !self.shift && matches!(key, 'C' | 'X' | 'V')),
            Name::Key(Key::Escape | Key::Tab | Key::Backspace) => false,
            Name::Key(Key::F4 | Key::Space) if self.alt => false,
            Name::Key(Key::Enter | Key::ArrowDown) if self.ctrl => false,
            Name::Key(
                Key::Enter
                | Key::Space
                | Key::ArrowDown
                | Key::ArrowUp
                | Key::ArrowLeft
                | Key::ArrowRight
                | Key::Home
                | Key::End
                | Key::PageUp
                | Key::PageDown,
            ) => is_held,
            Name::Key(Key::Delete | Key::Insert) => true,
            Name::Key(_) => self.is_function_key(),
        }
    }

    /// While somebody writes, these keys change the text and not the model.
    pub fn belongs_to_text(self) -> bool {
        let is_held = self.ctrl || self.alt;
        match self.name {
            // Alt+Z is no undo.
            Name::Char(key) => {
                !is_held || !self.alt && matches!(key, 'Z' | 'Y' | 'A' | 'C' | 'X' | 'V')
            }
            Name::Key(Key::Delete | Key::Backspace | Key::Home | Key::End) => true,
            Name::Key(_) => !is_held && !self.is_function_key(),
        }
    }

    /// The key that marks a whole text. In an empty field there is nothing to mark, and it stays there all the same.
    pub fn marks_text(self) -> bool {
        self.ctrl && !self.shift && !self.alt && self.name == Name::Char('A')
    }

    /// While a list has the keyboard, these choose its rows.
    pub fn belongs_to_rows(self) -> bool {
        let is_row_key = matches!(self.name, Name::Char('A') | Name::Key(Key::Space));
        self.ctrl && !self.shift && is_row_key
    }

    /// As printed on the keyboard of the language.
    fn shown(self, language: Language) -> String {
        let is_german = language == Language::German;
        let name = match self.name {
            Name::Char(sign) => sign.to_string(),
            Name::Key(key) => match key {
                Key::ArrowDown => "↓",
                Key::ArrowUp => "↑",
                Key::ArrowLeft => "←",
                Key::ArrowRight => "→",
                Key::Escape => "Esc",
                Key::Delete if is_german => "Entf",
                Key::Delete => "Del",
                Key::Insert if is_german => "Einfg",
                Key::Space if is_german => "Leertaste",
                Key::PageUp if is_german => "Bild auf",
                Key::PageUp => "Page up",
                Key::PageDown if is_german => "Bild ab",
                Key::PageDown => "Page down",
                Key::Home if is_german => "Pos1",
                Key::End if is_german => "Ende",
                other => other.name(),
            }
            .to_owned(),
        };
        let [ctrl, shift] = if is_german {
            ["Strg+", "Umschalt+"]
        } else {
            ["Ctrl+", "Shift+"]
        };
        let mut shown = self.held([ctrl, "Alt+", shift]);
        shown.push_str(&name);
        shown
    }

    fn held(self, [ctrl, alt, shift]: [&str; 3]) -> String {
        let held = [(self.ctrl, ctrl), (self.alt, alt), (self.shift, shift)];
        let held = held.into_iter().filter(|(on, _)| *on);
        held.map(|(_, name)| name).collect()
    }
}

fn upper(sign: char) -> char {
    let mut upper = sign.to_uppercase();
    match (upper.next(), upper.next()) {
        (Some(only), None) => only,
        _ => sign,
    }
}

impl fmt::Display for Chord {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.held(["Ctrl+", "Alt+", "Shift+"]))?;
        match self.name {
            Name::Char(sign) => write!(formatter, "{sign}"),
            Name::Key(key) => formatter.write_str(key.name()),
        }
    }
}

/// One key after the other: `V S`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub(crate) struct Keys(pub Vec<Chord>);

impl Keys {
    pub fn read(text: &str) -> Option<Self> {
        let chords: Option<Vec<Chord>> = text.split(' ').map(Chord::read).collect();
        let chords = chords?;
        (!chords.is_empty() && chords.len() <= LONGEST).then_some(Self(chords))
    }

    /// Whether no other key can follow.
    pub fn is_full(&self) -> bool {
        self.0.len() >= LONGEST
    }

    pub fn can_be_given(&self) -> bool {
        !self.0.is_empty() && self.0.iter().all(|chord| chord.can_be_given())
    }

    /// The keys behind these, if it begins with them.
    pub fn after(&self, begun: &[Chord]) -> Option<&[Chord]> {
        self.0.strip_prefix(begun).filter(|rest| !rest.is_empty())
    }

    /// What these keys would have written into the line, if every one of them writes something.
    pub fn written(&self) -> Option<String> {
        let signs = self.0.iter().map(|chord| chord.written());
        let written: Option<String> = signs.collect();
        written.map(|written| written.to_lowercase())
    }

    pub fn shown(&self, language: Language) -> String {
        shown(&self.0, language)
    }
}

pub(crate) fn shown(chords: &[Chord], language: Language) -> String {
    let chords = chords.iter().map(|chord| chord.shown(language));
    chords.collect::<Vec<_>>().join(" ")
}

impl fmt::Display for Keys {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (index, chord) in self.0.iter().enumerate() {
            if index > 0 {
                formatter.write_str(" ")?;
            }
            write!(formatter, "{chord}")?;
        }
        Ok(())
    }
}

/// A key that went down, read from the events of a frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Stroke {
    pub chord: Chord,
    /// How many events it is made of: the key, and behind it what it writes.
    pub events: usize,
    /// It is held down and comes again and again.
    pub repeats: bool,
}

/// Reads the key press that these events begin with. Text without a key before it was not typed on a
/// keyboard but sent by a script or put together from several keys, and goes where the text cursor is;
/// only a sign alone is taken, because some keys of the number pad come without their key.
pub(crate) fn stroke(events: &[Event]) -> Option<Stroke> {
    let written = |event: Option<&Event>| match event {
        Some(Event::Text(text)) => {
            let mut chars = text.chars();
            chars.next().filter(|_| chars.next().is_none())
        }
        _ => None,
    };
    let Some(Event::Key {
        key,
        physical_key,
        pressed: true,
        repeat,
        modifiers,
    }) = events.first()
    else {
        let sign = written(events.first())?;
        let is_sign = !sign.is_alphanumeric() && !sign.is_whitespace() && !sign.is_control();
        return is_sign.then_some(Stroke {
            chord: Chord::plain(Name::Char(sign)),
            events: 1,
            repeats: false,
        });
    };
    let Modifiers { alt, shift, .. } = *modifiers;
    let ctrl = modifiers.ctrl || modifiers.command;
    if ctrl && alt {
        return None;
    }
    let text = written(events.get(1));
    let (name, shift) = match text {
        Some(sign) if !ctrl && !alt && sign != ' ' => {
            let sign = upper(sign);
            (Name::Char(sign), shift && sign.is_alphabetic())
        }
        _ => {
            // Shift and a digit write another sign on every keyboard, but the digit is what is printed.
            let digit = physical_key.and_then(char_of).filter(char::is_ascii_digit);
            match (char_of(*key), digit) {
                (Some(sign), Some(digit)) if shift && !sign.is_alphanumeric() => {
                    (Name::Char(digit), shift)
                }
                // Something else has taken the text of the letter.
                (Some(_), _) if !ctrl && !alt => return None,
                (Some(sign), _) => (Name::Char(sign), shift),
                (None, _) => (Name::Key(*key), shift),
            }
        }
    };
    Some(Stroke {
        chord: Chord {
            ctrl,
            shift,
            alt,
            name,
        },
        events: 1 + usize::from(text.is_some()),
        repeats: *repeat,
    })
}
