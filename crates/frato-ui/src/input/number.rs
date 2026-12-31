use std::{iter::Peekable, ops::Range, str::CharIndices};

use frato_command::Language;

use super::{InputError, LONGEST_INPUT};

/// What a number measures. It decides which units are allowed and what a bare number means.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Measure {
    /// Millimetres.
    Length,
    /// Degrees when typed, radians in the result.
    Angle,
    /// No unit.
    Plain,
}

/// Brackets inside brackets; more than anybody types, few enough for the stack.
const DEEPEST_NESTING: usize = 32;

/// Reads a number with optional unit, or a sum such as `2500+120` or `2*(1,2m-80)`.
pub fn number(text: &str, measure: Measure) -> Result<f64, InputError> {
    if text.len() > LONGEST_INPUT {
        return Err(InputError::new(
            0..0,
            "This input is too long",
            "Diese Eingabe ist zu lang",
        ));
    }
    let mut reader = Reader {
        text,
        chars: text.char_indices().peekable(),
        measure,
    };
    let result = reader.sum(0)?;
    reader.skip_spaces();
    if let Some((at, found)) = reader.chars.peek().copied() {
        return Err(if found == ')' {
            InputError::new(
                at..at + 1,
                "This bracket was never opened",
                "Diese Klammer wurde nicht geöffnet",
            )
        } else if found.is_ascii_digit() {
            InputError::new(
                at..text.len(),
                "Two numbers without a sign between them",
                "Zwischen den Zahlen fehlt ein Rechenzeichen",
            )
        } else {
            unexpected(at, found)
        });
    }
    let value = match measure {
        Measure::Angle => result.value.to_radians(),
        Measure::Length | Measure::Plain => result.value,
    };
    if value.is_finite() {
        // Turns -0 into 0.
        Ok(value + 0.0)
    } else {
        Err(too_large(0..text.len()))
    }
}

fn too_large(at: Range<usize>) -> InputError {
    InputError::new(at, "This number is too large", "Diese Zahl ist zu groß")
}

fn unexpected(at: usize, found: char) -> InputError {
    InputError::new(
        at..at + found.len_utf8(),
        format!("“{found}” does not belong here"),
        format!("„{found}“ gehört hier nicht hin"),
    )
}

#[derive(Clone, Copy)]
struct Term {
    value: f64,
    /// A length times a length would be an area.
    has_unit: bool,
}

struct Reader<'a> {
    text: &'a str,
    chars: Peekable<CharIndices<'a>>,
    measure: Measure,
}

