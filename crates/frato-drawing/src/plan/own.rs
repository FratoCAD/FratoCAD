//! What somebody put on a plan by hand: dimensions, angles, diameters and heights. Each measures the parts as they are
//! now, so none of them holds a number. What they show is described in `docs/specs/drawings.md`.
//!
//! Lines, faces, texts, signs and pictures are further [`OwnContent`]s: one says how it is drawn, and all the rest (its
//! key, the view it goes along with, hiding it) is the same for all.

mod dimension;
mod seen;
mod shapes;
mod signs;
mod texts;
mod writing;

use std::sync::Arc;

use frato_geom::{DVec2, DVec3};

pub use super::fasteners::FreeFastener;
pub use dimension::{LineFrom, OwnDimension, OwnPoint, OwnShows, OwnWay};
pub(super) use seen::Rounds;
pub use seen::{Near, NearPlaces, Round, SeenEdge, Station};
pub(crate) use shapes::Hatching;
pub(crate) use shapes::draw_hatching;
pub use shapes::{OwnArea, OwnFill, OwnForm, OwnPen, OwnShape};
pub use signs::{OwnAngle, OwnLegs, OwnLevel, OwnRound};
pub(super) use texts::north_arrow;
pub use texts::{OwnLetters, OwnNote, OwnText, OwnTip};
pub use writing::{Unit, ValueText, Writing};

use super::block::{Block, Frame, Stretch, figure};
use super::drawn::{FAR, led};
use crate::canvas::{Canvas, MARGIN};
use crate::chain::FIGURE;
use crate::length::LengthMap;
use crate::logo::Logo;
use crate::plan::Edits;
use crate::sheet::{Language, NoRoom};
use crate::things::{Moves, ThingKind};
use crate::title_data::TitleField;
use shapes::Left;
use texts::Fields;

/// Something on a plan that somebody put there.
#[derive(Debug, Clone, PartialEq)]
pub struct Own {
    /// No two on a plan have the same. Its key on the sheet is `own/` with this number.
    pub id: u64,
    /// The key of the view that it goes along with, empty for the sheet itself.
    pub view: String,
    /// The parts it measures, by [`PlanPart::id`](crate::PlanPart::id).
    pub parts: Vec<u64>,
    pub content: OwnContent,
}

#[derive(Debug, Clone, PartialEq)]
pub enum OwnContent {
    Dimension(OwnDimension),
    Angle(OwnAngle),
    Round(OwnRound),
    Level(OwnLevel),
    Shape(OwnShape),
    Area(OwnArea),
    Text(OwnText),
    Note(OwnNote),
    Sign(OwnSign),
    Picture(OwnPicture),
}

