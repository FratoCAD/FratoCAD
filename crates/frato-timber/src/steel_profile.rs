//! Profiles of steel beams (`docs/specs/steel-beams.md`). Nominal sizes of EN 10365, EN 10056-1 and EN 10219-2, in
//! millimetres.

use std::f64::consts::FRAC_PI_4;
use std::fmt;

use frato_geom::brep::Brep;
use frato_geom::{DVec2, Ring, SharedBrep};
use serde::de::IgnoredAny;
use serde::{Deserialize, Deserializer, Serialize};

use crate::body::Body;
use crate::element::Section;
use crate::error::Result;
use crate::joint::Flip;

/// The largest measure of a profile that is typed, and its thinnest wall.
const LARGEST: f64 = 1000.0;
const THINNEST: f64 = 0.5;

/// A rolled profile: its name in the series, height, width, web, flange, and the rounding between the two.
type Row = (u16, f64, f64, f64, f64, f64);

#[rustfmt::skip]
const IPE: [Row; 18] = [
    (80, 80.0, 46.0, 3.8, 5.2, 5.0), (100, 100.0, 55.0, 4.1, 5.7, 7.0), (120, 120.0, 64.0, 4.4, 6.3, 7.0),
    (140, 140.0, 73.0, 4.7, 6.9, 7.0), (160, 160.0, 82.0, 5.0, 7.4, 9.0), (180, 180.0, 91.0, 5.3, 8.0, 9.0),
    (200, 200.0, 100.0, 5.6, 8.5, 12.0), (220, 220.0, 110.0, 5.9, 9.2, 12.0), (240, 240.0, 120.0, 6.2, 9.8, 15.0),
    (270, 270.0, 135.0, 6.6, 10.2, 15.0), (300, 300.0, 150.0, 7.1, 10.7, 15.0), (330, 330.0, 160.0, 7.5, 11.5, 18.0),
    (360, 360.0, 170.0, 8.0, 12.7, 18.0), (400, 400.0, 180.0, 8.6, 13.5, 21.0), (450, 450.0, 190.0, 9.4, 14.6, 21.0),
    (500, 500.0, 200.0, 10.2, 16.0, 21.0), (550, 550.0, 210.0, 11.1, 17.2, 24.0), (600, 600.0, 220.0, 12.0, 19.0, 24.0),
];

#[rustfmt::skip]
const HEA: [Row; 19] = [
    (100, 96.0, 100.0, 5.0, 8.0, 12.0), (120, 114.0, 120.0, 5.0, 8.0, 12.0), (140, 133.0, 140.0, 5.5, 8.5, 12.0),
    (160, 152.0, 160.0, 6.0, 9.0, 15.0), (180, 171.0, 180.0, 6.0, 9.5, 15.0), (200, 190.0, 200.0, 6.5, 10.0, 18.0),
    (220, 210.0, 220.0, 7.0, 11.0, 18.0), (240, 230.0, 240.0, 7.5, 12.0, 21.0), (260, 250.0, 260.0, 7.5, 12.5, 24.0),
    (280, 270.0, 280.0, 8.0, 13.0, 24.0), (300, 290.0, 300.0, 8.5, 14.0, 27.0), (320, 310.0, 300.0, 9.0, 15.5, 27.0),
    (340, 330.0, 300.0, 9.5, 16.5, 27.0), (360, 350.0, 300.0, 10.0, 17.5, 27.0), (400, 390.0, 300.0, 11.0, 19.0, 27.0),
    (450, 440.0, 300.0, 11.5, 21.0, 27.0), (500, 490.0, 300.0, 12.0, 23.0, 27.0), (550, 540.0, 300.0, 12.5, 24.0, 27.0),
    (600, 590.0, 300.0, 13.0, 25.0, 27.0),
];