impl Reader<'_> {
    fn position(&mut self) -> usize {
        self.chars.peek().map_or(self.text.len(), |(at, _)| *at)
    }

    fn skip_spaces(&mut self) {
        while self.chars.next_if(|(_, c)| c.is_whitespace()).is_some() {}
    }

    fn take(&mut self, wanted: &[char]) -> Option<char> {
        self.skip_spaces();
        self.chars
            .next_if(|(_, c)| wanted.contains(c))
            .map(|(_, c)| c)
    }

    fn sum(&mut self, depth: usize) -> Result<Term, InputError> {
        let mut total = self.product(depth)?;
        while let Some(sign) = self.take(&['+', '-', '−']) {
            let next = self.product(depth)?;
            total = Term {
                value: if sign == '+' {
                    total.value + next.value
                } else {
                    total.value - next.value
                },
                has_unit: total.has_unit || next.has_unit,
            };
        }
        Ok(total)
    }

    fn product(&mut self, depth: usize) -> Result<Term, InputError> {
        self.skip_spaces();
        let mut total = self.factor(depth)?;
        while let Some(sign) = self.take(&['*', '·', '/', ':']) {
            self.skip_spaces();
            let start = self.position();
            let next = self.factor(depth)?;
            let at = start..self.position();
            let divide = matches!(sign, '/' | ':');
            if next.has_unit && (total.has_unit || divide) {
                return Err(InputError::new(
                    at,
                    "Only one factor may have a unit",
                    "Nur ein Faktor darf eine Einheit haben",
                ));
            }
            if divide && next.value == 0.0 {
                return Err(InputError::new(
                    at,
                    "Division by zero",
                    "Durch null kann man nicht teilen",
                ));
            }
            total = Term {
                value: if divide {
                    total.value / next.value
                } else {
                    total.value * next.value
                },
                has_unit: total.has_unit || next.has_unit,
            };
        }
        Ok(total)
    }

    fn factor(&mut self, depth: usize) -> Result<Term, InputError> {
        let mut negative = false;
        while let Some(sign) = self.take(&['+', '-', '−']) {
            negative ^= sign != '+';
        }
        let start = self.position();
        let mut term = match self.chars.peek().copied() {
            Some((at, '(')) => {
                if depth >= DEEPEST_NESTING {
                    return Err(InputError::new(
                        at..at + 1,
                        "Too many brackets inside each other",
                        "Zu viele Klammern ineinander",
                    ));
                }
                self.chars.next();
                let inner = self.sum(depth + 1)?;
                if self.take(&[')']).is_none() {
                    let end = self.position();
                    return Err(InputError::new(
                        end..end,
                        "The closing bracket is missing",
                        "Die schließende Klammer fehlt",
                    ));
                }
                inner
            }
            Some((_, c)) if c.is_ascii_digit() || matches!(c, ',' | '.') => Term {
                value: self.literal()?,
                has_unit: false,
            },
            Some((at, found)) => return Err(unexpected(at, found)),
            None => {
                return Err(InputError::new(
                    start..start,
                    "A number is missing here",
                    "Hier fehlt eine Zahl",
                ));
            }
        };
        if let Some((factor, at)) = self.unit()? {
            if term.has_unit {
                return Err(InputError::new(
                    at,
                    "There is already a unit inside the brackets",
                    "In der Klammer steht schon eine Einheit",
                ));
            }
            term = Term {
                value: term.value * factor,
                has_unit: true,
            };
        }
        if !term.value.is_finite() {
            return Err(too_large(start..self.position()));
        }
        if negative {
            term.value = -term.value;
        }
        Ok(term)
    }

    /// Digits with one decimal comma or point. If both occur, the last one is the decimal sign and
    /// the others separate thousands: `1.234,5`.
    fn literal(&mut self) -> Result<f64, InputError> {
        let start = self.position();
        while self
            .chars
            .next_if(|(_, c)| c.is_ascii_digit() || matches!(c, ',' | '.'))
            .is_some()
        {}
        let end = self.position();
        let text = self.text.get(start..end).unwrap_or_default();

        let decimal = text.rfind([',', '.']);
        let (whole, fraction) = match decimal.and_then(|at| text.split_at_checked(at)) {
            Some((whole, rest)) => (whole, rest.get(1..).unwrap_or_default()),
            None => (text, ""),
        };
        if decimal.is_some() && fraction.is_empty() {
            return Err(InputError::new(
                end..end,
                "A digit is missing after the decimal point",
                "Nach dem Komma fehlt eine Ziffer",
            ));
        }
        let decimal_sign = decimal.and_then(|at| text.get(at..at + 1));
        let mut groups = whole.split([',', '.']);
        let first = groups.next().unwrap_or_default();
        let mut digits = String::with_capacity(text.len());
        digits.push_str(first);
        let mut grouped = false;
        for group in groups {
            grouped = true;
            digits.push_str(group);
            if group.len() != 3 {
                return Err(two_decimal_signs(start..end));
            }
        }
        let mixed = whole
            .matches([',', '.'])
            .any(|sign| Some(sign) == decimal_sign);
        let bad_first = grouped && !(1..=3).contains(&first.len());
        if mixed || bad_first {
            return Err(two_decimal_signs(start..end));
        }
        if digits.is_empty() {
            digits.push('0');
        }
        digits.push('.');
        digits.push_str(if fraction.is_empty() { "0" } else { fraction });
        digits
            .parse::<f64>()
            .ok()
            .filter(|value| value.is_finite())
            .ok_or_else(|| too_large(start..end))
    }

    /// How many base units one of the typed unit is, and where it stands.
    fn unit(&mut self) -> Result<Option<(f64, Range<usize>)>, InputError> {
        self.skip_spaces();
        let start = self.position();
        if self.chars.next_if(|(_, c)| *c == '°').is_none() {
            while self.chars.next_if(|(_, c)| c.is_alphabetic()).is_some() {}
        }
        let at = start..self.position();
        let name = self.text.get(at.clone()).unwrap_or_default().to_lowercase();
        let factor = match (self.measure, name.as_str()) {
            (_, "") => return Ok(None),
            (Measure::Length, "mm") => 1.0,
            (Measure::Length, "cm") => 10.0,
            (Measure::Length, "m") => 1_000.0,
            (Measure::Angle, "°" | "deg" | "grad") => 1.0,
            (Measure::Angle, "rad") => 1.0_f64.to_degrees(),
            (Measure::Length, _) => {
                return Err(InputError::new(
                    at,
                    format!("“{name}” is not a unit of length. Use mm, cm or m"),
                    format!("„{name}“ ist keine Längeneinheit. Möglich sind mm, cm und m"),
                ));
            }
            (Measure::Angle, _) => {
                return Err(InputError::new(
                    at,
                    format!("“{name}” is not a unit of angle. Use ° or leave it out"),
                    format!("„{name}“ ist keine Winkeleinheit. Möglich ist ° oder nichts"),
                ));
            }
            (Measure::Plain, _) => {
                return Err(InputError::new(
                    at,
                    "This number has no unit",
                    "Diese Zahl hat keine Einheit",
                ));
            }
        };
        Ok(Some((factor, at)))
    }
}