impl OwnContent {
    /// Faces and pictures come first, then lines and what measures, and texts last, so that these stand free.
    fn layer(&self) -> u8 {
        match self {
            Self::Area(_) | Self::Picture(_) => 0,
            Self::Shape(_) | Self::Sign(_) => 1,
            Self::Dimension(_) | Self::Angle(_) | Self::Round(_) | Self::Level(_) => 2,
            Self::Text(_) | Self::Note(_) => 3,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SignKind {
    /// The arrow to the north, which points this way on the paper.
    North(DVec2),
    /// A bar with lengths of the building.
    Scale,
    /// A fastener that the model does not have. It counts in no list and looks like it.
    Fastener {
        own: FreeFastener,
        /// In mm of the building.
        diameter: f64,
        /// Its other end if it is seen from the side, as [`OwnShape::points`].
        to: Option<DVec2>,
    },
}

/// A sign. The value of an arrow and of a bar comes from the project and the view.
#[derive(Debug, Clone, PartialEq)]
pub struct OwnSign {
    /// The middle of an arrow, the lower left corner of a bar, the head of a fastener. As [`OwnShape::points`].
    pub at: DVec2,
    pub kind: SignKind,
    /// How large an arrow or a bar may get, in mm on the paper.
    pub size: f64,
    /// What stands beside a fastener. Fields as in [`OwnText::text`].
    pub text: String,
}

/// A picture. It lies under the plan.
#[derive(Debug, Clone, PartialEq)]
pub struct OwnPicture {
    /// The lower left corner, as [`OwnShape::points`].
    pub at: DVec2,
    /// Its width in mm of the building in a view, otherwise on the paper. The height follows from the picture.
    pub width: f64,
    pub picture: Arc<Logo>,
}

/// How places of something on a plan become places on the canvas.
#[derive(Clone, Copy)]
struct Ground<'a> {
    /// The view and the lower left corner of its picture. None for the sheet itself.
    view: Option<(&'a Block<'a>, DVec2)>,
    /// One millimetre of the paper on the canvas.
    zoom: f64,
}

impl Ground<'_> {
    fn place(&self, at: DVec2) -> DVec2 {
        match self.view {
            Some((block, corner)) => block.place(corner, at),
            None => at * self.zoom,
        }
    }

    /// The same as if no break shortened the view: there a circle is round and an arc one arc.
    fn unbroken(&self, at: DVec2) -> DVec2 {
        let broken = self.view.and_then(|(block, _)| block.broken());
        broken.map_or_else(
            || self.place(at),
            |(view, origin)| view.low + (at - origin) / view.scale,
        )
    }

    /// What is drawn of a line of such places: a break in the view breaks it too.
    fn lines(&self, line: Vec<DVec2>) -> Vec<Vec<DVec2>> {
        match self.breaks() {
            Some((map, along)) => {
                let line: Vec<DVec2> = line.into_iter().map(along).collect();
                map.line(&line, |y| y)
            }
            None => vec![line],
        }
    }

    /// The same of closed outlines.
    fn outlines(&self, outlines: Vec<Vec<DVec2>>) -> Vec<Vec<DVec2>> {
        match self.breaks() {
            Some((map, along)) => {
                let outlines = outlines.into_iter();
                let along = |line: Vec<DVec2>| line.into_iter().map(&along).collect::<Vec<_>>();
                outlines
                    .flat_map(|line| map.outline(&along(line)))
                    .collect()
            }
            None => outlines,
        }
    }

    /// The breaks of the view, and what makes of a place without them the length there.
    fn breaks(&self) -> Option<(LengthMap, impl Fn(DVec2) -> DVec2 + use<>)> {
        let (view, _) = self.view.and_then(|(block, _)| block.broken())?;
        let (low, scale) = (view.low.x, view.scale);
        let along = move |at: DVec2| at.with_x((at.x - low) * scale);
        Some((LengthMap::of_pieces(&view.pieces, scale), along))
    }
}

/// What the whole sheet says.
pub(super) struct OfSheet<'a> {
    pub(super) language: Language,
    /// One millimetre of the paper on the canvas.
    pub(super) zoom: f64,
    pub(super) scale: f64,
    pub(super) field: &'a dyn Fn(&TitleField) -> Option<String>,
}

/// So far outside of the piece that a view shows a point still counts as on its edge, in mm.
const ON_EDGE: f64 = 0.5;

impl OwnContent {
    /// Whether all that it goes by lies in one break of the view. A text goes to the nearer side of it.
    fn is_in_break(&self, block: &Block<'_>) -> bool {
        let Some((view, origin)) = block.broken() else {
            return false;
        };
        let viewer = &block.frame.picture.viewer;
        let flat = |at: DVec3| viewer.flat(at);
        let points: Vec<DVec2> = match self {
            Self::Dimension(own) => own.points.iter().map(|own| flat(own.at)).collect(),
            Self::Angle(own) => own.legs.corner(flat).into_iter().map(|own| own.0).collect(),
            Self::Round(own) => vec![flat(own.at)],
            Self::Level(own) => vec![flat(own.at)],
            Self::Shape(own) => match (own.form, own.points.as_slice()) {
                (OwnForm::Circle, [middle, on]) => {
                    let radius = DVec2::X * middle.distance(*on);
                    vec![*middle - radius, *middle + radius]
                }
                (_, points) => points.to_vec(),
            },
            Self::Area(own) => own.outlines.iter().flatten().copied().collect(),
            Self::Text(_) | Self::Sign(_) | Self::Picture(_) => Vec::new(),
            Self::Note(own) => own.tip.into_iter().collect(),
        };
        let along = points.iter().map(|at| at.x - origin.x);
        let ends = along.fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), at| {
            (low.min(at), high.max(at))
        });
        let map = LengthMap::of_pieces(&view.pieces, view.scale);
        !points.is_empty() && map.is_left_out(ends.0, ends.1)
    }

    /// Whether it lies where the view of this frame shows nothing, because only a piece of it is drawn.
    fn is_outside(&self, frame: &Frame<'_>) -> bool {
        let Some(clip) = frame.view.clip else {
            return false;
        };
        let viewer = &frame.picture.viewer;
        let (low, high) = clip.corners(viewer);
        let is_out = |at: DVec2| at.cmplt(low - ON_EDGE).any() || at.cmpgt(high + ON_EDGE).any();
        // What reaches into the piece is drawn as a whole.
        let is_beside = |a: DVec2, b: DVec2| {
            a.max(b).cmplt(low - ON_EDGE).any() || a.min(b).cmpgt(high + ON_EDGE).any()
        };
        let is_all_out = |points: &mut dyn Iterator<Item = &DVec2>| {
            let ends = points.fold((DVec2::INFINITY, DVec2::NEG_INFINITY), |ends, at| {
                (ends.0.min(*at), ends.1.max(*at))
            });
            is_beside(ends.0, ends.1)
        };
        match self {
            Self::Dimension(own) => own.points.iter().any(|own| is_out(viewer.flat(own.at))),
            Self::Angle(own) => {
                let corner = own.legs.corner(|at| viewer.flat(at));
                corner.is_some_and(|(tip, _)| is_out(tip))
            }
            Self::Round(own) => is_out(viewer.flat(own.at)),
            Self::Level(own) => is_out(viewer.flat(own.at)),
            Self::Shape(own) => match (own.form, own.points.as_slice()) {
                (OwnForm::Circle, [middle, on]) => {
                    let radius = DVec2::splat(middle.distance(*on));
                    is_beside(*middle - radius, *middle + radius)
                }
                (_, points) => is_all_out(&mut points.iter()),
            },
            Self::Area(own) => is_all_out(&mut own.outlines.iter().flatten()),
            Self::Text(own) => is_out(own.at),
            Self::Note(own) => own.tip.is_some_and(is_out),
            Self::Sign(own) => {
                let to = match &own.kind {
                    SignKind::Fastener { to, .. } => to.as_ref(),
                    _ => None,
                };
                is_all_out(&mut to.into_iter().chain([&own.at]))
            }
            Self::Picture(own) => {
                let [wide, high] = own.picture.size().map(f64::from);
                let size = DVec2::new(own.width, own.width * high / wide.max(1.0));
                is_beside(own.at, own.at + size)
            }
        }
    }
}