#[rustfmt::skip]
const HEB: [Row; 19] = [
    (100, 100.0, 100.0, 6.0, 10.0, 12.0), (120, 120.0, 120.0, 6.5, 11.0, 12.0), (140, 140.0, 140.0, 7.0, 12.0, 12.0),
    (160, 160.0, 160.0, 8.0, 13.0, 15.0), (180, 180.0, 180.0, 8.5, 14.0, 15.0), (200, 200.0, 200.0, 9.0, 15.0, 18.0),
    (220, 220.0, 220.0, 9.5, 16.0, 18.0), (240, 240.0, 240.0, 10.0, 17.0, 21.0), (260, 260.0, 260.0, 10.0, 17.5, 24.0),
    (280, 280.0, 280.0, 10.5, 18.0, 24.0), (300, 300.0, 300.0, 11.0, 19.0, 27.0), (320, 320.0, 300.0, 11.5, 20.5, 27.0),
    (340, 340.0, 300.0, 12.0, 21.5, 27.0), (360, 360.0, 300.0, 12.5, 22.5, 27.0), (400, 400.0, 300.0, 13.5, 24.0, 27.0),
    (450, 450.0, 300.0, 14.0, 26.0, 27.0), (500, 500.0, 300.0, 14.5, 28.0, 27.0), (550, 550.0, 300.0, 15.0, 29.0, 27.0),
    (600, 600.0, 300.0, 15.5, 30.0, 27.0),
];

#[rustfmt::skip]
const UPE: [Row; 14] = [
    (80, 80.0, 50.0, 4.0, 7.0, 10.0), (100, 100.0, 55.0, 4.5, 7.5, 10.0), (120, 120.0, 60.0, 5.0, 8.0, 12.0),
    (140, 140.0, 65.0, 5.0, 9.0, 12.0), (160, 160.0, 70.0, 5.5, 9.5, 12.0), (180, 180.0, 75.0, 5.5, 10.5, 12.0),
    (200, 200.0, 80.0, 6.0, 11.0, 13.0), (220, 220.0, 85.0, 6.5, 12.0, 13.0), (240, 240.0, 90.0, 7.0, 12.5, 15.0),
    (270, 270.0, 95.0, 7.5, 13.5, 15.0), (300, 300.0, 100.0, 9.5, 15.0, 15.0), (330, 330.0, 105.0, 11.0, 16.0, 18.0),
    (360, 360.0, 110.0, 12.0, 17.0, 18.0), (400, 400.0, 115.0, 13.5, 18.0, 18.0),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Series {
    Ipe,
    Hea,
    Heb,
    Upe,
}

impl Series {
    const ALL: [Self; 4] = [Self::Ipe, Self::Hea, Self::Heb, Self::Upe];

    fn name(self) -> &'static str {
        match self {
            Self::Ipe => "IPE",
            Self::Hea => "HEA",
            Self::Heb => "HEB",
            Self::Upe => "UPE",
        }
    }

    fn rows(self) -> &'static [Row] {
        match self {
            Self::Ipe => &IPE,
            Self::Hea => &HEA,
            Self::Heb => &HEB,
            Self::Upe => &UPE,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Shape {
    Rolled(Series, Row),
    /// Height, width, thickness.
    Angle(f64, f64, f64),
    /// Height, width, wall.
    Hollow(f64, f64, f64),
    /// Outer diameter, wall.
    Pipe(f64, f64),
}

/// The section of a steel beam. It is written as its name.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct SteelProfile {
    #[serde(rename = "name", serialize_with = "as_text")]
    shape: Shape,
    /// Whether it is the mirror image across its width, and across its height.
    #[serde(skip_serializing_if = "is_as_listed")]
    mirrored: (bool, bool),
}

fn is_as_listed(mirrored: &(bool, bool)) -> bool {
    *mirrored == (false, false)
}

fn as_text<S: serde::Serializer>(shape: &Shape, to: S) -> std::result::Result<S::Ok, S::Error> {
    to.collect_str(shape)
}

/// Why a text names no profile.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NoProfile {
    /// It begins with none of the known letters.
    Unknown,
    /// The series has no such size. The nearest ones, the smaller first.
    Size(Vec<String>),
    /// Numbers are missing, or there are too many of them.
    Numbers,
    /// The wall or the leg leaves no hollow, or something is too small or too large.
    Measures,
}

