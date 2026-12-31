use std::ops::Range;

use frato_command::ParamKind;
use frato_geom::DVec3;

use super::{InputError, Measure, number};
use crate::texts::SHOW_THE_WAY;

const AXES: [&str; 3] = ["X", "Y", "Z"];

/// The steepest pitch of a step, in degrees; plumb has no height.
const STEEPEST: f64 = 89.0;

/// An axis that the next point is held to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Axis {
    X,
    Y,
    Z,
    /// Square to the work plane, on the side that it faces.
    Square,
}

impl Axis {
    pub(crate) fn of(letter: char) -> Option<Self> {
        match letter {
            'x' | 'X' => Some(Self::X),
            'y' | 'Y' => Some(Self::Y),
            'z' | 'Z' => Some(Self::Z),
            'n' | 'N' => Some(Self::Square),
            _ => None,
        }
    }

    /// Whether it is an axis of the drawing, whatever the work plane is.
    pub(crate) fn is_fixed(self) -> bool {
        self != Self::Square
    }

    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::X => "X",
            Self::Y => "Y",
            Self::Z => "Z",
            Self::Square => "N",
        }
    }

    /// Its unit direction. `square` is the normal of the work plane; an axis that needs one says so at `at`.
    fn unit(self, square: Option<DVec3>, at: Range<usize>) -> Result<DVec3, InputError> {
        match self {
            Self::X => Ok(DVec3::X),
            Self::Y => Ok(DVec3::Y),
            Self::Z => Ok(DVec3::Z),
            Self::Square => square.ok_or_else(|| {
                InputError::new(
                    at,
                    "n is square to the work plane, and none is set. Set one first, or take x, y or z",
                    "n steht senkrecht auf der Arbeitsebene, und es ist keine gesetzt. Erst eine setzen, oder x, y \
                     oder z nehmen",
                )
            }),
        }
    }
}

/// `x500` in its two parts. A word such as `nein` only begins like one.
fn along(text: &str) -> Option<(Axis, &str)> {
    let mut letters = text.chars();
    let axis = Axis::of(letters.next()?)?;
    let is_step = |rest: &str| !rest.contains(';') && !rest.starts_with(char::is_alphabetic);
    Some((axis, letters.as_str())).filter(|(_, rest)| is_step(rest))
}

/// Whether the word is a point, rather than whatever may follow one.
pub(super) fn is_point(word: &str) -> bool {
    let is_step = |(_, rest): (Axis, &str)| number(rest, Measure::Length).is_ok();
    word.contains(';') || word.starts_with('@') || along(word).is_some_and(is_step)
}

/// Whether the text is meant as a point: with an axis alone or a number as well, which go by the pointer. Its first word
/// tells, since a command may be followed by points.
pub(crate) fn says_point(text: &str) -> bool {
    let first = text.split_whitespace().next().unwrap_or_default();
    is_point(first) || is_axis(first) || number(first, Measure::Length).is_ok()
}

/// Whether a point that was read says nothing about its height: `x;y`, and no step from another one.
pub(super) fn is_in_plan(text: &str) -> bool {
    !text.trim_start().starts_with('@') && text.matches(';').count() == 1
}

/// Whether the word is an axis without a length.
pub(super) fn is_axis(word: &str) -> bool {
    along(word.trim()).is_some_and(|(_, rest)| rest.is_empty())
}

/// Whether the word is an axis with or without a sign, and nothing else.
pub(super) fn is_bare_axis(word: &str) -> bool {
    let axis = word.trim().trim_start_matches(['+', '-', '−']);
    is_axis(axis) && direction(word, Some(DVec3::Z)).is_ok()
}

/// Whether the text for a point or a direction means something else in another work plane: `n`, `n500` or `-n`.
pub(crate) fn goes_by_plane(kind: ParamKind, text: &str) -> bool {
    let axis = text.trim().trim_start_matches(['+', '-', '−']);
    matches!(kind, ParamKind::Point | ParamKind::Direction)
        && along(axis).is_some_and(|(axis, _)| axis == Axis::Square)
}

/// What a text such as `x`, `x500` or `500` says about the next point so far: the axis it is held
/// to, and how far away it is.
pub(crate) fn held(text: &str) -> (Option<Axis>, Option<f64>) {
    let text = text.trim();
    let (axis, rest) = match along(text) {
        Some((axis, rest)) => (Some(axis), rest),
        None => (None, text),
    };
    (axis, number(rest, Measure::Length).ok())
}

