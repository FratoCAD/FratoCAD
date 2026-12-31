//! The sheet of one part as a plan that is kept. How it is drawn is the matter of [`SeenPart`]; what somebody catches and
//! puts on it goes by views of the same part where it stands in the building.

use std::sync::Arc;

use frato_geom::{DVec3, Frame};

use super::block::Block;
use super::input::{Dimensions, Direction, PlanInput, PlanPart, PlanView};
use super::own::{self, Hatching, OfSheet, Own, OwnContent};
use super::{Edits, SeenPlan, frames};
use crate::canvas::Canvas;
use crate::error::Result;
use crate::layout::{Named, SheetSettings};
use crate::part::{PartArrangement, SeenPart};
use crate::row::{Blank, PartRow};
use crate::sheet::Sheet;
use crate::things::{SheetView, ThingKind};
use crate::title_data::TitleField;
use crate::view::Side;

impl PlanInput {
    /// The sheet of one part. `part` is that part in the building; its frame and its blank are those of the row. The
    /// texts of the sheet come from the row alone.
    pub fn of_part(row: Arc<PartRow>, part: PlanPart) -> Self {
        let frame = part.frame;
        let sides: [(Side, &str); 4] = if matches!(row.blank, Blank::Panel { .. }) {
            [
                (Side::Top, "face"),
                (Side::Bottom, "reverse"),
                (Side::Front, "edge"),
                (Side::Back, "far-edge"),
            ]
        } else {
            [
                (Side::Front, "side-1"),
                (Side::Top, "side-2"),
                (Side::Back, "side-3"),
                (Side::Bottom, "side-4"),
            ]
        };
        let ends = [(Side::Left, "end-start"), (Side::Right, "end-end")];
        let views = sides.into_iter().chain(ends).map(|(side, key)| {
            let viewer = side.viewer();
            PlanView {
                id: key.to_owned(),
                name: key.to_owned(),
                hidden: true,
                numbers: false,
                dimensions: Dimensions::None,
                ..PlanView::new(Direction::Free {
                    toward: frame.vector_to_world(viewer.toward),
                    up: frame.vector_to_world(viewer.up),
                })
            }
        });
        Self {
            number: row.part_number.clone(),
            name: row.name.clone(),
            comment: row.comment.clone(),
            parts: vec![part],
            views: views.collect(),
            without_list: true,
            part: Some(row),
            ..Self::default()
        }
    }
}

/// A view of a row, turned to where its part stands.
fn in_world(view: &mut SheetView, frame: &Frame) {
    view.origin = frame.point_to_world(view.origin);
    view.right = frame.vector_to_world(view.right);
    view.up = frame.vector_to_world(view.up);
}

/// The sheet of a part that belongs to a plan.
#[derive(Clone, Copy)]
pub(super) struct OfPart<'a> {
    seen: &'a SeenPlan,
    part: &'a SeenPart,
    frame: &'a Frame,
}

impl SeenPlan {
    pub(super) fn of_part(&self) -> Option<OfPart<'_>> {
        let part = self.part.as_deref()?;
        let frame = &self.input.parts.first()?.frame;
        Some(OfPart {
            seen: self,
            part,
            frame,
        })
    }
}

impl OfPart<'_> {
    pub(super) fn stands(&self) -> Vec<SheetView> {
        let mut views = self.part.stands();
        for view in &mut views {
            in_world(view, self.frame);
        }
        views
    }

    fn turned(&self, mut sheet: Sheet) -> Sheet {
        let begins = DVec3::X * self.part.begins();
        for view in &mut sheet.views {
            view.origin -= begins;
            in_world(view, self.frame);
        }
        sheet
    }

    pub(super) fn on(&self, settings: &SheetSettings) -> Result<Sheet> {
        Ok(self.turned(self.part.sheet(settings)?))
    }

    pub(super) fn at_scale(&self, settings: &SheetSettings, scale: f64) -> Result<Sheet> {
        Ok(self.turned(self.part.at_scale(settings, scale)?))
    }

    pub(super) fn arranged(
        &self,
        settings: &SheetSettings,
        arrangement: &PartArrangement,
        edits: &Edits<'_>,
    ) -> Result<Sheet> {
        let put = PutThere {
            seen: self.seen,
            frame: self.frame,
            edits,
        };
        let changes = edits.changes;
        let sheet = (self.part).arranged_with(settings, arrangement, changes, Some(&put))?;
        Ok(self.turned(sheet))
    }
}

/// What somebody put on the sheet of a part.
pub(crate) struct PutThere<'a> {
    seen: &'a SeenPlan,
    frame: &'a Frame,
    edits: &'a Edits<'a>,
}

impl PutThere<'_> {
    /// The farthest place along the part that a dimension on one of these sides measures.
    pub(crate) fn reach(&self, sides: &[Named]) -> Option<f64> {
        let on_side = |own: &&Own| sides.iter().any(|side| side.key == own.view);
        let points = self.edits.own.iter().filter(on_side);
        let points = points.flat_map(|own| match &own.content {
            OwnContent::Dimension(own) => own.points.as_slice(),
            _ => &[],
        });
        let along = points.map(|point| self.frame.point_to_local(point.at).x);
        along.reduce(f64::max)
    }

    /// Draws it into the views that the canvas has. The hatching that comes back is drawn when the sheet is finished.
    pub(crate) fn draw(
        &self,
        canvas: &mut Canvas<'_>,
        settings: &SheetSettings,
        field: &dyn Fn(&TitleField) -> Option<String>,
    ) -> Vec<Hatching> {
        if self.edits.own.is_empty() {
            return Vec::new();
        }
        let mut frames = frames(&self.seen.input, &self.seen.looks);
        for frame in &mut frames {
            frame.parts = &self.seen.parts;
            frame.writing = self.edits.writing;
        }
        let things = canvas.sheet.things.iter().enumerate();
        let things: Vec<(usize, &str)> = things
            .filter(|(_, thing)| thing.kind == ThingKind::View)
            .map(|(at, thing)| (at, thing.key.as_str()))
            .collect();
        let views = canvas.sheet.views.iter().filter_map(|view| {
            let frame = frames.iter().find(|frame| frame.key == view.key)?;
            let mut own = view.clone();
            in_world(&mut own, self.frame);
            let look = (view.scale, false);
            let block = Block::new(frame, look, settings.language, canvas.faces).seen_as(own);
            let thing = things.iter().find(|(_, key)| *key == view.key);
            let thing = thing.and_then(|(at, _)| u32::try_from(*at).ok());
            Some((block, view.low, thing))
        });
        let views: Vec<(Block<'_>, _, _)> = views.collect();
        let views: Vec<_> = views
            .iter()
            .map(|(block, at, view)| (block, *at, *view))
            .collect();
        // Its values may stand wherever there is paper, and beside it where a view does.
        let (area, frame) = (canvas.area(), settings.frame());
        canvas.keep_inside(area.0.min(frame.0), area.1.max(frame.1));
        let of_sheet = OfSheet {
            language: settings.language,
            zoom: 1.0,
            scale: canvas.sheet.scale,
            field,
        };
        let hatching = own::draw(canvas, &views, self.edits.own, &of_sheet);
        canvas.keep_inside(area.0, area.1);
        hatching
    }
}