impl fmt::Display for Shape {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Rolled(series, row) => write!(f, "{} {}", series.name(), row.0),
            Self::Angle(long, short, thick) if long == short => write!(f, "L {long}x{thick}"),
            Self::Angle(long, short, thick) => write!(f, "L {long}x{short}x{thick}"),
            Self::Hollow(height, width, wall) if height == width => {
                write!(f, "SHS {height}x{wall}")
            }
            Self::Hollow(height, width, wall) => write!(f, "RHS {height}x{width}x{wall}"),
            Self::Pipe(diameter, wall) => write!(f, "CHS {diameter}x{wall}"),
        }
    }
}

/// The name of the profile, such as `HEB 160` or `RHS 120x80x5`.
impl fmt::Display for SteelProfile {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.shape.fmt(f)
    }
}

impl SteelProfile {
    /// The names of all rolled profiles that are listed here. Angles, hollow sections and pipes go by their measures.
    pub fn listed() -> impl Iterator<Item = String> {
        let named = |series: Series| {
            let rows = series.rows().iter();
            rows.map(move |row| format!("{} {}", series.name(), row.0))
        };
        Series::ALL.into_iter().flat_map(named)
    }

    /// Reads the name of a profile. Capitals, blanks and a decimal comma do not matter.
    pub fn read(text: &str) -> std::result::Result<Self, NoProfile> {
        let text: String = text.chars().filter(|c| !c.is_whitespace()).collect();
        let text = text
            .to_uppercase()
            .replace(',', ".")
            .replace(['×', '*', '/'], "X");
        let first = text
            .find(|c: char| c.is_ascii_digit())
            .unwrap_or(text.len());
        let (letters, numbers) = text.split_at(first);
        // `HE 160 B`
        let (letters, numbers) = match (letters, numbers.strip_suffix(['A', 'B'])) {
            ("HE", Some(size)) if numbers.ends_with('A') => ("HEA", size),
            ("HE", Some(size)) => ("HEB", size),
            _ => (letters, numbers),
        };
        // `NAN` and `INF` are numbers to the parser.
        let number = |text: &str| text.parse().ok().filter(|n: &f64| n.is_finite());
        let numbers: Option<Vec<f64>> = numbers.split('X').map(number).collect();
        let numbers = numbers.unwrap_or_default();
        let shape = match (letters, numbers.as_slice()) {
            ("L", [leg, thick]) => Shape::Angle(*leg, *leg, *thick),
            ("L", [a, b, thick]) => Shape::Angle(a.max(*b), a.min(*b), *thick),
            ("RHS" | "SHS" | "QRO" | "RRO", [side, wall]) => Shape::Hollow(*side, *side, *wall),
            ("RHS" | "SHS" | "QRO" | "RRO", [a, b, wall]) => Shape::Hollow(*a, *b, *wall),
            ("CHS" | "RO", [diameter, wall]) => Shape::Pipe(*diameter, *wall),
            ("L" | "RHS" | "SHS" | "QRO" | "RRO" | "CHS" | "RO", _) => {
                return Err(NoProfile::Numbers);
            }
            _ => {
                let series = Series::ALL
                    .into_iter()
                    .find(|series| series.name() == letters);
                rolled(series.ok_or(NoProfile::Unknown)?, &numbers)?
            }
        };
        if !shape.is_sound() {
            return Err(NoProfile::Measures);
        }
        Ok(Self {
            shape,
            mirrored: (false, false),
        })
    }

    /// Width and height of the box around it.
    pub fn size(&self) -> (f64, f64) {
        match self.shape {
            Shape::Rolled(_, (_, height, width, ..))
            | Shape::Angle(height, width, _)
            | Shape::Hollow(height, width, _) => (width, height),
            Shape::Pipe(diameter, _) => (diameter, diameter),
        }
    }

