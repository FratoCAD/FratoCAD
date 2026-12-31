//! Lines, faces, texts, notes, signs and pictures that somebody put on a plan. Their points lie in the plane of a view in
//! millimetres of the building, or on the sheet in those of the paper.

use std::sync::Arc;

use frato_drawing::{
    FreeFastener, OwnArea, OwnContent, OwnFill, OwnForm, OwnLetters, OwnNote, OwnPen, OwnPicture,
    OwnShape, OwnSign, OwnText, OwnTip, SignKind,
};
use frato_geom::{DVec2, DVec3, GeomError, OutlineWork, Region};
use frato_timber::{MAX_COORDINATE, Model};
use serde::{Deserialize, Serialize};

use crate::doc::Doc;
use crate::drawings::anchor::{Anchor, Away, Scene};
use crate::drawings::pictures::Picture;
use crate::drawings::seen::Seen;
use crate::drawings::stored::is_near;
use crate::session::Session;

use super::holding::Hold;

/// Most points of one thing.
pub(in crate::drawings) const MOST_POINTS: usize = 10_000;
/// Most corners of a face with all its holes.
pub(in crate::drawings) const MOST_CORNERS: usize = 2000;
/// The pens that there are, in mm.
pub(in crate::drawings) const WIDTHS: [f64; 6] = [0.13, 0.18, 0.25, 0.35, 0.5, 0.7];
/// The height of capitals, in mm.
pub(in crate::drawings) const HEIGHTS: std::ops::RangeInclusive<f64> = 1.8..=20.0;
/// From one hatching line to the next, in mm on the paper.
pub(in crate::drawings) const SPACINGS: std::ops::RangeInclusive<f64> = 0.5..=50.0;
/// How large a sign can get, in mm on the paper.
pub(in crate::drawings) const SIZES: std::ops::RangeInclusive<f64> = 5.0..=300.0;
/// How thick a fastener can be that is only drawn, in mm.
pub(in crate::drawings) const DIAMETERS: std::ops::RangeInclusive<f64> = 1.0..=200.0;
/// Most characters and most lines of a text.
const MOST_LETTERS: usize = 4000;
const MOST_ROWS: usize = 60;
pub(super) type At = [f64; 2];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct Shape {
    pub form: OwnForm,
    pub points: Vec<At>,
    pub pen: OwnPen,
    #[serde(default)]
    pub arrows: [bool; 2],
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct Area {
    /// The outline, and what is cut out of it.
    pub outlines: Vec<Vec<At>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fill: Option<OwnFill>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub border: Option<OwnPen>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct Written {
    pub at: At,
    pub text: String,
    pub letters: OwnLetters,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct Noted {
    /// The tip, as long as it hangs on nothing.
    pub at: At,
    /// The place on a part, the hole or the crossing that it points at.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub on: Option<Anchor>,
    /// From the tip to the text, on the paper.
    pub by: At,
    pub text: String,
    pub letters: OwnLetters,
    #[serde(default)]
    pub end: OwnTip,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum SignOf {
    North,
    Scale,
    Bolt,
    Screw,
    Dowel,
    Nail,
    Hole,
}

impl SignOf {
    /// The fastener that it stands for. The model does not have it.
    pub fn fastener(self) -> Option<FreeFastener> {
        Some(match self {
            Self::North | Self::Scale => return None,
            Self::Bolt => FreeFastener::Bolt,
            Self::Screw => FreeFastener::Screw,
            Self::Dowel => FreeFastener::Dowel,
            Self::Nail => FreeFastener::Nail,
            Self::Hole => FreeFastener::Hole,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct Sign {
    pub sign: SignOf,
    pub at: At,
    /// Of an arrow and a bar, on the paper.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<f64>,
    /// Of a fastener, in the building.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub diameter: Option<f64>,
    /// The other end of a fastener that is seen from the side.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to: Option<At>,
    /// What stands beside a fastener.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub text: String,
    /// The view that says where north is, if it stands on the sheet itself.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub of: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct Pictured {
    /// The lower left corner.
    pub at: At,
    pub width: f64,
    /// The name of its picture in the file.
    pub picture: String,
    #[serde(skip)]
    pub is: Option<Arc<Picture>>,
}

/// What the points of a thing depend on.
pub(crate) struct Around<'a> {
    pub doc: &'a Doc,
    pub model: &'a Model,
    /// The keys of the views, and where right and up in them go in the world.
    pub planes: Vec<(String, DVec3, DVec3)>,
    /// The way to the north in the world, if the project says so.
    pub north: Option<DVec3>,
    pub(in crate::drawings) session: &'a Session,
    pub(in crate::drawings) seen: &'a Seen,
}

/// The way to the north, `degrees` clockwise from the Y axis.
pub(in crate::drawings) fn north_way(degrees: f64) -> DVec3 {
    let way = DVec2::from_angle(-degrees.to_radians()).rotate(DVec2::Y);
    way.extend(0.0)
}

impl Around<'_> {
    /// The height that the sheet calls ±0.00, if that is not the zero of the project.
    pub(in crate::drawings) fn zero(&self) -> Option<f64> {
        self.seen.zero(self.session)
    }

    /// A point of the world in the plane of a view. None if nothing is seen in that now.
    pub fn flat(&self, view: &str, point: DVec3) -> Option<DVec2> {
        let (_, right, up) = self.planes.iter().find(|(key, ..)| key == view)?;
        Some(DVec2::new(point.dot(*right), point.dot(*up)))
    }

    /// Where north is on the paper of a view that looks straight down or up.
    pub fn north_in(&self, view: &str) -> Option<DVec2> {
        let way = self.flat(view, self.north?)?;
        way.try_normalize().filter(|_| way.length() > 0.99)
    }

    /// How far the point that a thing holds on went in the plane of its view.
    pub fn shift(&self, view: &str, hold: Option<&Hold>) -> DVec2 {
        self.shift_in(self.seen.scene(view, self.model), view, hold)
            .unwrap_or_default()
    }

    pub(super) fn shift_in(
        &self,
        scene: Scene<'_>,
        view: &str,
        hold: Option<&Hold>,
    ) -> Result<DVec2, Away> {
        hold.map_or(Ok(DVec2::ZERO), |hold| {
            hold.shift(self.doc, scene, |at| self.flat(view, at))
        })
    }
}

fn is_place(at: &At, on_sheet: bool) -> bool {
    let near = at.iter().all(|own| own.abs() <= 4.0 * MAX_COORDINATE);
    if on_sheet { is_near(at) } else { near }
}

fn is_sound_pen(pen: OwnPen) -> bool {
    match pen {
        OwnPen::Like(_) => true,
        OwnPen::Own(pen) => WIDTHS.contains(&pen.width),
    }
}

fn is_sound_text(text: &str, letters: &OwnLetters) -> bool {
    is_text(text) && HEIGHTS.contains(&letters.height)
}

/// Whether a text has something to read and is not too long.
pub(in crate::drawings) fn is_text(text: &str) -> bool {
    !text.trim().is_empty()
        && text.chars().count() <= MOST_LETTERS
        && text.lines().count() <= MOST_ROWS
}

impl Shape {
    /// How many points a form has.
    pub fn count_of(form: OwnForm) -> std::ops::RangeInclusive<usize> {
        match form {
            OwnForm::Line => 2..=MOST_POINTS,
            OwnForm::Closed => 3..=MOST_POINTS,
            OwnForm::Rectangle | OwnForm::Circle | OwnForm::Cloud => 2..=2,
            OwnForm::Arc => 3..=3,
        }
    }

    pub fn is_sound(&self, on_sheet: bool) -> bool {
        Self::count_of(self.form).contains(&self.points.len())
            && self.points.iter().all(|at| is_place(at, on_sheet))
            && is_sound_pen(self.pen)
    }
}

/// Whether outlines are a face with holes, on a paper where a millimetre is `scale` of theirs.
pub(super) fn check_outlines(
    outlines: &[Vec<[f64; 2]>],
    scale: f64,
    work: &mut OutlineWork,
) -> Result<(), GeomError> {
    let mut lines = outlines.iter().map(|line| {
        let points = line.iter().map(|at| DVec2::from_array(*at) / scale);
        points.collect::<Vec<DVec2>>()
    });
    Region::new_within(lines.next().unwrap_or_default(), lines.collect(), work).map(|_| ())
}

impl Area {
    /// Whether a face of a file is one that could have been drawn. That is asked of what is sound otherwise.
    /// `work` is what is left for the faces of the file.
    pub fn is_face(&self, work: &mut OutlineWork) -> bool {
        let count: usize = self.outlines.iter().map(Vec::len).sum();
        count <= MOST_CORNERS && check_outlines(&self.outlines, 1.0, work).is_ok()
    }

    pub fn is_sound(&self, on_sheet: bool) -> bool {
        let points = self.outlines.iter().flatten();
        let fill = self.fill.is_none_or(|fill| match fill {
            OwnFill::Grey(grey) => (0.0..=1.0).contains(&grey),
            OwnFill::Lines { angle, spacing, .. } => {
                angle.is_finite() && angle.abs() <= 7.0 && SPACINGS.contains(&spacing)
            }
        });
        !self.outlines.is_empty()
            && self.outlines.iter().all(|line| line.len() >= 3)
            && points.clone().count() <= MOST_POINTS
            && points.clone().all(|at| is_place(at, on_sheet))
            && fill
            && self.border.is_none_or(is_sound_pen)
            && (self.fill.is_some() || self.border.is_some())
    }
}

impl Written {
    pub fn is_sound(&self, on_sheet: bool) -> bool {
        is_place(&self.at, on_sheet) && is_sound_text(&self.text, &self.letters)
    }
}

impl Noted {
    pub fn is_sound(&self, on_sheet: bool) -> bool {
        is_place(&self.at, on_sheet)
            && is_near(&self.by)
            && is_sound_text(&self.text, &self.letters)
    }
}

impl Sign {
    pub fn is_sound(&self, on_sheet: bool) -> bool {
        let is_fastener = self.sign.fastener().is_some();
        let has_measure = if is_fastener {
            self.size.is_none() && self.diameter.is_some_and(|own| DIAMETERS.contains(&own))
        } else {
            self.size.is_some_and(|own| SIZES.contains(&own))
                && self.diameter.is_none()
                && self.to.is_none()
                && self.text.is_empty()
        };
        is_place(&self.at, on_sheet)
            && self.to.is_none_or(|to| is_place(&to, on_sheet))
            && has_measure
            && (self.text.is_empty() || is_text(&self.text))
            && self.of.chars().count() <= crate::params::MAX_KEY
    }
}

impl Pictured {
    pub fn is_sound(&self, on_sheet: bool) -> bool {
        is_place(&self.at, on_sheet)
            && self.width > 0.0
            && is_place(&[self.width, 0.0], on_sheet)
            && self.picture.len() <= 100
    }
}

/// What of the kinds with points in a plane is alike.
pub(crate) enum Drawn<'a> {
    Shape(&'a Shape),
    Area(&'a Area),
    Text(&'a Written),
    Note(&'a Noted),
    Sign(&'a Sign),
    Picture(&'a Pictured),
}

impl Drawn<'_> {
    pub fn is_sound(&self, on_sheet: bool) -> bool {
        match self {
            Self::Shape(own) => own.is_sound(on_sheet),
            Self::Area(own) => own.is_sound(on_sheet),
            Self::Text(own) => own.is_sound(on_sheet),
            Self::Note(own) => own.is_sound(on_sheet),
            Self::Sign(own) => own.is_sound(on_sheet),
            Self::Picture(own) => own.is_sound(on_sheet),
        }
    }

    /// As it is drawn in the view of the scene, with its points moved along by `shift`, or why it sleeps.
    pub(in crate::drawings) fn now(
        &self,
        scene: Scene<'_>,
        shift: DVec2,
        around: &Around<'_>,
    ) -> Result<OwnContent, Away> {
        let view = scene.view;
        let place = |at: &At| DVec2::from_array(*at) + shift;
        let places = |points: &[At]| points.iter().map(place).collect::<Vec<DVec2>>();
        Ok(match self {
            Self::Shape(own) => OwnContent::Shape(OwnShape {
                form: own.form,
                points: places(&own.points),
                pen: own.pen,
                arrows: own.arrows,
            }),
            Self::Area(own) => OwnContent::Area(OwnArea {
                outlines: own.outlines.iter().map(|line| places(line)).collect(),
                fill: own.fill,
                border: own.border,
            }),
            Self::Text(own) => OwnContent::Text(OwnText {
                at: place(&own.at),
                text: own.text.clone(),
                letters: own.letters,
            }),
            Self::Note(own) => OwnContent::Note(OwnNote {
                tip: match &own.on {
                    Some(on) => {
                        let at = around.flat(view, on.now(scene)?);
                        Some(at.ok_or(Away::Unseen)?)
                    }
                    None => Some(place(&own.at)),
                },
                by: DVec2::from_array(own.by),
                text: own.text.clone(),
                letters: own.letters,
                end: own.end,
            }),
            Self::Sign(own) => OwnContent::Sign(OwnSign {
                at: place(&own.at),
                kind: match own.sign {
                    SignOf::Scale => SignKind::Scale,
                    SignOf::Bolt | SignOf::Screw | SignOf::Dowel | SignOf::Nail | SignOf::Hole => {
                        SignKind::Fastener {
                            own: own.sign.fastener().ok_or(Away::Newer)?,
                            diameter: own.diameter.unwrap_or_default(),
                            to: own.to.as_ref().map(place),
                        }
                    }
                    SignOf::North => {
                        let of = if view.is_empty() { &own.of } else { view };
                        SignKind::North(around.north_in(of).ok_or(Away::North)?)
                    }
                },
                size: own.size.unwrap_or_default(),
                text: own.text.clone(),
            }),
            Self::Picture(own) => OwnContent::Picture(OwnPicture {
                at: place(&own.at),
                width: own.width,
                picture: Arc::clone(&own.is.as_ref().ok_or(Away::Newer)?.logo),
            }),
        })
    }
}
