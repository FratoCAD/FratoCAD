//! The strip beside the title block: the ends that are not square and a small picture of the part.

use frato_geom::{DVec2, DVec3, Mesh};

use crate::body::Body;
use crate::canvas::Canvas;
use crate::chain::{Chain, Edge, Item};
use crate::error::Result;
use crate::hidden::{Budget, Stroke, Surface, Viewer};
use crate::layout::{SCALES, draw_note, kind_of, longer};
use crate::length::LengthMap;
use crate::part::{End, How, PICTURE, PartArrangement, Seen};
use crate::row::PartRow;
use crate::sheet::{Language, LineKind};
use crate::things::{Beside, Moves, Named, SheetView, ThingKind};
use crate::view::{ONE_VALUE, Side, View};
use crate::words::{Faces, number};

const CAPTION: f64 = 4.0;
/// From the bottom of the caption's room to its base line.
const CAPTION_UP: f64 = CAPTION - 2.6;
/// Between the view of an end and its caption.
const OVER_END: f64 = 1.5;
const SMALLEST_PICTURE: f64 = 34.0;
/// Height of the numbers of the sides in the view of an end.
const SIDE: f64 = 1.8;
/// How far the numbers under the view of an end may stand out on both sides: a narrow timber has less room for
/// them than it has places.
const BESIDE: [f64; 2] = [3.0, 8.0];
/// Between two views in the strip.
const APART: f64 = 5.0;

/// Draws the ends and the picture between two corners. Views that somebody arranged stand where they were put.
pub(crate) fn draw(
    canvas: &mut Canvas<'_>,
    (row, seen): (&PartRow, &Seen),
    (low, high): (DVec2, DVec2),
    how: How<'_>,
) -> Result<()> {
    if let Some(own) = how.kept() {
        return draw_kept(canvas, (row, seen), own);
    }
    let faces = canvas.faces;
    let main_scale = canvas.sheet.scale;
    // The scale of the sides first, then the larger ones, then the smaller ones.
    let larger = SCALES.into_iter().rev().filter(|scale| *scale < main_scale);
    let smaller = SCALES.into_iter().filter(|scale| *scale > main_scale);
    let scales: Vec<f64> = [main_scale]
        .into_iter()
        .chain(larger)
        .chain(smaller)
        .collect();
    let plan = |room: f64, is_whole: bool| {
        let tries = scales
            .iter()
            .flat_map(|scale| BESIDE.map(|over| (*scale, over)));
        tries.into_iter().find_map(|(scale, over)| {
            let planned: Vec<EndView<'_>> = seen
                .ends
                .iter()
                .map(|end| EndView::plan(end, scale, over, seen.language, faces))
                .collect::<Option<_>>()?;
            let width: f64 = planned.iter().map(|end| end.size.x + APART).sum();
            let tall = planned.iter().map(|end| end.size.y).fold(0.0, f64::max);
            let fits = width <= room && tall <= high.y - low.y - CAPTION;
            let all_said = planned.iter().all(|end| end.omitted() == 0);
            (fits && (all_said || !is_whole)).then_some(planned)
        })
    };
    let mut x = low.x + 1.5;
    // The picture gives way if the ends need the room. Dimensions are only left out if nothing else helps.
    let rooms = [high.x - x - SMALLEST_PICTURE, high.x - x];
    let mut ways = [true, false]
        .into_iter()
        .flat_map(|is_whole| rooms.map(|room| (room, is_whole)));
    let planned = ways.find_map(|(room, is_whole)| plan(room, is_whole));
    if let Some(planned) = planned {
        for end in &planned {
            let caption = DVec2::new(x, high.y - CAPTION + CAPTION_UP);
            let width = end.draw(
                canvas,
                end.low(DVec2::new(x, high.y - CAPTION)),
                caption,
                seen,
            );
            x += (end.size.x + APART).max(width + 4.0);
        }
    } else {
        canvas.sheet.omitted += seen.ends.len();
    }
    if high.x - x >= SMALLEST_PICTURE {
        let area = (DVec2::new(x, low.y + 1.0), high - DVec2::new(1.0, CAPTION));
        draw_picture(canvas, seen.picture(row)?, area, seen.words.picture);
    }
    Ok(())
}