    /// The area of the section, with its roundings, in mm2.
    pub fn area(&self) -> f64 {
        // What a rounding of a right corner has less or more than the corner itself.
        let corner = |radius: f64| (1.0 - FRAC_PI_4) * radius * radius;
        match self.shape {
            Shape::Rolled(series, (_, h, b, web, flange, r)) => {
                let corners = if series == Series::Upe { 2.0 } else { 4.0 };
                2.0 * b * flange + (h - 2.0 * flange) * web + corners * corner(r)
            }
            Shape::Angle(h, b, thick) => (h + b - thick) * thick,
            Shape::Hollow(h, b, wall) => {
                let (outside, inside) = roundings(wall);
                let hollow = (h - 2.0 * wall) * (b - 2.0 * wall) - 4.0 * corner(inside);
                h * b - 4.0 * corner(outside) - hollow
            }
            Shape::Pipe(diameter, wall) => 4.0 * FRAC_PI_4 * (diameter - wall) * wall,
        }
    }

    /// The outline and its hollow, in the plane of width and height with the corner of the box at the origin.
    fn rings(&self) -> Result<Vec<Ring>> {
        let sharp = |y: f64, z: f64| (DVec2::new(y, z), 0.0);
        let round = |y: f64, z: f64, radius: f64| (DVec2::new(y, z), radius);
        let block = |from: f64, width: f64, height: f64, radius: f64| {
            let (right, top) = (from + width, from + height);
            [
                round(from, from, radius),
                round(right, from, radius),
                round(right, top, radius),
                round(from, top, radius),
            ]
        };
        let mut rings = match self.shape {
            Shape::Rolled(Series::Upe, (_, h, b, web, flange, r)) => vec![vec![
                sharp(0.0, 0.0),
                sharp(b, 0.0),
                sharp(b, flange),
                round(web, flange, r),
                round(web, h - flange, r),
                sharp(b, h - flange),
                sharp(b, h),
                sharp(0.0, h),
            ]],
            Shape::Rolled(_, (_, h, b, web, flange, r)) => {
                let (left, right) = ((b - web) / 2.0, f64::midpoint(b, web));
                vec![vec![
                    sharp(0.0, 0.0),
                    sharp(b, 0.0),
                    sharp(b, flange),
                    round(right, flange, r),
                    round(right, h - flange, r),
                    sharp(b, h - flange),
                    sharp(b, h),
                    sharp(0.0, h),
                    sharp(0.0, h - flange),
                    round(left, h - flange, r),
                    round(left, flange, r),
                    sharp(0.0, flange),
                ]]
            }
            Shape::Angle(h, b, thick) => vec![vec![
                sharp(0.0, 0.0),
                sharp(b, 0.0),
                sharp(b, thick),
                sharp(thick, thick),
                sharp(thick, h),
                sharp(0.0, h),
            ]],
            Shape::Hollow(h, b, wall) => {
                let (outside, inside) = roundings(wall);
                vec![
                    block(0.0, b, h, outside).to_vec(),
                    block(wall, b - 2.0 * wall, h - 2.0 * wall, inside).to_vec(),
                ]
            }
            Shape::Pipe(diameter, wall) => {
                let radius = diameter / 2.0;
                let centre = DVec2::splat(radius);
                let rings = [radius, radius - wall].map(|radius| Ring::circle(centre, radius));
                return Ok(rings.into_iter().collect::<frato_geom::Result<_>>()?);
            }
        };
        let (width, height) = self.size();
        for (at, _) in rings.iter_mut().flatten() {
            // The tables show it as seen from the start of the beam, where the width grows to the left.
            if !self.mirrored.0 {
                at.x = width - at.x;
            }
            if self.mirrored.1 {
                at.y = height - at.y;
            }
        }
        let rings = rings.iter().map(|corners| Ring::rounded(corners));
        Ok(rings.collect::<frato_geom::Result<_>>()?)
    }