/// Reads `x;y;z`, or `x;y` on height 0. Counted from `reference`, it may also be `@dx;dy;dz` or `x500`
/// along an axis; `500` goes towards the pointer, and `x` to where the pointer is on that axis. The
/// height of a step may be a pitch: `@dx;dy;5°`. `n500` goes along `square`, the normal of the work plane.
pub fn point(
    text: &str,
    reference: Option<DVec3>,
    pointer: Option<DVec3>,
    square: Option<DVec3>,
) -> Result<DVec3, InputError> {
    let trimmed = text.trim_start();
    let offset = text.len() - trimmed.len();
    let start = || {
        reference.ok_or_else(|| {
            InputError::new(
                offset..offset + 1,
                "There is no previous point to count from",
                "Es gibt noch keinen vorigen Punkt, von dem aus gezählt wird",
            )
        })
    };
    let no_way = || InputError {
        at: offset..text.trim_end().len(),
        message: SHOW_THE_WAY.into(),
    };
    if let Some(rest) = trimmed.strip_prefix('@') {
        if let Some(error) = commas(text) {
            return Err(error);
        }
        let step = triple(rest, true).map_err(|error| error.shifted(offset + 1))?;
        return finite(start()? + step, text);
    }
    if let Some((axis, rest)) = along(trimmed) {
        let start = start()?;
        let unit = axis.unit(square, offset..offset + 1)?;
        let length = if rest.trim().is_empty() {
            (pointer.ok_or_else(no_way)? - start).dot(unit)
        } else {
            number(rest, Measure::Length).map_err(|error| error.shifted(offset + 1))?
        };
        return finite(start + unit * length, text);
    }
    if let (Some(start), Some(pointer)) = (reference, pointer)
        && !trimmed.contains(';')
    {
        let length =
            number(text, Measure::Length).map_err(|error| commas(text).unwrap_or(error))?;
        let way = (pointer - start).try_normalize().ok_or_else(no_way)?;
        return finite(start + way * length, text);
    }
    triple(text, false)
}

/// Reads `x;y;z` or an axis such as `z` or `-x`; `n` is `square`, the normal of the work plane. The length must be above
/// zero.
pub fn direction(text: &str, square: Option<DVec3>) -> Result<DVec3, InputError> {
    let trimmed = text.trim();
    let offset = text.len() - text.trim_start().len();
    let (sign, axis) = match trimmed.strip_prefix(['-', '−']) {
        Some(axis) => (-1.0, axis),
        None => (1.0, trimmed.strip_prefix('+').unwrap_or(trimmed)),
    };
    let end = offset + trimmed.len();
    if let Some((axis, "")) = along(axis) {
        let unit = axis.unit(square, end - 1..end)?;
        // Adding zero turns -0 into 0.
        return Ok(unit * sign + DVec3::ZERO);
    }
    let (skipped, values) = match trimmed.strip_prefix('@') {
        Some(rest) => (offset + 1, rest),
        None => (offset, trimmed),
    };
    if !values.is_empty() && !values.contains(';') {
        if let Some(error) = commas(text) {
            return Err(error);
        }
        return Err(InputError::new(
            offset..offset + trimmed.len(),
            "A direction is x;y;z or an axis such as z",
            "Eine Richtung ist x;y;z oder eine Achse wie z",
        ));
    }
    let vector = triple(values, true).map_err(|error| error.shifted(skipped))?;
    if vector == DVec3::ZERO {
        return Err(InputError::new(
            offset..offset + trimmed.len(),
            "A direction needs a length above zero",
            "Eine Richtung braucht eine Länge über null",
        ));
    }
    finite(vector, text)
}

fn finite(point: DVec3, text: &str) -> Result<DVec3, InputError> {
    if point.is_finite() && point.length().is_finite() {
        Ok(point)
    } else {
        Err(InputError::new(
            0..text.len(),
            "This number is too large",
            "Diese Zahl ist zu groß",
        ))
    }
}