/// The same for views that keep their places and scales.
fn draw_kept(
    canvas: &mut Canvas<'_>,
    (row, seen): (&PartRow, &Seen),
    own: &PartArrangement,
) -> Result<()> {
    let faces = canvas.faces;
    let ends = seen.ends.iter();
    let ends = ends.filter_map(|end| Some((end, own.sheet.view(end.key)?)));
    let ends: Vec<_> = ends.collect();
    let plan = |over: f64| {
        let planned = ends.iter().map(|(end, place)| {
            let scale = place.scale.unwrap_or(own.sheet.scale);
            EndView::plan(end, scale, over, seen.language, faces)
        });
        planned.collect::<Option<Vec<_>>>()
    };
    let is_whole = |planned: &Vec<EndView<'_>>| planned.iter().all(|end| end.omitted() == 0);
    let planned = BESIDE.into_iter().filter_map(plan).find(is_whole);
    let planned = planned.or_else(|| BESIDE.into_iter().find_map(plan));
    if let Some(planned) = planned {
        for (end, (_, place)) in planned.iter().zip(&ends) {
            let caption = DVec2::new(
                place.at.x - end.over,
                place.at.y + end.extent().y + OVER_END + CAPTION_UP,
            );
            end.draw(canvas, place.at, caption, seen);
        }
    } else {
        canvas.sheet.omitted += ends.len();
    }
    if let Some(place) = own.sheet.view(PICTURE) {
        let area = (place.at, place.at + own.picture);
        draw_picture(canvas, seen.picture(row)?, area, seen.words.picture);
    }
    Ok(())
}

fn draw_caption(canvas: &mut Canvas<'_>, at: DVec2, text: &str) {
    canvas.begin(ThingKind::Name, Moves::Freely, Named::plain("name"));
    canvas.text(at, false, 1.8, false, text);
}

/// A view of an end with the width under it and the height beside it, both from the reference
/// corner at front and bottom.
struct EndView<'a> {
    end: &'a End,
    view: &'a View,
    scale: f64,
    /// Room to the left of the view.
    over: f64,
    size: DVec2,
    below: Chain,
    beside: Chain,
}

impl<'a> EndView<'a> {
    fn plan(
        end: &'a End,
        scale: f64,
        over: f64,
        language: Language,
        faces: &Faces,
    ) -> Option<Self> {
        let view = &end.view;
        let extent = (view.high - view.low) / scale;
        // The front is on the right when one looks at the left end.
        let front = if view.side == Side::Left {
            view.high.x
        } else {
            view.low.x
        };
        let with_ends = |mut places: Vec<DVec2>, value: fn(&DVec2) -> f64| {
            for end in [view.low, view.high] {
                if places
                    .iter()
                    .all(|p| (value(p) - value(&end)).abs() >= ONE_VALUE)
                {
                    places.push(end);
                }
            }
            places.sort_by(|a, b| value(a).total_cmp(&value(b)));
            places
        };
        let across = with_ends(view.values_right(view.low.y), |p| p.x)
            .into_iter()
            .map(|p| Item {
                along: (p.x - view.low.x) / scale,
                inset: (p.y - view.low.y) / scale,
                text: number((p.x - front).abs(), 1, language),
                name: Named::default(),
            })
            .collect();
        let up = with_ends(view.values_up(view.high.x), |p| p.y)
            .into_iter()
            .map(|p| Item {
                along: (p.y - view.low.y) / scale,
                inset: (view.high.x - p.x) / scale,
                text: number(p.y - view.low.y, 1, language),
                name: Named::default(),
            })
            .collect();
        let origin = Some((front - view.low.x) / scale);
        let below = Chain::plan(Edge::Below, across, origin, (-over, extent.x + over), faces)?;
        let beside = Chain::plan(Edge::Right, up, Some(0.0), (-3.0, extent.y + 3.0), faces)?;
        let size = extent + DVec2::new(beside.depth.max(over) + over, below.depth + OVER_END);
        let below = below.named(|at| view.names[0].at(at, |x| (x - view.low.x) / scale));
        let beside = beside.named(|at| view.names[1].at(at, |y| (y - view.low.y) / scale));
        Some(Self {
            end,
            view,
            scale,
            over,
            size,
            below,
            beside,
        })
    }

    /// How many dimensions found no room.
    fn omitted(&self) -> usize {
        self.below.omitted + self.beside.omitted
    }

    fn extent(&self) -> DVec2 {
        (self.view.high - self.view.low) / self.scale
    }

    /// The lower left corner of the view, if everything around it begins at this upper left corner.
    fn low(&self, at: DVec2) -> DVec2 {
        DVec2::new(at.x + self.over, at.y - OVER_END - self.extent().y)
    }