    /// A beam of it, from the origin along X.
    pub fn body(self, length: f64) -> Result<Body> {
        let (width, height) = self.size();
        let brep = Brep::drawn(&self.rings()?, length)?;
        Ok(Body {
            section: match self.shape {
                Shape::Pipe(diameter, _) => Section::Round { diameter },
                _ => Section::Rect { width, height },
            },
            length,
            brep: SharedBrep::new(brep)?,
            source: String::new(),
            profile: Some(self),
        })
    }

    pub(crate) fn mirrored(mut self, flip: Flip) -> Self {
        // The others look the same from both sides.
        match (self.shape, flip) {
            (Shape::Rolled(Series::Upe, _) | Shape::Angle(..), Flip::Y(_)) => {
                self.mirrored.0 = !self.mirrored.0;
            }
            (Shape::Angle(..), Flip::Z(_)) => self.mirrored.1 = !self.mirrored.1,
            _ => {}
        }
        self
    }

    /// The other one, seen from the same side as this.
    #[must_use]
    pub fn like(self, other: Self) -> Self {
        let mut next = self;
        if other.mirrored.0 {
            next = next.mirrored(Flip::Y(0.0));
        }
        if other.mirrored.1 {
            next = next.mirrored(Flip::Z(0.0));
        }
        next
    }
}

/// The profile with this size, or the nearest ones.
fn rolled(series: Series, numbers: &[f64]) -> std::result::Result<Shape, NoProfile> {
    let [size] = numbers else {
        return Err(NoProfile::Numbers);
    };
    let rows = series.rows();
    let distance = |row: &Row| (f64::from(row.0) - size).abs();
    if let Some(row) = rows.iter().find(|row| distance(row) < 1e-9) {
        return Ok(Shape::Rolled(series, *row));
    }
    let named = |row: &Row| Shape::Rolled(series, *row).to_string();
    let below = rows.iter().rfind(|row| f64::from(row.0) < *size);
    let above = rows.iter().find(|row| f64::from(row.0) > *size);
    Err(NoProfile::Size(
        below.into_iter().chain(above).map(named).collect(),
    ))
}

/// How round the corners of a hollow section are, outside and inside.
fn roundings(wall: f64) -> (f64, f64) {
    let times = if wall <= 6.0 {
        2.0
    } else if wall <= 10.0 {
        2.5
    } else {
        3.0
    };
    (times * wall, (times - 1.0) * wall)
}

impl Shape {
    /// Whether something is left between the walls and the legs, and nothing is out of all proportion.
    fn is_sound(&self) -> bool {
        let (large, small, wall) = match *self {
            Self::Rolled(..) => return true,
            Self::Angle(long, short, thick) => (long, short - thick, thick),
            Self::Hollow(height, width, wall) => {
                let room = height.min(width) - 2.0 * roundings(wall).0;
                (height.max(width), room, wall)
            }
            Self::Pipe(diameter, wall) => (diameter, diameter - 2.0 * wall, wall),
        };
        large <= LARGEST && small >= THINNEST && wall >= THINNEST
    }
}

/// The profile of a body in a file. One that this version does not know, whatever stands there, does not make the
/// file unreadable: the body keeps its shape and cannot be made longer.
pub(crate) fn from_file<'de, D: Deserializer<'de>>(
    from: D,
) -> std::result::Result<Option<SteelProfile>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Stored {
        Known {
            name: String,
            #[serde(default)]
            mirrored: (bool, bool),
        },
        Other(IgnoredAny),
    }
    Ok(match Stored::deserialize(from)? {
        Stored::Known { name, mirrored } => {
            let profile = SteelProfile::read(&name).ok();
            profile.map(|profile| SteelProfile {
                mirrored,
                ..profile
            })
        }
        Stored::Other(_) => None,
    })
}