/// Reads the height of a step that is given as a pitch, such as `5°`, over a level distance. `None` if
/// it is a length.
fn pitch(text: &str, level: f64, is_step: bool) -> Option<Result<f64, InputError>> {
    let typed = text.trim_end();
    let lower = typed.to_lowercase();
    if !["°", "deg", "grad"]
        .iter()
        .any(|unit| lower.ends_with(unit))
    {
        return None;
    }
    let at = text.len() - text.trim_start().len()..typed.len();
    Some(if !is_step {
        Err(InputError::new(
            at,
            "A pitch counts from a point: @4000;0;5° rises by 5° over 4000",
            "Eine Neigung zählt von einem Punkt aus: @4000;0;5° steigt auf 4000 mit 5°",
        ))
    } else if level == 0.0 {
        Err(InputError::new(
            at,
            "A pitch needs a level distance in X or Y",
            "Eine Neigung braucht eine waagerechte Strecke in X oder Y",
        ))
    } else {
        number(text, Measure::Angle).and_then(|angle| {
            if angle.abs() <= STEEPEST.to_radians() {
                Ok(level * angle.tan())
            } else {
                Err(InputError::new(
                    at,
                    "A pitch is at most 89° up or down",
                    "Eine Neigung hat höchstens 89° nach oben oder unten",
                ))
            }
        })
    })
}

/// Reads `x;y;z`, or `x;y` for a point on height 0. A step may say its height as a pitch.
fn triple(text: &str, is_step: bool) -> Result<DVec3, InputError> {
    if let Some(error) = commas(text) {
        return Err(error);
    }
    let mut parts = split(text, ';');
    let mut coordinates = [0.0; 3];
    // How far the values so far go in plan.
    let mut level = 0.0_f64;
    for (index, (coordinate, axis)) in coordinates.iter_mut().zip(AXES).enumerate() {
        let Some(at) = parts.next() else {
            if index == 2 {
                break;
            }
            let end = text.trim_end().len();
            return Err(InputError::new(
                end..end,
                "A point has two or three values: x;y or x;y;z",
                "Ein Punkt hat zwei oder drei Werte: x;y oder x;y;z",
            ));
        };
        let part = text.get(at.clone()).unwrap_or_default();
        if part.trim().is_empty() {
            return Err(missing(at, axis));
        }
        let steep = if index == 2 {
            pitch(part, level, is_step)
        } else {
            None
        };
        let read = steep.unwrap_or_else(|| number(part, Measure::Length));
        *coordinate = read.map_err(|error| error.shifted(at.start))?;
        level = level.hypot(*coordinate);
    }
    if let Some(extra) = parts.next() {
        return Err(InputError::new(
            extra.start..text.len(),
            "A point has only three values",
            "Ein Punkt hat nur drei Werte",
        ));
    }
    Ok(DVec3::from_array(coordinates))
}

fn missing(at: Range<usize>, axis: &str) -> InputError {
    InputError::new(
        at,
        format!("The {axis} value is missing"),
        format!("Der {axis}-Wert fehlt"),
    )
}

/// Whoever writes `0,0` or `1,2,3` means a point. A comma belongs to one number here, so the answer
/// shows the same values as a point.
fn commas(text: &str) -> Option<InputError> {
    let typed = text.trim();
    if typed.contains(';') || !typed.contains(',') {
        return None;
    }
    let parts: Vec<&str> = typed.split(',').map(str::trim).collect();
    let meant = match parts.as_slice() {
        [_, _] | [_, _, _] => parts.join(";"),
        // Every other comma stands before decimals.
        [a, b, c, d] => format!("{a},{b};{c},{d}"),
        [a, b, c, d, e, f] => format!("{a},{b};{c},{d};{e},{f}"),
        _ => String::new(),
    };
    let start = text.len() - text.trim_start().len();
    let at = start..start + typed.len();
    let values = meant.strip_prefix('@').unwrap_or(&meant);
    let is_right = !values.is_empty() && triple(values, true).is_ok();
    Some(if is_right {
        InputError::new(
            at,
            format!("Semicolons stand between x, y and z. Do you mean {meant}?"),
            format!("Zwischen x, y und z steht ein Semikolon. Meinst du {meant}?"),
        )
    } else {
        InputError::new(
            at,
            "Semicolons stand between the values: x;y or x;y;z",
            "Zwischen den Werten steht ein Semikolon: x;y oder x;y;z",
        )
    })
}

/// The byte ranges between the separators.
pub(super) fn split(text: &str, separator: char) -> impl Iterator<Item = Range<usize>> + '_ {
    let mut start = 0;
    text.split(separator).map(move |part| {
        let at = start..start + part.len();
        start = at.end + separator.len_utf8();
        at
    })
}