/// A view on the canvas and what is needed to draw in it.
#[derive(Clone, Copy)]
struct Spot<'a> {
    block: &'a Block<'a>,
    /// The lower left corner of its picture.
    at: DVec2,
    language: Language,
    /// One millimetre of the paper on the canvas.
    zoom: f64,
}

impl Spot<'_> {
    /// A point of the world in the picture.
    fn flat(&self, point: DVec3) -> DVec2 {
        self.block.frame.picture.viewer.flat(point)
    }

    /// A point of the world on the canvas.
    fn see(&self, point: DVec3) -> DVec2 {
        self.block.place(self.at, self.flat(point))
    }

    /// A length as this one is written.
    fn length(&self, text: &ValueText, value: f64) -> String {
        let frame = self.block.frame;
        text.length(value, frame.writing, frame.figures, self.language)
    }
}

/// A value that finds its place when all lines are there.
enum Waiting {
    /// Over a piece of a dimension line. The things are those of the line and of the value.
    Over(Stretch, String, [Option<u32>; 2]),
    /// At the first of these places that has room, or with a line to the point.
    At(Vec<DVec2>, DVec2, String, [Option<u32>; 2]),
}

/// Draws all of them. The numbers of those that have nothing to measure now, or lie outside of what their view shows,
/// are kept in the sheet. The hatching that comes back is drawn when all texts are there.
pub(super) fn draw(
    canvas: &mut Canvas<'_>,
    views: &[(&Block<'_>, DVec2, Option<u32>)],
    own: &[Own],
    sheet: &OfSheet<'_>,
) -> Vec<Hatching> {
    let (language, zoom) = (sheet.language, sheet.zoom);
    let mut waiting = Vec::new();
    let mut hatching = Vec::new();
    let mut left = Left::new();
    let mut in_order: Vec<&Own> = own.iter().collect();
    in_order.sort_by_key(|own| own.content.layer());
    for thing in in_order {
        let mut views = views.iter();
        let view = views.find(|(block, ..)| block.frame.key == thing.view);
        if view.is_none() && !thing.view.is_empty() {
            canvas.sheet.resting.push(thing.id);
            continue;
        }
        let is_away = |block: &Block<'_>| {
            thing.content.is_outside(block.frame) || thing.content.is_in_break(block)
        };
        if view.is_some_and(|(block, ..)| is_away(block)) {
            canvas.sheet.outside.push(thing.id);
            continue;
        }
        canvas.draw_view(view.and_then(|view| view.2));
        let ground = Ground {
            view: view.map(|(block, at, _)| (*block, *at)),
            zoom,
        };
        let part = view.and_then(|(block, ..)| {
            let id = thing.parts.first()?;
            let mut parts = block.frame.parts.iter();
            parts.find(|part| part.part.id == *id)
        });
        let fields = Fields {
            sheet: sheet.field,
            scale: view.map(|(block, ..)| block.scale * zoom),
            part,
            language,
        };
        let values = match &thing.content {
            OwnContent::Shape(own) => {
                own.draw(canvas, thing, ground);
                Some(Vec::new())
            }
            OwnContent::Area(own) => {
                hatching.extend(own.draw(canvas, thing, ground, &mut left));
                Some(Vec::new())
            }
            OwnContent::Text(own) => {
                own.draw(canvas, thing, ground, &fields);
                Some(Vec::new())
            }
            OwnContent::Note(own) => own
                .draw(canvas, thing, ground, &fields)
                .map(|()| Vec::new()),
            OwnContent::Sign(own) => {
                let scale = fields.scale.unwrap_or(sheet.scale);
                own.draw(canvas, thing, ground, (scale, &fields));
                Some(Vec::new())
            }
            OwnContent::Picture(own) => {
                own.draw(canvas, thing, ground);
                Some(Vec::new())
            }
            measured => view.and_then(|(block, at, _)| {
                let spot = Spot {
                    block,
                    at: *at,
                    language,
                    zoom,
                };
                match measured {
                    OwnContent::Dimension(own) => own.draw(canvas, thing, spot),
                    OwnContent::Angle(own) => own.draw(canvas, thing, spot),
                    OwnContent::Round(own) => own.draw(canvas, thing, spot),
                    OwnContent::Level(own) => own.draw(canvas, thing, spot),
                    _ => None,
                }
            }),
        };
        let view = view.and_then(|view| view.2);
        match values {
            Some(values) => waiting.extend(values.into_iter().map(|own| (view, own))),
            None => canvas.sheet.resting.push(thing.id),
        }
    }
    for (view, value) in waiting {
        canvas.draw_view(view);
        match value {
            Waiting::Over(piece, text, [line, thing]) => {
                canvas.draw_as(thing);
                figure(canvas, piece, &text, line);
            }
            Waiting::At(places, tip, text, [line, thing]) => {
                canvas.draw_as(thing);
                stand(canvas, &places, tip, &text, line);
            }
        }
    }
    canvas.draw_view(None);
    hatching
}

impl OwnPicture {
    fn draw(&self, canvas: &mut Canvas<'_>, own: &Own, ground: Ground<'_>) {
        let thing = canvas.begin_own(own.id, ThingKind::OwnPicture, Moves::Freely, &own.parts);
        let [across, up] = self.picture.size().map(f64::from);
        let size = DVec2::new(self.width, self.width * up / across.max(1.0));
        let ends = [self.at, self.at + size].map(|at| ground.place(at));
        canvas.measured(thing, ends.to_vec());
        canvas.own_picture(ends[0], ends[1] - ends[0], &self.picture);
    }
}

/// Half the size of a level text.
fn half_of(canvas: &Canvas<'_>, text: &str) -> DVec2 {
    DVec2::new(canvas.faces.width(text, FIGURE, false), FIGURE) / 2.0
}

/// Writes a level text at the first place where nothing is in its way, or where only dimension lines are, or else a
/// little off with a line to `tip`, which belongs to the thing `line_of`.
fn stand(canvas: &mut Canvas<'_>, places: &[DVec2], tip: DVec2, text: &str, line_of: Option<u32>) {
    let half = half_of(canvas, text);
    let around = |middle: DVec2, room: f64| (middle - half - room, middle + half + room);
    let is_free = |canvas: &Canvas<'_>, middle: DVec2| {
        let (low, high) = around(middle, MARGIN);
        canvas.is_free(low, high)
    };
    let found = canvas.beside_rings(|canvas| {
        let mut free = places.iter().filter(|middle| is_free(canvas, **middle));
        let good = free.clone().find(|middle| {
            let (low, high) = around(**middle, 0.2);
            !canvas.is_crossed(low, high)
        });
        let good = good.map(|middle| (*middle, false, None));
        good.or_else(|| {
            let middle = free.find(|middle| {
                let (low, high) = around(**middle, 0.3);
                canvas.is_clearable(low, high)
            });
            middle.map(|middle| (*middle, true, None))
        })
        .or_else(|| {
            let has_room = |middle: DVec2| {
                let (low, high) = around(middle, 0.4);
                is_free(canvas, middle) && !canvas.is_crossed(low, high)
            };
            let led = led(canvas, half, &[(tip, DVec2::ZERO)], (FAR, 0.0), &has_room);
            led.map(|(middle, tip, end)| (middle, false, Some([tip, end])))
        })
    });
    let Some((middle, is_crossed, line)) = found else {
        canvas.sheet.leave_out(NoRoom::Value(text.to_owned()));
        return;
    };
    if is_crossed {
        let (low, high) = around(middle, 0.3);
        canvas.clear(low, high);
    }
    if let Some([tip, end]) = line {
        canvas.lead(tip, end, line_of);
    }
    canvas.text_middle(middle, false, text);
}

/// Whether a height that somebody put there is in metres while the plan says nothing of a unit.
pub(super) fn has_metres(edits: &Edits<'_>) -> bool {
    edits.writing.unit.is_none()
        && edits.own.iter().any(|own| match &own.content {
            OwnContent::Level(level) => level.text.writing.unit.is_none(),
            _ => false,
        })
}