/// Why a length such as `2.400` in a field of the German window is asked back: most who type it there mean 2400, and it
/// would be read as 2,4. Whole lines, coordinates and lengths in cm or m keep the point.
pub(crate) fn two_readings(text: &str, language: Language) -> Option<InputError> {
    let is_sign = |c: char| matches!(c, ',' | '.');
    if language != Language::German || text.contains([';', '<']) {
        return None;
    }
    let mut rest = 0;
    while let Some(found) = text
        .get(rest..)?
        .find(|c: char| c.is_ascii_digit() || is_sign(c))
    {
        let start = rest + found;
        let own = text.get(start..)?;
        let length = own.find(|c: char| !c.is_ascii_digit() && !is_sign(c));
        let end = start + length.unwrap_or(own.len());
        rest = end;
        let typed = text.get(start..end)?;
        let after = text.get(end..)?.trim_start().to_lowercase();
        let unit = after.split(|c: char| !c.is_alphabetic()).next();
        if matches!(unit, Some("m" | "cm")) {
            continue;
        }
        let Some((whole, fraction)) = typed.split_once('.') else {
            continue;
        };
        let is_first = (1..=3).contains(&whole.len()) && !whole.starts_with('0');
        let is_group = |part: &str| part.len() == 3 && part.bytes().all(|b| b.is_ascii_digit());
        if !is_first || whole.contains(',') || !fraction.split('.').all(is_group) {
            continue;
        }
        let plain = typed.replace('.', "");
        let less = fraction.trim_end_matches('0');
        let (en, de) = if fraction.contains('.') {
            (plain.clone(), plain)
        } else if less.is_empty() {
            (
                format!("{plain} or {whole}"),
                format!("{plain} oder {whole}"),
            )
        } else {
            let (point, comma) = (format!("{whole}.{less}"), format!("{whole},{less}"));
            (
                format!("{plain} or {point}"),
                format!("{plain} oder {comma}"),
            )
        };
        return Some(InputError::new(
            start..end,
            format!("“{typed}”: {en}? Type it without the point"),
            format!("„{typed}“: {de}? Bitte ohne Punkt tippen"),
        ));
    }
    None
}

fn two_decimal_signs(at: Range<usize>) -> InputError {
    InputError::new(
        at,
        "A number has only one decimal sign",
        "Eine Zahl hat nur ein Komma",
    )
}
