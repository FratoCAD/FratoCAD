//! Notes that stay in the view: markers with a number or sign, and measured distances. They keep
//! their size on the screen and are never hidden by solids.

use frato_geom::{DVec2, DVec3};

use crate::camera::Camera;
use crate::input::Language;
use crate::scene::{Highlight, ItemId};

pub type NoteId = u64;

/// A number or sign that points to a place, for example to a finding of a check.
#[derive(Debug, Clone, PartialEq)]
pub struct Marker {
    pub id: NoteId,
    pub at: DVec3,
    /// A few characters.
    pub text: String,
    pub kind: Highlight,
}

/// A few words at a solid. They stand before it and are hidden by what stands before the solid.
#[derive(Debug, Clone, PartialEq)]
pub struct Caption {
    /// The middle of the box around the solid.
    pub at: DVec3,
    /// From there square to three neighbouring sides of the box.
    pub reach: [DVec3; 3],
    pub text: String,
    /// Shown only while this item is selected.
    pub only_with: Option<ItemId>,
}

impl Caption {
    /// Where the way from the middle to the eye leaves the box, and a little farther.
    pub(crate) fn before(&self, to_eye: DVec3) -> DVec3 {
        const CLEAR: f64 = 1.0;
        let ways = self.reach.iter().filter_map(|side| {
            let share = to_eye.dot(*side).abs() / side.length_squared();
            (share > 1e-12).then(|| 1.0 / share)
        });
        let way = ways.fold(f64::INFINITY, f64::min);
        let way = if way.is_finite() { way } else { 0.0 };
        self.at + to_eye * (way + CLEAR)
    }
}

/// A distance that was measured, drawn as a dimension line.
#[derive(Debug, Clone, PartialEq)]
pub struct Dimension {
    pub id: NoteId,
    pub a: DVec3,
    pub b: DVec3,
    /// The direction in which the line stands off from the two points; without it the line runs
    /// from point to point.
    pub offset: Option<DVec3>,
    /// How far it stands off, in points on the screen. Several lines side by side need several
    /// distances.
    pub lift: f32,
    /// Where the line itself runs, instead of standing off.
    pub line: Option<[DVec3; 2]>,
    /// Written on the line; empty for nothing.
    pub text: String,
    /// Written at the end of the line, beyond it; empty for nothing.
    pub sum: String,
    pub is_selected: bool,
}

impl Dimension {
    /// With the distance as its text, in millimetres as on a drawing: `1250` or `1250,5`.
    pub fn new(id: NoteId, a: DVec3, b: DVec3, language: Language) -> Self {
        Self {
            id,
            a,
            b,
            offset: None,
            lift: 30.0,
            line: None,
            text: millimetres(a.distance(b), language),
            sum: String::new(),
            is_selected: false,
        }
    }

    pub fn beside(self, direction: DVec3) -> Self {
        Self {
            offset: Some(direction),
            ..self
        }
    }

    /// The ends of the line itself, moved off the two points.
    pub(crate) fn line(&self, camera: &Camera, size: DVec2) -> [DVec3; 2] {
        if let Some(line) = self.line {
            return line;
        }
        let shift = self.offset.and_then(DVec3::try_normalize).map(|direction| {
            let depth = camera.depth_of((self.a + self.b) * 0.5);
            direction * camera.pixel_size_at_depth(depth, size.y) * f64::from(self.lift)
        });
        [self.a, self.b].map(|end| end + shift.unwrap_or_default())
    }
}

/// As on a drawing: `1250` or `1250,5`.
pub fn millimetres(value: f64, language: Language) -> String {
    let text = format!("{value:.1}");
    let text = text.strip_suffix(".0").unwrap_or(&text);
    match language {
        Language::German => text.replace('.', ","),
        Language::English => text.to_owned(),
    }
}