    /// Returns the width of its name.
    fn draw(&self, canvas: &mut Canvas<'_>, low: DVec2, caption: DVec2, seen: &Seen) -> f64 {
        let extent = self.extent();
        let mut text = self.end.name.to_owned();
        if self.scale != canvas.sheet.scale {
            text = format!("{text} 1:{}", number(self.scale, 1, seen.language));
        }
        let viewer = self.view.side.viewer();
        canvas.begin_view(SheetView {
            key: self.end.key.to_owned(),
            name: self.end.name.to_owned(),
            scale: self.scale,
            low,
            high: low + extent,
            origin: viewer.right * self.view.low.x + viewer.up * self.view.low.y,
            right: viewer.right,
            up: viewer.up,
            is_bare: false,
            pieces: Vec::new(),
        });
        draw_caption(canvas, caption, &text);
        canvas.begin(ThingKind::Part, Moves::Not, Named::plain("part"));
        let on_paper = |p: &DVec2| low + (*p - self.view.low) / self.scale;
        for stroke in &self.view.strokes {
            canvas.line(
                kind_of(stroke),
                stroke.points.iter().map(on_paper).collect(),
            );
        }
        for centre in &self.view.centres {
            let line = centre.iter().map(on_paper).collect();
            canvas.line(LineKind::Centre, longer(line));
        }
        let below = ThingKind::Chain(Beside::Below);
        canvas.begin(below, Moves::Up, Named::plain("chain/below"));
        canvas.chain(&self.below.clone().moved(low.x), low.y);
        let beside = ThingKind::Chain(Beside::Right);
        canvas.begin(beside, Moves::Right, Named::plain("chain/right"));
        canvas.chain(&self.beside.clone().moved(low.y), low.x + extent.x);
        for note in &self.view.notes {
            if !draw_note(
                canvas,
                note,
                (&note.text, f64::MAX),
                note.at.map(|at| on_paper(&at)),
                self.scale,
            ) {
                canvas.sheet.omitted += 1;
            }
        }
        // The numbers of the four sides, where they stand free.
        canvas.begin(ThingKind::Letter, Moves::Not, Named::plain("sides"));
        let front = if self.view.side == Side::Left {
            1.0
        } else {
            -1.0
        };
        let middle = low + extent / 2.0;
        for (number, side) in [
            ("1", DVec2::new(front, 0.0)),
            ("2", DVec2::Y),
            ("3", DVec2::new(-front, 0.0)),
            ("4", DVec2::NEG_Y),
        ] {
            let half = DVec2::new(canvas.faces.width(number, SIDE, true), SIDE) / 2.0;
            let at = middle + side * (extent / 2.0 - half - 1.2);
            if canvas.cost(at, half) == Some(0.0) {
                canvas.text(at - half, false, SIDE, true, number);
            }
        }
        canvas.draw_view(None);
        canvas.faces.width(&text, 1.8, false)
    }
}

/// Which way one looks at the part in the small picture: from the front, the left end and above.
pub(crate) fn picture_viewer() -> Viewer {
    let right = DVec3::new(1.0, -1.0, 0.0).normalize();
    let toward = DVec3::new(-1.0, -1.0, 1.0).normalize();
    Viewer::new(right, toward.cross(right))
}

/// What is seen in the small picture. Long stretches without cuts are drawn shorter.
pub(crate) fn picture(body: &Body, mesh: &Mesh, budget: &mut Budget) -> Result<Vec<Stroke>> {
    let ends = (body.low.x, body.high.x);
    let extent = body.high - body.low;
    let across = extent.y.max(extent.z);
    let map = LengthMap::fit(ends, &body.plain, 5.0 * across, 1.0, 0.8 * across, 0.0)
        .unwrap_or_else(|| LengthMap::whole(ends.0, ends.1, 0.0, 1.0));
    let mesh = map.squeeze(mesh);
    let mut strokes = Surface::new(&mesh, picture_viewer()).strokes(&mesh, budget)?;
    strokes.retain(|stroke| !stroke.hidden);
    Ok(strokes)
}

/// Draws the small picture as large as the place allows.
fn draw_picture(
    canvas: &mut Canvas<'_>,
    strokes: &[Stroke],
    (low, high): (DVec2, DVec2),
    name: &str,
) {
    let points = || strokes.iter().flat_map(|stroke| &stroke.points);
    let from = points().fold(DVec2::MAX, |a, b| a.min(*b));
    let to = points().fold(DVec2::MIN, |a, b| a.max(*b));
    let size = (to - from).max(DVec2::splat(1e-3));
    let zoom = ((high - low) / size).min_element();
    let start = low + ((high - low) - size * zoom) / 2.0;
    let viewer = picture_viewer();
    let corner = from - (start - low) / zoom.max(1e-9);
    canvas.begin_view(SheetView {
        key: PICTURE.to_owned(),
        name: name.to_owned(),
        scale: 1.0 / zoom.max(1e-9),
        low,
        high,
        origin: viewer.right * corner.x + viewer.up * corner.y,
        right: viewer.right,
        up: viewer.up,
        is_bare: false,
        pieces: Vec::new(),
    });
    draw_caption(canvas, DVec2::new(low.x, high.y + CAPTION_UP), name);
    canvas.begin(ThingKind::Part, Moves::Not, Named::plain("part"));
    for stroke in strokes {
        let on_paper = |p: &DVec2| start + (*p - from) * zoom;
        canvas.line(
            LineKind::Visible,
            stroke.points.iter().map(on_paper).collect(),
        );
    }
    canvas.draw_view(None);
}
