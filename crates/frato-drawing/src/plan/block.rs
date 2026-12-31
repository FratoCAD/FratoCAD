//! One view on the paper: its lines, its dimensions, the building grid and the places of sections.

use std::collections::BTreeSet;

use frato_geom::DVec2;

use super::bores::{self, Bored};
use super::clip;
use super::drawn::{self, FAR, led};
use super::fasteners;
use super::filling::Face;
use super::input::{HeightMark, InnerChain, Marks, PlanInput, PlanView};
use super::own::{Writing, north_arrow};
use super::picture::{Picture, Place, Placed};
use super::section::Strip;
use super::traces;
use crate::canvas::{Canvas, MARGIN, arc, circle, length};
use crate::chain::{Chain, Edge, FIGURE, GAP, Item, Span};
use crate::error::Result;
use crate::figures::Figures;
use crate::hidden::{Budget, span_in};
use crate::layout::only_ends;
use crate::sheet::{Language, LineKind, NoRoom};
use crate::things::{
    Beside, Moves, Named, SheetView, ThingKind, nearest_by_walls, part_key, tidy, tidy_key,
};
use crate::words::{Faces, number};

/// The name over a view and its room.
const NAME: f64 = 3.0;
const HEAD: f64 = 7.0;
/// Half the room of the arrow to the north, in which it can point anywhere.
const NORTH: f64 = 7.0;
/// Room for the letters of a section beside the view.
const BAND: f64 = 6.5;
/// Room for one dimension over the full width or height, and from the view to its line.
const OVERALL: f64 = 8.0;
const OVERALL_LINE: f64 = 4.2;
/// Radius of a circle with the name of a grid line.
const BUBBLE: f64 = 3.2;
/// From one row of the grid to the next.
const GRID_ROW: f64 = 7.0;
/// From the dimensions of the grid to the middle of the first row of circles.
const GRID_LEAD: f64 = 7.4;
/// The room between the view and the axis row at its right, in which the values of that row stand.
const GRID_BESIDE: f64 = 1.5;
/// The value of an end is left out if another one stands this close; the overall dimension has it.
const CLOSE: f64 = 4.0;
/// Lengths in mm that differ by less are the same, whatever way the parts lie.
const ROUNDING: f64 = 1e-3;
/// Bounds the lines of a sheet with the hatching.
const MOST_STROKES: usize = 300_000;
/// Lines to a dimension reach this far into the view. Farther ones would only cross other parts.
const LONGEST_REACH: f64 = 14.0;

/// From the view to the dimension line of a chain of lengths, and the room such a chain takes.
const SEGMENT_LINE: f64 = 5.0;
const SEGMENT_DEPTH: f64 = 8.0;
/// So far the line of the ground goes beyond the view on the paper.
const GROUND: f64 = 5.0;
/// What stands out of the face of a wall by less than this on the paper is left out.
const STANDS_OUT: f64 = 1.0;
/// The bend of the line to a height, the height of its triangle, and from one height to the next.
pub(super) const HEIGHT_BEND: f64 = 3.5;
pub(super) const TRIANGLE: f64 = 1.8;
const HEIGHT_ROW: f64 = FIGURE + 1.5;
/// A value that a line leads to keeps this far from all other lines.
const ALONE: f64 = 1.6;
/// Most dimension lines on one side.
const MOST_ROWS: usize = 6;
/// At least this many equal lengths in a row are one value.
const SEGMENT_RUN: usize = 3;

/// The places of the chains of lengths around a view, in the units of the picture.
#[derive(Debug, Default)]
struct Chains {
    below: Vec<f64>,
    above: Vec<f64>,
    beside: Vec<f64>,
    /// Behind each of them.
    further: [Vec<f64>; 3],
    /// Whether the first line has the places of [`Marks::further`], because there is no other one, or such by
    /// [`Marks::is_further`].
    is_loose: [bool; 3],
}

/// The keys of the three lines, and those of [`Marks::further`], wherever they are drawn.
const FIRST: [&str; 3] = ["length/below", "length/above", "length/left"];
const LOOSE: [&str; 3] = [
    "length/below-loose",
    "length/above-loose",
    "length/left-loose",
];

impl Chains {
    /// Puts the further places in lines behind the first ones, or in their place where there are none. `ends` are those
    /// of the view, to the right and up. The answer is on which sides there are any that the first ones do not have. With
    /// `is_bare` nothing is put anywhere.
    fn put_behind(
        &mut self,
        further: &[Vec<f64>; 3],
        ends: [(f64, f64); 2],
        is_bare: bool,
    ) -> [bool; 3] {
        let mut has_more = [false; 3];
        let first = [&mut self.below, &mut self.above, &mut self.beside];
        let sides = first.into_iter().zip(further).zip(&mut self.further);
        let sides = sides.zip(self.is_loose.iter_mut().zip(&mut has_more));
        for ((((first, own), behind), (is_loose, has_more)), ends) in
            sides.zip([ends[0], ends[0], ends[1]])
        {
            let is_there = |at: &f64| first.iter().any(|known| (known - at).abs() < 0.5);
            *has_more = !own.iter().all(is_there);
            if is_bare || !*has_more {
                continue;
            }
            let own = chain_places(own, true, ends);
            if first.is_empty() {
                *is_loose = true;
                *first = own;
            } else {
                *behind = own;
            }
        }
        has_more
    }

    /// What the lines are called that lie next to the view.
    fn first_keys(&self) -> [&'static str; 3] {
        let mut keys = FIRST;
        for ((key, loose), is_loose) in keys.iter_mut().zip(LOOSE).zip(self.is_loose) {
            if is_loose {
                *key = loose;
            }
        }
        keys
    }

    /// The room of the lines below, above or at the left.
    fn depth(&self, side: usize) -> f64 {
        let first = [&self.below, &self.above, &self.beside];
        let lines = [first.get(side).copied(), self.further.get(side)];
        let lines = lines.into_iter().flatten();
        lines
            .filter(|places| !places.is_empty())
            .fold(0.0, |depth, _| depth + SEGMENT_DEPTH)
    }
}

/// One dimension line with the lengths between its places.
struct Lengths<'a> {
    places: &'a [f64],
    is_upright: bool,
    /// Where it lies, square to its direction.
    line: f64,
    /// Where the short lines to its places begin.
    edge: f64,
    beside: Beside,
    /// What it is called among the things of the view.
    name: Named,
    /// What the caller says of its lengths.
    own: Option<&'a InnerChain>,
}

/// What a length of a chain is called by what the caller says that it measures: several together by all of them, and a
/// piece of one, where somebody measures one more place, by the end that it has in common with it.
fn length_key(chain: &InnerChain, [from, to]: [f64; 2]) -> Option<String> {
    let find = |at: f64| chain.places.iter().position(|own| (own - at).abs() < 0.5);
    let name = |at: usize| chain.lengths.get(at).filter(|own| !own.is_empty());
    match (find(from), find(to)) {
        (Some(from), Some(to)) => {
            let own: Option<Vec<&str>> = (from..to).map(|at| Some(name(at)?.as_str())).collect();
            own.filter(|own| !own.is_empty()).map(|own| own.join("+"))
        }
        (Some(from), None) => Some(format!("{}-low", name(from)?)),
        (None, Some(to)) => Some(format!("{}-high", name(to.checked_sub(1)?)?)),
        (None, None) => None,
    }
}

/// In which way a dimension line can be moved: square to itself.
fn square_to(is_upright: bool) -> Moves {
    if is_upright { Moves::Right } else { Moves::Up }
}

/// The values of a chain of lengths: from, to and text. Three or more equal lengths in a row are
/// one value over the whole run.
pub(super) fn segments(
    places: &[f64],
    write: impl Fn(f64, usize) -> String,
    writing: Writing,
) -> Vec<(f64, f64, String, String)> {
    let mut found = Vec::new();
    let mut at = 0;
    while let (Some(&from), Some(&next)) = (places.get(at), places.get(at + 1)) {
        let step = next - from;
        let by_itself = write(step, 1);
        let mut last = at + 1;
        while let (Some(&a), Some(&b)) = (places.get(last), places.get(last + 1)) {
            // Rounded, 622.49 and 622.51 are 620 and 625.
            if ((b - a) - step).abs() >= 0.06 || write(b - a, 1) != by_itself {
                break;
            }
            last += 1;
        }
        let count = last - at;
        let to = places.get(last).copied().unwrap_or(next);
        if count >= SEGMENT_RUN {
            let short = format!("{count} × {}", write(step, 2));
            // Rounded lengths may give another sum than the rounded whole.
            let text = if writing.adds_up(step, count, to - from) {
                format!("{short} = {}", write(to - from, 2))
            } else {
                short.clone()
            };
            found.push((from, to, text, short));
            at = last;
        } else {
            found.push((from, next, by_itself.clone(), by_itself));
            at += 1;
        }
    }
    found
}

/// The places sorted, without doubles, and with the ends of the view if wanted. Fewer than two
/// places make no chain.
fn chain_places(values: &[f64], edges: bool, ends: (f64, f64)) -> Vec<f64> {
    if values.is_empty() {
        return Vec::new();
    }
    let mut all: Vec<f64> = values
        .iter()
        .copied()
        .filter(|at| at.is_finite() && *at >= ends.0 - 0.5 && *at <= ends.1 + 0.5)
        .collect();
    if edges {
        all.extend([ends.0, ends.1]);
    }
    all.sort_by(f64::total_cmp);
    all.dedup_by(|a, b| (*a - *b).abs() < 0.5);
    if all.len() < 2 { Vec::new() } else { all }
}

/// What was changed by hand on the places of a dimension line of the program.
pub(crate) struct Edit {
    /// The keys of the line within its view: that which it had, and the further ones.
    pub(crate) keys: Vec<String>,
    /// Places in the picture.
    pub(crate) add: Vec<DVec2>,
    pub(crate) drop: Vec<DVec2>,
}

impl Edit {
    /// The places in order, with those that were added and without those that were taken out.
    fn apply(&self, places: &mut Vec<f64>, is_upright: bool) {
        let along = |at: &DVec2| if is_upright { at.y } else { at.x };
        for own in self.add.iter().map(along) {
            if places.iter().all(|at| (at - own).abs() >= 0.5) {
                places.push(own);
            }
        }
        for own in self.drop.iter().map(along) {
            let near = places.iter().enumerate();
            let near = near.map(|(index, at)| ((at - own).abs(), index));
            let near = near.min_by(|a, b| a.0.total_cmp(&b.0));
            if let Some((_, index)) = near.filter(|near| near.0 < 1.0) {
                places.remove(index);
            }
        }
        places.sort_by(f64::total_cmp);
    }
}

/// The place of a section in another view.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Trace {
    /// The view that is cut there, or its letter if that is on another sheet.
    pub(crate) key: String,
    pub(crate) letter: String,
    /// A point of the cut and the direction one looks, in the picture.
    pub(crate) at: DVec2,
    pub(crate) look: DVec2,
}

/// A line of the building grid in a view.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct GridMark {
    pub(crate) name: String,
    pub(crate) at: f64,
    /// Which row its circle stands in, so that neighbours do not touch.
    row: usize,
}

/// What stands around a view, apart from its scale.
pub(crate) struct Frame<'a> {
    pub(crate) view: &'a PlanView,
    /// The key of the view on its sheet.
    pub(crate) key: String,
    pub(crate) picture: &'a Picture,
    pub(super) fixings: &'a [super::fixings::Visible],
    pub(crate) name: String,
    pub(crate) overall: bool,
    /// Places at equal distances become one value.
    pub(crate) equal_runs: bool,
    /// Places the caller chose for the dimensions.
    pub(crate) marks: Option<Marks>,
    pub(crate) traces: Vec<Trace>,
    /// Upright and level lines of the grid.
    pub(crate) grid: [Vec<(String, f64)>; 2],
    /// The height that counts as zero.
    pub(crate) zero: Option<f64>,
    pub(crate) figures: Figures,
    pub(crate) solid_timber: bool,
    /// The view is drawn so much larger than it comes on the paper.
    pub(crate) zoom: f64,
    /// Its name and the letters of sections are as high as the values.
    pub(crate) plain_letters: bool,
    pub(crate) heights: &'a [HeightMark],
    pub(crate) ground: Option<f64>,
    /// From where to where in the picture the line of the ground is left out.
    pub(crate) dug: Vec<[DVec2; 2]>,
    /// Faces of walls in the picture, from the foot to the top, and the way out of each.
    pub(crate) faces: Vec<([DVec2; 2], DVec2)>,
    /// The way to the north in the picture.
    pub(crate) north: Option<DVec2>,
    /// The plan that the view is from.
    pub(crate) input: &'a PlanInput,
    /// The finished parts of that, for the texts that somebody wrote.
    pub(crate) parts: &'a [Placed],
    /// Its letter if it is a section.
    pub(crate) letter: Option<String>,
    /// Its own scale, if it does not go by that of the sheet.
    pub(crate) scale: Option<f64>,
    /// How lengths are written where the plan says so.
    pub(crate) writing: Writing,
    pub(crate) edits: Vec<Edit>,
}

impl Frame<'_> {
    /// Whether it has lines of dimensions that are left out where they would cost scale.
    pub(crate) fn has_further(&self) -> bool {
        let marks = self.marks.as_ref();
        marks.is_some_and(|marks| marks.further.iter().any(|places| !places.is_empty()))
    }

    /// How it writes a length, with so many decimals of a millimetre at most.
    pub(super) fn writer(&self, language: Language) -> impl Fn(f64, usize) -> String + use<> {
        let (figures, writing) = (self.figures, self.writing);
        move |value, places| writing.length(value, places, figures, language)
    }

    /// Changes the places of a dimension line as somebody wanted it. One that is left without places has the ends of the
    /// view beside those that were added.
    fn edit(&self, name: &Named, is_upright: bool, places: &mut Vec<f64>) -> bool {
        let mut own = self.edits.iter().filter(|edit| {
            let mut keys = std::iter::once(&name.key).chain(&name.also);
            keys.any(|key| edit.keys.contains(key))
        });
        let exact = self.edits.iter();
        let mut exact = exact.filter(|edit| edit.keys.first() == Some(&name.key));
        let Some(edit) = exact.next_back().or_else(|| own.next()) else {
            return false;
        };
        // The ends of a piece are no places.
        if places.is_empty() && !edit.add.is_empty() && self.view.clip.is_none() {
            let (low, high) = self.picture.measured(is_upright);
            places.extend([low, high]);
        }
        if !places.is_empty() || !edit.add.is_empty() {
            edit.apply(places, is_upright);
        }
        true
    }

    /// The room of the rows of dimensions on a side: 0 below, 1 right, 2 above, 3 left.
    fn rows_room(&self, side: usize) -> f64 {
        let marks = self.marks.as_ref();
        let rows = marks.and_then(|marks| marks.rows.get(side));
        #[expect(clippy::cast_precision_loss, reason = "a few rows")]
        let count = rows.map_or(0, Vec::len).min(MOST_ROWS) as f64;
        SEGMENT_DEPTH * count
    }

    /// Where the strokes of a section begin beside a view that lies between these corners: beyond the rows of dimensions,
    /// whose values the letters and arrows would run into. `middle` is a place on the line.
    fn trace_ends(
        &self,
        trace: &Trace,
        middle: DVec2,
        reach: f64,
        (low, high): (DVec2, DVec2),
    ) -> Option<[DVec2; 2]> {
        let reach = trace.look.perp() * reach;
        let (from, to) = (middle - reach, middle + reach);
        let rows = |side: usize| self.rows_room(side) + 1.0;
        let (under, over) = (DVec2::new(rows(3), rows(0)), DVec2::new(rows(1), rows(2)));
        let span = span_in(from, to, low - under, high + over)?;
        Some([from.lerp(to, span.0), from.lerp(to, span.1)])
    }

    /// The height of its name.
    pub(crate) fn name_height(&self) -> f64 {
        if self.plain_letters { FIGURE } else { NAME }
    }
}

/// Half the size of the letter of a section on the paper.
fn letter_half(faces: &Faces, trace: &Trace, height: f64) -> DVec2 {
    DVec2::new(faces.width(&trace.letter, height, true), height) / 2.0
}

/// Where an angle is drawn.
struct Corner {
    tip: DVec2,
    level: DVec2,
    along: DVec2,
    radius: f64,
    /// The middle of the text.
    place: DVec2,
}

impl Corner {
    fn draw(&self, canvas: &mut Canvas<'_>) {
        let (tip, radius) = (self.tip, self.radius);
        let end = tip + self.level * (radius + 2.0);
        canvas.line(LineKind::Dimension, vec![tip, end]);
        turn_between(canvas, tip, [self.level, self.along], radius);
    }
}

/// The arc of an angle with its arrows, if there is room for them.
pub(super) fn turn_between(canvas: &mut Canvas<'_>, tip: DVec2, sides: [DVec2; 2], radius: f64) {
    let [first, second] = sides;
    let from = first.to_angle();
    let turn = first.angle_to(second);
    canvas.line(LineKind::Dimension, arc(tip, radius, from, from + turn));
    if turn.abs() * radius > 5.0 {
        for (way, sense) in [(first, -turn.signum()), (second, turn.signum())] {
            canvas.arrow(tip + way * radius, way.perp() * sense);
        }
    }
}

/// A view at a scale.
pub(crate) struct Block<'a> {
    pub(crate) frame: &'a Frame<'a>,
    pub(crate) scale: f64,
    /// The size of the picture on the paper.
    pub(crate) size: DVec2,
    below: Option<Chain>,
    beside: Option<Chain>,
    /// Chains of lengths, where the caller chose the places.
    lengths: Chains,
    /// All places on the lines of `below` and `beside`, in the picture.
    places: [Vec<f64>; 2],
    /// Room for the letters of sections left and right, and below and above.
    band: DVec2,
    /// How the marks of sections stand that are close to each other, one for each trace.
    trace_marks: Vec<Option<traces::Mark>>,
    grid: [Vec<GridMark>; 2],
    /// From the picture to the edges of the block: left and below, right and above.
    pub(crate) before: DVec2,
    pub(crate) after: DVec2,
    /// Dimensions that found no room.
    omitted: Vec<String>,
    /// The places of [`Marks::further`] are left out, and on which sides that leaves something out.
    is_bare: bool,
    lacks: [bool; 3],
    /// How it stands on the sheet of a part, where breaks may shorten it.
    seen_as: Option<SheetView>,
}

impl<'a> Block<'a> {
    /// The same as a view of the sheet of a part, which draws it itself.
    pub(crate) fn seen_as(self, view: SheetView) -> Self {
        Self {
            size: view.high - view.low,
            seen_as: Some(view),
            ..self
        }
    }

    /// The view as it stands on the sheet if breaks shorten it, and where its origin is in the picture.
    pub(crate) fn broken(&self) -> Option<(&SheetView, DVec2)> {
        let view = self.seen_as.as_ref()?;
        let origin = self.frame.picture.viewer.flat(view.origin);
        (!view.pieces.is_empty()).then_some((view, origin))
    }

    pub(crate) fn new(
        frame: &'a Frame<'a>,
        (scale, is_bare): (f64, bool),
        language: Language,
        faces: &Faces,
    ) -> Self {
        let picture = frame.picture;
        let size = (picture.high - picture.low) / scale;
        let has = |test: fn(DVec2) -> bool| frame.traces.iter().any(|trace| test(trace.look));
        // A section that looks to the side has its letters above and below.
        let mut band = DVec2::new(
            if has(|look| look.y.abs() > 1e-6) {
                BAND
            } else {
                0.0
            },
            if has(|look| look.x.abs() > 1e-6) {
                BAND
            } else {
                0.0
            },
        );
        let half = |trace: &Trace| letter_half(faces, trace, frame.name_height());
        let lines = frame.traces.iter().map(|trace| {
            let middle = (trace.at - picture.low) / scale;
            let reach = 2.0 * size.length() + middle.length() + 100.0;
            Some(traces::Line {
                ends: frame.trace_ends(trace, middle, reach, (DVec2::ZERO, size))?,
                look: trace.look,
                half: half(trace),
            })
        });
        let trace_marks = traces::arranged(&lines.collect::<Vec<_>>());
        for (trace, mark) in frame.traces.iter().zip(&trace_marks) {
            // A letter before its arrow needs no more room than usual.
            if let Some(mark) = mark.filter(|mark| mark.shift.is_some()) {
                let out = trace.look.perp().abs();
                let deep = 2.0 * half(trace).dot(out) + traces::STROKE + mark.lift + 2.0;
                band = band.max(out * deep);
            }
        }
        let mut lengths = Chains::default();
        let mut lacks = [false; 3];
        let mut running: Option<Vec<Place>> = None;
        if let Some(marks) = &frame.marks {
            lengths.is_loose = marks.is_further;
            // The holes stand in the chains of the caller, and one row more would lie on them.
            let bores: &[Bored] = if marks.is_only_above() {
                &[]
            } else {
                &picture.bores
            };
            let with = |own: &[f64], holes: fn(&Bored) -> f64| -> Vec<f64> {
                own.iter().copied().chain(bores.iter().map(holes)).collect()
            };
            lengths.below = chain_places(
                &with(&marks.below, |hole| hole.at.x),
                marks.below_edges || !bores.is_empty(),
                picture.measured(false),
            );
            lengths.above = chain_places(&marks.above, marks.above_edges, picture.measured(false));
            let ends = picture.measured(true);
            let mut further = marks.further.clone();
            let mut lacks_heights = false;
            if marks.beside_running {
                let mut heights = std::mem::take(&mut further[2]);
                if is_bare {
                    let is_there =
                        |at: &f64| marks.beside.iter().any(|known| (known - at).abs() < 0.5);
                    lacks_heights = !heights.iter().all(is_there);
                    heights.clear();
                }
                let at = |value: &f64| Place {
                    at: *value,
                    inset: 0.0,
                    owners: picture.owners_at(true, *value),
                };
                let mut places: Vec<Place> = marks.beside.iter().chain(&heights).map(at).collect();
                places.extend(bores.iter().map(|hole| Place {
                    at: hole.at.y,
                    inset: hole.at.x - hole.radius() - picture.low.x,
                    owners: picture.owners_at(true, hole.at.y),
                }));
                places.sort_by(|a, b| a.at.total_cmp(&b.at));
                places.dedup_by(|a, b| (a.at - b.at).abs() < 0.5);
                running = Some(places);
            } else {
                lengths.beside = chain_places(
                    &with(&marks.beside, |hole| hole.at.y),
                    marks.beside_edges || !bores.is_empty(),
                    ends,
                );
            }
            let ends = [picture.measured(false), ends];
            let has_more = lengths.put_behind(&further, ends, is_bare);
            lacks = has_more.map(|has_more| has_more && is_bare);
            lacks[2] |= lacks_heights;
        }
        let loose = LOOSE.into_iter().zip([false, false, true]);
        for ((key, is_upright), places) in loose.zip(&mut lengths.further) {
            if !places.is_empty() {
                frame.edit(&Named::plain(key), is_upright, places);
            }
        }
        let [below, above, left] = lengths.first_keys();
        for (key, is_upright, places) in [
            (below, false, &mut lengths.below),
            (above, false, &mut lengths.above),
            (left, true, &mut lengths.beside),
        ] {
            // The overall dimension stands right behind the latter two and says the same as one from end to end. Whoever
            // added a place there wants to see it.
            let ends = picture.measured(is_upright);
            let is_whole = matches!(places.as_slice(), [a, b] if (a - ends.0).abs() < 0.5 && (b - ends.1).abs() < 0.5);
            if is_whole && frame.overall && key != below {
                places.clear();
            }
            frame.edit(&Named::plain(key), is_upright, places);
        }
        let mut omitted = Vec::new();
        // Of a piece the values still count from the edge of the whole, and its own edges are no places.
        let base = frame.view.clip.map(|_| picture.whole.0);
        let mut all_places = [Vec::new(), Vec::new()];
        let mut chain = |edge: Edge, places: &[Place], ends: (f64, f64), zero: Option<f64>| {
            let base = base.map(|low| if edge == Edge::Left { low.y } else { low.x });
            let is_in = |at: f64| at >= ends.0 - 1e-6 && at <= ends.1 + 1e-6;
            let (items, spans, measured) = items(
                places,
                (frame, edge == Edge::Left),
                (ends, base),
                zero,
                scale,
                frame.writer(language),
                (
                    match edge {
                        Edge::Below => band.y,
                        _ => band.x,
                    },
                    frame.equal_runs,
                ),
            );
            if items.is_empty() {
                return None;
            }
            let [level, upright] = &mut all_places;
            *(if edge == Edge::Left { upright } else { level }) = measured;
            // Values of a piece may count from a place outside of it. No zero is drawn then, and the sheet says so.
            let reference = zero.or(base).unwrap_or(ends.0);
            let origin = is_in(reference).then_some((reference - ends.0) / scale);
            // Its places count from the end of the timber, and the picture can begin before that with a bolt.
            let before = match edge {
                Edge::Left => ends.0 - picture.low.y,
                _ => ends.0 - picture.low.x,
            } / scale;
            let limits = (-7.0, (ends.1 - ends.0) / scale + 7.0);
            let texts: Vec<String> = items.iter().map(|item| item.text.clone()).collect();
            let chain = Chain::plan(edge, items, origin, limits, faces);
            let chain = chain.map(|c| c.with_spans(spans).moved(before));
            if chain.is_none() {
                omitted.extend(texts);
            }
            chain
        };
        let below = chain(
            Edge::Below,
            &picture.places[0],
            picture.measured(false),
            None,
        );
        let beside = chain(
            Edge::Left,
            running.as_deref().unwrap_or(&picture.places[1]),
            picture.measured(true),
            frame.zero.filter(|_| picture.is_elevation()),
        );
        let grid = [0, 1].map(|way| {
            let lines = if way == 0 {
                &frame.grid[0]
            } else {
                &frame.grid[1]
            };
            rows(lines, scale)
        });
        let grid_room = |marks: &[GridMark]| {
            let rows = marks.iter().map(|mark| mark.row + 1).max();
            #[expect(clippy::cast_precision_loss, reason = "at most two rows")]
            let room = |rows: usize| 2.6 + GRID_LEAD + BUBBLE + GRID_ROW * (rows - 1) as f64;
            rows.map_or(0.0, room)
        };
        let overall = if frame.overall { OVERALL } else { 1.5 };
        let depth = |chain: &Option<Chain>| chain.as_ref().map_or(1.5, |chain| chain.depth);
        // The rows on each side: below, right, above, left.
        let rows = |side: usize| frame.rows_room(side);
        let before = DVec2::new(
            rows(3)
                + band.x
                + depth(&beside)
                + lengths.depth(2)
                + if frame.overall { 6.0 } else { 0.0 },
            band.y + depth(&below) + lengths.depth(0) + rows(0),
        );
        let title = faces.width(&frame.name, frame.name_height(), true) + 14.0;
        let (title, north) = match frame.north {
            Some(_) => (title + 2.0 * NORTH, 2.0 * NORTH - HEAD),
            None => (title, 0.0),
        };
        let right = heights_room(frame.heights, faces)
            + rows(1)
            + band.x
            + grid_room(&grid[1])
            + if grid[1].is_empty() { 0.0 } else { GRID_BESIDE }
            + if below.is_some() { 6.0 } else { 1.5 };
        let after = DVec2::new(
            right.max(title - before.x - size.x),
            rows(2) + band.y + overall + lengths.depth(1) + grid_room(&grid[0]) + HEAD + north,
        );
        Self {
            frame,
            scale,
            size,
            below,
            beside,
            lengths,
            places: all_places,
            band,
            trace_marks,
            grid,
            before,
            after,
            omitted,
            is_bare,
            lacks,
            seen_as: None,
        }
    }

    /// The parts it shows without a place: those that no view has one for, and those whose places it leaves out.
    pub(crate) fn placeless(&self) -> Vec<usize> {
        let mut all: BTreeSet<usize> = self.frame.view.placeless.iter().copied().collect();
        if let Some(marks) = &self.frame.marks {
            let sides = marks.further_parts.iter().zip(self.lacks);
            let sides = sides.filter(|(_, lacks)| *lacks);
            all.extend(sides.flat_map(|(parts, _)| parts));
        }
        let seen = self.frame.picture.seen.iter().map(|seen| seen.index);
        seen.filter(|index| all.contains(index)).collect()
    }

    /// Whether its running values below and at the left count from a place that is not in the piece it shows.
    pub(crate) fn counts_from_outside(&self) -> [bool; 2] {
        let is_piece = self.frame.view.clip.is_some();
        [&self.below, &self.beside].map(|chain| {
            let chain = chain.as_ref().filter(|_| is_piece);
            chain.is_some_and(|chain| !chain.has_origin())
        })
    }

    /// How its paper belongs to the world, with the lower left corner of the picture at `at`.
    pub(crate) fn on_sheet(&self, key: &str, at: DVec2) -> SheetView {
        let picture = self.frame.picture;
        let (low, viewer) = (picture.low, &picture.viewer);
        SheetView {
            key: key.to_owned(),
            name: self.frame.name.clone(),
            scale: self.scale,
            low: at,
            high: at + self.size,
            origin: viewer.right * low.x + viewer.up * low.y,
            right: viewer.right,
            up: viewer.up,
            is_bare: self.is_bare,
            pieces: Vec::new(),
        }
    }

    /// A point of the picture on the paper.
    pub(crate) fn place(&self, at: DVec2, point: DVec2) -> DVec2 {
        if let Some(view) = &self.seen_as {
            return view.on_paper(point - self.frame.picture.viewer.flat(view.origin));
        }
        at + (point - self.frame.picture.low) / self.scale
    }

    /// A place of the paper in the picture.
    pub(crate) fn model(&self, at: DVec2, place: DVec2) -> DVec2 {
        if let Some(view) = &self.seen_as {
            return self.frame.picture.viewer.flat(view.origin) + view.from_paper(place);
        }
        self.frame.picture.low + (place - at) * self.scale
    }

    /// Draws everything but the part numbers and the hatching. `at` is the lower left corner of the
    /// picture.
    pub(crate) fn draw(&self, canvas: &mut Canvas<'_>, at: DVec2, language: Language) {
        let picture = self.frame.picture;
        let on_paper = |point: &DVec2| self.place(at, *point);
        // Nobody sees what is under the ground, but it belongs to the building. A section goes through the ground too.
        let ground = self.frame.ground.filter(|_| picture.cuts.is_empty());
        let ground = ground.map(|ground| self.place(at, DVec2::Y * ground).y);
        for stroke in &picture.strokes {
            let line: Vec<DVec2> = stroke.points.iter().map(on_paper).collect();
            if self.is_speck(at, &line) {
                continue;
            }
            let steel = picture.steel(stroke);
            match steel {
                Some(steel) => canvas.draw_fastener(steel.joint, &steel.joins),
                None => canvas.draw_part(picture.owner(stroke)),
            }
            let is_sign = steel.is_some_and(|steel| steel.is_among_signs);
            let edge = if is_sign {
                LineKind::Visible
            } else {
                LineKind::Edge
            };
            if stroke.hidden {
                canvas.line(LineKind::Hidden, set_off(line));
                continue;
            }
            for (is_below, line) in parted(line, ground) {
                if is_below {
                    canvas.line(LineKind::Hidden, line);
                } else {
                    canvas.line(edge, line);
                }
            }
        }
        let outline = if self.frame.solid_timber {
            LineKind::Layer
        } else {
            LineKind::Cut
        };
        for cut in &picture.cuts {
            let outline = if cut.index.is_none() {
                LineKind::Cut
            } else {
                outline
            };
            match cut.index.and_then(|index| picture.steel_of(index)) {
                Some(steel) => canvas.draw_fastener(steel.joint, &steel.joins),
                None => canvas.draw_part(cut.index.map_or(0, |index| picture.id(index))),
            }
            for line in &cut.lines {
                canvas.line(outline, line.iter().map(on_paper).collect());
            }
        }
        bores::crosses(canvas, self, at);
        fasteners::symbols(canvas, self, at);
        let high = at + self.size;
        drawn::lines(canvas, self, at, &self.frame.view.drawn);
        if let Some(ground) = self.frame.ground {
            canvas.begin(ThingKind::Ground, Moves::Not, Named::plain("ground"));
            let y = self.place(at, DVec2::Y * ground).y;
            let dug = self.frame.dug.iter().map(|ends| {
                let [a, b] = ends.map(|own| self.place(at, own).x);
                (a.min(b), a.max(b))
            });
            let mut dug: Vec<(f64, f64)> = dug.collect();
            dug.sort_by(|a, b| a.0.total_cmp(&b.0));
            let to = high.x + GROUND;
            dug.push((to, to));
            let mut from = at.x - GROUND;
            for (first, last) in dug {
                let first = first.min(to);
                if from < first {
                    let ends = [from, first].map(|x| DVec2::new(x, y));
                    canvas.line(LineKind::Cut, ends.to_vec());
                }
                from = from.max(last);
            }
        }
        self.draw_heights(canvas, at, high);
        self.draw_grid(canvas, at, high, language);
        if let Some(chain) = &self.below {
            let (chain, base) = (chain.clone().moved(at.x), at.y - self.band.y);
            let name = Named::plain("chain/below");
            let own = canvas.begin(ThingKind::Chain(Beside::Below), Moves::Up, name);
            let on_line = |x: &f64| DVec2::new(self.place(at, DVec2::X * *x).x, base - GAP);
            canvas.measured(own, self.places[0].iter().map(on_line).collect());
            canvas.chain(&chain, base);
            reserve_values(canvas, &chain, base);
        }
        if let Some(chain) = &self.beside {
            let (chain, base) = (chain.clone().moved(at.y), at.x - self.band.x);
            let name = Named::plain("chain/left");
            let own = canvas.begin(ThingKind::Chain(Beside::Left), Moves::Right, name);
            let on_line = |y: &f64| DVec2::new(base - GAP, self.place(at, DVec2::Y * *y).y);
            canvas.measured(own, self.places[1].iter().map(on_line).collect());
            canvas.chain(&chain, base);
            reserve_values(canvas, &chain, base);
        }
        for value in &self.omitted {
            canvas.sheet.leave_out(NoRoom::Value(value.clone()));
        }
        let head = DVec2::new(
            at.x - self.before.x + 1.5,
            high.y + self.after.y - NAME - 1.0,
        );
        let height = self.frame.name_height();
        let beside = canvas.faces.width(&self.frame.name, height, true) + 2.5;
        let scale = format!("1:{}", number(self.scale * self.frame.zoom, 1, language));
        let end = beside + canvas.faces.width(&scale, FIGURE, false);
        canvas.begin(ThingKind::Name, Moves::Freely, Named::plain("name"));
        // A dimension line inside can end right under the name, and its value must not stand on that or on the scale.
        canvas.text(head, false, height, true, &self.frame.name);
        canvas.text(head + DVec2::X * beside, false, FIGURE, false, &scale);
        // The outer lines first, so that no value from inside ends up under one.
        if self.frame.overall {
            self.draw_overall(canvas, at, high, language);
        }
        self.draw_lengths(canvas, at, high, language);
        for (trace, mark) in self.frame.traces.iter().zip(&self.trace_marks) {
            self.draw_trace(canvas, (trace, *mark), at, high);
        }
        clip::draw_edges(canvas, self, at);
        clip::draw_rings(canvas, self, at);
        if let Some(north) = self.frame.north {
            canvas.begin(ThingKind::North, Moves::Freely, Named::plain("north"));
            let aside = end + 2.0 + NORTH;
            let middle = DVec2::new(head.x + aside, high.y + self.after.y - NORTH);
            north_arrow(canvas, middle, north, NORTH);
        }
        canvas.draw_as(None);
    }

    /// Whether a line is of something small that hardly stands out of the face of a wall.
    fn is_speck(&self, at: DVec2, line: &[DVec2]) -> bool {
        let mut faces = self.frame.faces.iter();
        faces.any(|([foot, top], out)| {
            let (foot, top) = (self.place(at, *foot), self.place(at, *top));
            let up = (top - foot).normalize_or_zero();
            let along = line.iter().map(|point| (*point - foot).dot(up));
            let (low, high) = along.fold((f64::MAX, f64::MIN), |(low, high), at| {
                (low.min(at), high.max(at))
            });
            let beyond = line.iter().map(|point| (*point - foot).dot(*out));
            let (least, most) = beyond.fold((f64::MAX, f64::MIN), |(least, most), at| {
                (least.min(at), most.max(at))
            });
            let is_there = low > -0.1 && high < foot.distance(top) + 0.1;
            is_there
                && high - low < STANDS_OUT
                && least > -0.1
                && (0.05..STANDS_OUT).contains(&most)
        })
    }

    /// The room of the chain of lengths above the view.
    fn depth_above(&self) -> f64 {
        self.lengths.depth(1)
    }

    /// The room of the chain of lengths at the left edge.
    fn depth_beside(&self) -> f64 {
        self.lengths.depth(2)
    }

    /// The chains of lengths: a dimension line along an edge with a value between each two places.
    /// Equal lengths in a row are one value over their whole run.
    fn draw_lengths(&self, canvas: &mut Canvas<'_>, low: DVec2, high: DVec2, language: Language) {
        let [below, above, left] = self.lengths.first_keys();
        let sides = [
            Lengths {
                places: &self.lengths.below,
                is_upright: false,
                line: low.y - self.band.y - SEGMENT_LINE,
                edge: low.y - 0.7,
                beside: Beside::Below,
                name: Named::plain(below),
                own: None,
            },
            Lengths {
                places: &self.lengths.above,
                is_upright: false,
                line: high.y + self.band.y + SEGMENT_LINE,
                edge: high.y + 0.7,
                beside: Beside::Above,
                name: Named::plain(above),
                own: None,
            },
            Lengths {
                places: &self.lengths.beside,
                is_upright: true,
                line: low.x - self.band.x - SEGMENT_LINE,
                edge: low.x - 0.7,
                beside: Beside::Left,
                name: Named::plain(left),
                own: None,
            },
        ];
        // A line behind another begins behind its values, which stand over the line or left of it.
        let behind = self.lengths.further.iter().zip(&sides);
        let behind = behind.zip(LOOSE);
        let behind = behind.filter(|((places, _), _)| !places.is_empty());
        let behind = behind.map(|((places, first), name)| {
            let (out, values) = match first.beside {
                Beside::Below => (-1.0, 1.5),
                Beside::Above => (1.0, FIGURE + 1.7),
                _ => (-1.0, FIGURE + 1.7),
            };
            Lengths {
                places,
                line: first.line + SEGMENT_DEPTH * out,
                edge: first.line + values * out,
                name: Named::plain(name),
                ..*first
            }
        });
        let behind: Vec<Lengths<'_>> = behind.collect();
        let sides: Vec<Lengths<'_>> = sides.into_iter().chain(behind).collect();
        for side in sides.iter().filter(|side| !side.places.is_empty()) {
            self.reserve(canvas, side.is_upright, side.line, low);
        }
        let inside = self.frame.marks.iter().flat_map(|marks| &marks.inside);
        let inside: Vec<&InnerChain> = inside.collect();
        // What was changed on a line that is known by its walls goes to the one that has the most of them.
        let keys = inside
            .iter()
            .map(|chain| format!("length/inside/{}", chain.key));
        let keys: Vec<String> = keys.collect();
        let nearest = |edit: &Edit| {
            let key = edit.keys.first().filter(|key| !keys.contains(key))?;
            nearest_by_walls(key, keys.iter().map(String::as_str).enumerate())
        };
        let nearest = self.frame.edits.iter().map(nearest);
        let nearest: Vec<Option<usize>> = nearest.collect();
        let inside: Vec<(Vec<f64>, f64, bool, Named, &InnerChain)> = inside
            .into_iter()
            .enumerate()
            .map(|(index, chain)| {
                let mut places = chain_places(&chain.places, false, (f64::MIN, f64::MAX));
                let at = self.place(low, DVec2::splat(chain.at));
                let line = if chain.upright { at.x } else { at.y } + chain.off;
                let mut name = self.named_after(&places, chain.upright);
                if !chain.key.is_empty() {
                    name = Named::plain(&format!("length/inside/{}", chain.key));
                }
                let is_known = self.frame.edit(&name, chain.upright, &mut places);
                let edits = self.frame.edits.iter().zip(&nearest);
                let mut edits = edits.filter(|(_, at)| !is_known && **at == Some(index));
                if let Some((edit, _)) = edits.next() {
                    edit.apply(&mut places, chain.upright);
                }
                (places, line, chain.upright, name, chain)
            })
            .collect();
        let inside = inside
            .iter()
            .map(|(places, line, is_upright, name, chain)| Lengths {
                places,
                is_upright: *is_upright,
                line: *line,
                edge: *line - 0.8,
                beside: Beside::Inside,
                name: name.clone(),
                own: Some(chain),
            });
        let mut edited: Vec<(Vec<f64>, Named)> = Vec::new();
        for (side, all) in (self.frame.marks.iter().flat_map(|marks| &marks.rows)).enumerate() {
            let word = match side {
                0 => "below",
                1 => "right",
                2 => "above",
                _ => "left",
            };
            for (number, places) in (1..).zip(all.iter().take(MOST_ROWS)) {
                let mut name = Named::plain(&format!("length/{word}-{number}"));
                let keys = self.frame.marks.iter().flat_map(|marks| &marks.row_keys);
                let mut keys = keys.skip(side).take(1).flatten();
                if let Some(key) = keys.nth(number - 1) {
                    name = Named::plain(&format!("length/{word}-{key}"));
                }
                let mut places = places.clone();
                self.frame.edit(&name, side % 2 == 1, &mut places);
                edited.push((places, name));
            }
        }
        let mut edited = edited.iter();
        let mut rows: Vec<Lengths<'_>> = Vec::new();
        let all = self.frame.marks.iter().flat_map(|marks| &marks.rows);
        for (side, all) in all.enumerate() {
            let is_upright = side % 2 == 1;
            // The sides that lie at the low end of the paper go down and to the left.
            let (from, out) = match side {
                0 => (low.y, -1.0),
                1 => (high.x, 1.0),
                2 => (high.y, 1.0),
                _ => (low.x, -1.0),
            };
            let mut edge = from + 0.7 * out;
            let mut line = from + SEGMENT_LINE * out;
            let beside = match side {
                0 => Beside::Below,
                1 => Beside::Right,
                2 => Beside::Above,
                _ => Beside::Left,
            };
            for (places, name) in edited.by_ref().take(all.len().min(MOST_ROWS)) {
                self.reserve(canvas, is_upright, line, low);
                rows.push(Lengths {
                    places,
                    is_upright,
                    line,
                    edge,
                    beside,
                    name: name.clone(),
                    own: None,
                });
                // The next one begins behind this one and its values, which stand over the line or left of it.
                let values = if side < 2 { 1.5 } else { FIGURE + 1.7 };
                edge = line + values * out;
                line += SEGMENT_DEPTH * out;
            }
        }
        // All lines first, so that no value ends up under a line that comes later.
        let chains: Vec<Lengths<'_>> = sides.into_iter().chain(rows).chain(inside).collect();
        let found = chains.iter();
        let found: Vec<_> = found
            .map(|chain| self.draw_chain(canvas, chain, low, language))
            .collect();
        // A run that is too long for its line says only `n × e`. The values that have room on their own lines come
        // first, and the others make do with what is left.
        let values = found.into_iter().flatten();
        let values = values.map(|(piece, full, short, things)| {
            let room = piece.from.distance(piece.to);
            let width = |text: &str| canvas.faces.width(text, FIGURE, false);
            let text = if width(&full) + 1.5 > room {
                short
            } else {
                full
            };
            let has_room = width(&text) + 1.0 <= room;
            (piece, text, things, has_room)
        });
        let (roomy, tight): (Vec<_>, Vec<_>) = values.partition(|(.., has_room)| *has_room);
        for (piece, text, [chain, thing], _) in roomy.into_iter().chain(tight) {
            canvas.draw_as(thing);
            figure(canvas, piece, &text, chain);
        }
        canvas.draw_as(None);
    }

    /// The name of a dimension line in the view: that of the place where it begins.
    fn named_after(&self, places: &[f64], is_upright: bool) -> Named {
        let picture = self.frame.picture;
        let name = |at: f64| picture.name(is_upright, at, &picture.owners_at(is_upright, at));
        let first = places.first().map(|at| name(*at)).unwrap_or_default();
        let whole = |key: &String| format!("length/inside/{key}");
        Named {
            key: whole(&first.key),
            also: first.also.iter().map(whole).collect(),
            ..Named::default()
        }
    }

    /// Keeps the row of a dimension line beside the view free for its values, also a little beyond its ends.
    fn reserve(&self, canvas: &mut Canvas<'_>, is_upright: bool, line: f64, low: DVec2) {
        const BEYOND: f64 = 8.0;
        let (under, over) = (line - 1.0, line + 0.9 + FIGURE + 0.4);
        let (from, to) = (low, low + self.size);
        let (low, high) = (from - BEYOND, to + BEYOND);
        if is_upright {
            // The values stand left of the line.
            let (under, over) = (2.0 * line - over, 2.0 * line - under);
            canvas.reserve(DVec2::new(under, low.y), DVec2::new(over, high.y));
            canvas.reserve_strictly(DVec2::new(under, from.y), DVec2::new(over, to.y));
        } else {
            canvas.reserve(DVec2::new(low.x, under), DVec2::new(high.x, over));
            canvas.reserve_strictly(DVec2::new(from.x, under), DVec2::new(to.x, over));
        }
    }

    /// Draws the lines of a chain. Returns its pieces on the paper with their values, long and short, and the things of
    /// the chain and of the value.
    fn draw_chain(
        &self,
        canvas: &mut Canvas<'_>,
        chain: &Lengths<'_>,
        low: DVec2,
        language: Language,
    ) -> Vec<(Stretch, String, String, [Option<u32>; 2])> {
        let picture = self.frame.picture;
        let scale = self.scale;
        let &Lengths {
            places,
            is_upright,
            line,
            edge,
            beside,
            ref name,
            own: known,
        } = chain;
        let (origin, start) = if is_upright {
            (picture.low.y, low.y)
        } else {
            (picture.low.x, low.x)
        };
        let spot = |at: f64| start + (at - origin) / scale;
        let point = |along: f64, out: f64| {
            if is_upright {
                DVec2::new(out, along)
            } else {
                DVec2::new(along, out)
            }
        };
        let writing = self.frame.writing;
        let found = segments(places, self.frame.writer(language), writing);
        if found.is_empty() {
            return Vec::new();
        }
        let kind = ThingKind::Chain(beside);
        let own = canvas.begin(kind, square_to(is_upright), name.clone());
        let on_line = places.iter().map(|at| point(spot(*at), line));
        canvas.measured(own, on_line.collect());
        canvas.belongs_to(point(places.first().map_or(start, |at| spot(*at)), line));
        let mut ticks: Vec<f64> = found.iter().map(|(from, ..)| *from).collect();
        ticks.extend(found.last().map(|(_, to, ..)| *to));
        for tick in ticks {
            let at = spot(tick);
            let beyond = line + 0.8 * (line - edge).signum();
            let ends = vec![point(at, edge), point(at, beyond)];
            // Beside the view they begin at it. In the view there are only strokes.
            let first: &[_] = if beside == Beside::Inside {
                &[]
            } else {
                &[None]
            };
            canvas.line_from(LineKind::Dimension, ends, first);
        }
        let count = found.len();
        let pieces = (1..).zip(found).map(|(at, (from, to, full, short))| {
            let piece = Stretch {
                from: point(spot(from), line),
                to: point(spot(to), line),
                goes_on: [at > 1, at < count],
            };
            let key = known.and_then(|known| length_key(known, [from, to]));
            let [from, to] = [from, to].map(|at| {
                let owners = picture.owners_at(is_upright, at);
                picture.name(is_upright, at, &owners)
            });
            let mut name = Named::between(&from, &to);
            if let Some(key) = key {
                (name.key, name.also) = (key, Vec::new());
            }
            let thing = canvas.add_in(own, ThingKind::Length, Moves::Freely, name);
            canvas.put(thing, piece.from.midpoint(piece.to));
            (piece, full, short, [own, thing])
        });
        let pieces: Vec<_> = pieces.collect();
        for (piece, ..) in &pieces {
            dimension_line(canvas, piece.from, piece.to);
        }
        pieces
    }

    fn draw_overall(&self, canvas: &mut Canvas<'_>, low: DVec2, high: DVec2, language: Language) {
        let picture = self.frame.picture;
        let ends = picture.ends;
        let whole = ends[1] - ends[0];
        let [from, to] = ends.map(|end| self.place(low, end));
        let y = high.y + self.band.y + self.depth_above() + OVERALL_LINE;
        self.reserve(canvas, false, y, low);
        let name = Named::plain("overall/width");
        canvas.begin(ThingKind::Overall, Moves::Up, name);
        for x in [from.x, to.x] {
            let line = vec![DVec2::new(x, high.y + 0.7), DVec2::new(x, y + 0.8)];
            canvas.line_from(LineKind::Dimension, line, &[None]);
        }
        let write = self.frame.writer(language);
        let value = write(whole.x, 1);
        measure(canvas, DVec2::new(from.x, y), DVec2::new(to.x, y), &value);
        let chain = self.beside.as_ref().map(|chain| chain.depth);
        let chain = (chain.is_some() || !self.lengths.beside.is_empty())
            .then(|| chain.unwrap_or(0.0) + self.depth_beside());
        let x = low.x - self.band.x - chain.unwrap_or(0.0) - OVERALL_LINE;
        self.reserve(canvas, true, x, low);
        // The lines start beyond the chain, whose numbers they would cross.
        let start = chain.map_or(low.x - 0.7, |_| x + 1.5);
        let name = Named::plain("overall/height");
        canvas.begin(ThingKind::Overall, Moves::Right, name);
        for y in [from.y, to.y] {
            let line = vec![DVec2::new(start, y), DVec2::new(x - 0.8, y)];
            canvas.line_from(LineKind::Dimension, line, &[None]);
        }
        let value = write(whole.y, 1);
        measure(canvas, DVec2::new(x, from.y), DVec2::new(x, to.y), &value);
    }

    fn draw_grid(&self, canvas: &mut Canvas<'_>, low: DVec2, high: DVec2, language: Language) {
        let picture = self.frame.picture;
        let write = self.frame.writer(language);
        let overall = if self.frame.overall { OVERALL } else { 1.5 };
        for (marks, is_upright) in [(&self.grid[0], true), (&self.grid[1], false)] {
            // From the picture outwards: the chains of the caller, the row of dimensions, then the circles.
            let (base, start, first) = if is_upright {
                let chains = self.depth_above() + self.frame.rows_room(2);
                (
                    high.y + self.band.y + chains + overall + 2.6,
                    low.y - 2.0,
                    low.x - picture.low.x / self.scale,
                )
            } else {
                (
                    high.x + self.band.x + self.frame.rows_room(1) + GRID_BESIDE + 2.6,
                    low.x - 2.0,
                    low.y - picture.low.y / self.scale,
                )
            };
            let place = |along: f64, out: f64| {
                if is_upright {
                    DVec2::new(along, out)
                } else {
                    DVec2::new(out, along)
                }
            };
            let mut previous: Option<&GridMark> = None;
            for mark in marks {
                let along = first + mark.at / self.scale;
                #[expect(clippy::cast_precision_loss, reason = "at most two rows")]
                let middle = base + GRID_LEAD + GRID_ROW * mark.row as f64;
                let own = tidy(&mark.name);
                let name = Named::plain(&format!("grid/{own}"));
                canvas.begin(ThingKind::Axis, Moves::Not, name);
                canvas.belongs_to(place(along, base));
                let line = vec![place(along, start), place(along, middle - BUBBLE)];
                canvas.line(LineKind::Centre, line);
                let centre = place(along, middle);
                canvas.line(LineKind::Dimension, circle(centre, BUBBLE));
                let name = canvas
                    .faces
                    .fit(&mark.name, FIGURE, true, 2.0 * BUBBLE - 1.4);
                let half = DVec2::new(canvas.faces.width(&name, FIGURE, true), FIGURE) / 2.0;
                canvas.text(centre - half, false, FIGURE, true, &name);
                if let Some(previous) = previous {
                    let from = first + previous.at / self.scale;
                    let value = write(mark.at - previous.at, 1);
                    // The same from either side of the building.
                    let mut pair = [tidy(&previous.name), own];
                    pair.sort();
                    let key = format!("grid/{}", pair.join("/"));
                    let moves = square_to(!is_upright);
                    canvas.begin(ThingKind::Spacing, moves, Named::plain(&key));
                    canvas.belongs_to(place(from.midpoint(along), base));
                    measure(canvas, place(from, base), place(along, base), &value);
                }
                previous = Some(mark);
            }
        }
    }

    /// The heights at the right edge: a thin line from the view, bent where the texts would touch, and on it a triangle
    /// and the text.
    fn draw_heights(&self, canvas: &mut Canvas<'_>, low: DVec2, high: DVec2) {
        let mut marks: Vec<(f64, &HeightMark)> = self
            .frame
            .heights
            .iter()
            .map(|mark| (self.place(low, DVec2::Y * mark.at).y, mark))
            .collect();
        marks.sort_by(|a, b| a.0.total_cmp(&b.0));
        let wanted: Vec<f64> = marks.iter().map(|mark| mark.0).collect();
        for ((from, mark), to) in marks.iter().zip(apart(&wanted, HEIGHT_ROW)) {
            let text = mark.text.as_str();
            // The words say what it is; the number in front of them changes with the building.
            let is_number = |c: char| c.is_ascii_digit() || "+-±.,′″ \u{2212}".contains(c);
            let words = text.trim_start_matches(is_number);
            let words = if words.is_empty() { text } else { words };
            let name = named_by("height", &mark.keys)
                .unwrap_or_else(|| Named::plain(&format!("height/{}", tidy(words))));
            canvas.begin(ThingKind::Height, Moves::Freely, name);
            canvas.belongs_to(DVec2::new(high.x, *from));
            let start = high.x + GROUND + 1.0;
            let bend = start + HEIGHT_BEND;
            let width = canvas.faces.width(text, FIGURE, false);
            let text_at = bend + 1.0 + TRIANGLE * 2.0;
            let line = [
                DVec2::new(high.x + 0.7, *from),
                DVec2::new(start, *from),
                DVec2::new(bend, to),
                DVec2::new(text_at + width, to),
            ];
            canvas.line_from(LineKind::Dimension, line.to_vec(), &[None]);
            let tip = DVec2::new(bend + 1.0 + TRIANGLE * 0.6, to);
            triangle(canvas, tip, false, text);
        }
    }

    /// Short thick strokes on both sides of the view, arrows in the direction one looks and the
    /// letter of the section. With another one close to it, the letter stands at the end of the stroke.
    fn draw_trace(
        &self,
        canvas: &mut Canvas<'_>,
        (trace, mark): (&Trace, Option<traces::Mark>),
        low: DVec2,
        high: DVec2,
    ) {
        let along = trace.look.perp();
        let middle = self.place(low, trace.at);
        let reach = 2.0 * canvas.sheet.size.length();
        let Some([first, second]) = self.frame.trace_ends(trace, middle, reach, (low, high)) else {
            return;
        };
        let name = Named::plain(&format!("trace/{}", trace.key));
        let lift = mark.map_or(0.0, |mark| mark.lift);
        let own = canvas.begin(ThingKind::Trace, Moves::Not, name);
        let height = self.frame.name_height();
        let half = letter_half(canvas.faces, trace, height);
        // Close to another one the letter stands alike at both ends, if need be further out over the stroke.
        let ends = [(first, -along), (second, along)];
        let line = traces::Line {
            ends: [first, second],
            look: trace.look,
            half,
        };
        let beyond = mark.and_then(|mark| {
            let over = [0.0, 1.5, 3.0, 5.0, 7.0].map(|up| traces::Mark {
                lift: mark.lift + up,
                shift: Some(mark.shift.unwrap_or(0.0)),
                ..mark
            });
            canvas.beside_rings(|canvas| {
                let marks = std::iter::once(mark).chain(over);
                let mut places =
                    marks.map(|mark| ends.map(|(end, out)| line.letter(mark, end, out)));
                places.find(|places| places.iter().all(|at| canvas.cost(*at, half).is_some()))
            })
        });
        let beyond = beyond.map_or([None; 2], |places| places.map(Some));
        for ((number, end, out), beyond) in [("1", first, -along), ("2", second, along)]
            .into_iter()
            .zip(beyond)
        {
            canvas.draw_as(own);
            canvas.line(
                LineKind::Cut,
                vec![end, end + out * (traces::STROKE + lift)],
            );
            let foot = end + out * (traces::FOOT + lift);
            let tip = foot + trace.look * mark.map_or(traces::ARROW, |mark| mark.arrow);
            canvas.line(LineKind::Dimension, vec![foot, tip]);
            canvas.arrow(tip, trace.look);
            let reach = half.dot(trace.look.abs()) + traces::BEFORE;
            // Between the lines of narrow dimensions there may only be room beside the arrow.
            let beside = out * (half.dot(out.abs()) + traces::BESIDE);
            let places = [
                (tip + trace.look * reach, 0.0),
                (foot - trace.look * reach, 0.5),
                (foot + trace.look * 2.6 - beside, 0.7),
                (foot + trace.look * 2.6 + beside, 0.8),
                (tip + trace.look * (reach + 3.0), 1.0),
                (foot - trace.look * (reach + 3.0), 1.5),
            ];
            let best = beyond.map(|at| (0.0, at));
            let best = best.or_else(|| {
                canvas.beside_rings(|canvas| {
                    let costs = places.into_iter();
                    costs
                        .filter_map(|(at, extra)| Some((canvas.cost(at, half)? + extra, at)))
                        .min_by(|a, b| a.0.total_cmp(&b.0))
                })
            });
            match best {
                Some((_, at)) => {
                    let name = Named::plain(number);
                    let letter = canvas.add_in(own, ThingKind::Letter, Moves::Freely, name);
                    canvas.draw_as(letter);
                    canvas.text(at - half, false, height, true, &trace.letter);
                }
                None => canvas.sheet.leave_out(NoRoom::Text(trace.letter.clone())),
            }
        }
    }

    /// The angle between a slanting beam and the level, below the beam or over it.
    pub(crate) fn draw_slopes(
        &self,
        canvas: &mut Canvas<'_>,
        at: DVec2,
        language: Language,
        budget: &mut Budget,
    ) -> Result<()> {
        for slope in &self.frame.picture.slopes {
            let text = format!("{}°", number(slope.degrees, 1, language));
            let half = DVec2::new(canvas.faces.width(&text, FIGURE, false), FIGURE) / 2.0;
            let (from, to) = (self.place(at, slope.from), self.place(at, slope.to));
            let rise = (to - from).normalize_or_zero();
            let level = DVec2::X * rise.x.signum();
            // Towards the edge that looks up.
            let over = rise.perp() * rise.x.signum();
            let mut best: Option<(f64, Corner)> = None;
            for covers in [false, true] {
                if best.is_some() {
                    break;
                }
                let before = canvas.cover_rings(covers);
                for share in [0.12, 0.2, 0.3, 0.4, 0.6, 0.7, 0.8] {
                    for side in [-1.0, 1.0] {
                        // Below the beam the angle opens uphill, over it downhill.
                        let axis = from.lerp(to, if side < 0.0 { share } else { 1.0 - share });
                        let tip = axis + over * side * slope.half / self.scale;
                        let (level, along) = (level * -side, rise * -side);
                        let inside = self.model(at, tip - over * side * 0.2);
                        if let Some(index) = slope.index
                            && self.frame.picture.part_at(inside, budget)? != Some(index)
                        {
                            continue;
                        }
                        let middle = (level + along).normalize_or_zero();
                        for radius in [7.0, 10.0, 14.0, 20.0] {
                            let mut place = tip + middle * (radius + half.dot(middle.abs()) + 0.9);
                            // In a narrow angle beyond the end of its level line.
                            if (place.y - tip.y).abs() < half.y + 0.4 {
                                place += level * 2.0;
                            }
                            let (low, high) = (place - half, place + half);
                            if !canvas.is_free(low - MARGIN, high + MARGIN)
                                || canvas.is_crossed(low - 0.3, high + 0.3)
                            {
                                continue;
                            }
                            let end = tip + level * (radius + 2.0);
                            let turn = arc(tip, radius, 0.0, level.angle_to(along));
                            let turn: Vec<DVec2> = turn
                                .into_iter()
                                .map(|point| tip + level.rotate(point - tip))
                                .collect();
                            let mut pieces = turn.iter().zip(turn.iter().skip(1));
                            // Neither runs through the word of another angle.
                            if canvas.hits_text(tip + level, end)
                                || pieces.any(|(a, b)| canvas.hits_text(*a, *b))
                            {
                                continue;
                            }
                            // The level line better runs through free space.
                            let line = (tip + level * 1.5, end);
                            let (low, high) = (line.0.min(line.1), line.0.max(line.1));
                            let crossed = canvas.is_crossed(low - 0.1, high + 0.1);
                            // And so does the arc, but for its end at the beam.
                            let mut far = turn.iter().take(turn.len() * 3 / 4);
                            let crossed =
                                crossed || far.any(|at| canvas.is_crossed(*at - 0.1, *at + 0.1));
                            let cost = radius * 0.1 + share + if crossed { 2.0 } else { 0.0 };
                            if best.as_ref().is_none_or(|best| cost < best.0) {
                                let corner = Corner {
                                    tip,
                                    level,
                                    along,
                                    radius,
                                    place,
                                };
                                best = Some((cost, corner));
                            }
                        }
                    }
                }
                canvas.cover_rings(before);
            }
            let Some((_, corner)) = best else {
                // An angle that finds no room is no lost dimension on an overview.
                if self.frame.marks.is_none() || slope.index.is_none() {
                    canvas.sheet.leave_out(NoRoom::Value(text.clone()));
                }
                continue;
            };
            let key = |id: &u64| format!("slope/{}", part_key(*id));
            let mut keys = slope.ids.iter().map(key);
            let given = named_by("slope", &slope.keys);
            let name = given.unwrap_or_else(|| Named {
                key: keys.next().unwrap_or_else(|| "slope/line".to_owned()),
                also: keys.collect(),
                parts: (slope.index.iter())
                    .map(|index| self.frame.picture.id(*index))
                    .filter(|id| *id != 0)
                    .collect(),
            });
            canvas.begin(ThingKind::Slope, Moves::Freely, name);
            canvas.belongs_to(from.midpoint(to));
            canvas.hold(true);
            corner.draw(canvas);
            canvas.hold(false);
            canvas.text_middle(corner.place, false, &text);
        }
        canvas.draw_as(None);
        Ok(())
    }

    /// The hatching of the cut faces. It leaves out what is written on them.
    pub(crate) fn draw_hatching(&self, canvas: &mut Canvas<'_>, at: DVec2) {
        if self.frame.view.no_hatching {
            return;
        }
        for cut in &self.frame.picture.cuts {
            // More than fits on any paper is left out; the outlines are there.
            if canvas.sheet.lines.len() + canvas.sheet.areas.len() > MOST_STROKES {
                break;
            }
            let picture = self.frame.picture;
            canvas.draw_part(cut.index.map_or(0, |index| picture.id(index)));
            let place = |point: DVec2| self.place(at, point);
            let outline = cut.outline.iter().map(|(a, b)| (place(*a), place(*b)));
            let strips = cut.strips.iter().map(|strip| Strip(strip.0.map(place)));
            let face = Face {
                outline: outline.collect(),
                strips: strips.collect(),
                course: cut.course.on_paper(place, self.scale),
                is_ground: self.frame.solid_timber,
            };
            let fill = face.fill();
            for line in &fill.lines {
                for line in canvas.beside_texts(line) {
                    if length(&line) > 0.3 {
                        canvas.line(LineKind::Hatch, line);
                    }
                }
            }
            canvas.areas(fill.solids);
            let room = DVec2::splat(0.6);
            let dots = fill.dots.into_iter();
            let dots = dots.filter(|(at, _)| !canvas.hits_text(*at - room, *at + room));
            let dots: Vec<[DVec2; 4]> = dots.map(|(_, corners)| corners).collect();
            canvas.areas(dots);
        }
        canvas.draw_as(None);
    }
}

/// The triangle of a height with its tip, and the text at its right or left.
pub(super) fn triangle(canvas: &mut Canvas<'_>, tip: DVec2, is_left: bool, text: &str) {
    let corners = [DVec2::new(-0.6, 1.0), DVec2::new(0.6, 1.0)].map(|at| tip + at * TRIANGLE);
    canvas.line(LineKind::Dimension, vec![tip, corners[0], corners[1], tip]);
    let aside = if is_left {
        -TRIANGLE * 1.4 - canvas.faces.width(text, FIGURE, false)
    } else {
        TRIANGLE * 1.4
    };
    let at = tip + DVec2::new(aside, 0.6);
    canvas.text(at, false, FIGURE, false, text);
}

/// The name of something by what the caller calls it, if it does.
fn named_by(kind: &str, keys: &[String]) -> Option<Named> {
    let mut keys = keys.iter().map(|key| format!("{kind}/{}", tidy_key(key)));
    Some(Named {
        key: keys.next()?,
        also: keys.collect(),
        ..Named::default()
    })
}

/// The room that the heights take at the right of a view.
fn heights_room(marks: &[HeightMark], faces: &Faces) -> f64 {
    let widths = marks
        .iter()
        .map(|mark| faces.width(&mark.text, FIGURE, false));
    let widest = widths.reduce(f64::max);
    widest.map_or(0.0, |widest| {
        GROUND + HEIGHT_BEND + 2.0 * TRIANGLE + widest + 4.0
    })
}

/// Sorted places moved so that each is at least `least` from the next, as near to where they were as that lets them.
fn apart(wanted: &[f64], least: f64) -> Vec<f64> {
    // Groups that touch lie around the middle of what their members want: the sum of the wishes and how many.
    let mut groups: Vec<(f64, f64)> = Vec::new();
    let first = |(sum, count): (f64, f64)| (sum / count) - (count - 1.0) / 2.0 * least;
    for at in wanted {
        let mut own = (*at, 1.0);
        while let Some(last) = groups.last().copied() {
            if first(last) + last.1 * least <= first(own) {
                break;
            }
            groups.pop();
            own = (own.0 + last.0, own.1 + last.1);
        }
        groups.push(own);
    }
    let mut places = Vec::with_capacity(wanted.len());
    for group in groups {
        let mut at = first(group);
        let end = at + (group.1 - 0.5) * least;
        while at < end {
            places.push(at);
            at += least;
        }
    }
    places
}

/// Keeps the row with the values of a running chain free, from the first to the last of them.
pub(super) fn reserve_values(canvas: &mut Canvas<'_>, chain: &Chain, base: f64) {
    let boxes = chain
        .boxes(base)
        .map(|(middle, half)| (middle - half, middle + half));
    let row = boxes.reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)));
    if let Some((low, high)) = row {
        canvas.reserve(low, high);
        canvas.reserve_strictly(low, high);
    }
}

/// The parts of a line below and above a height, in its order. What lies on the height counts as above.
fn parted(line: Vec<DVec2>, height: Option<f64>) -> Vec<(bool, Vec<DVec2>)> {
    let Some(height) = height else {
        return vec![(false, line)];
    };
    let is_below = |at: DVec2| at.y < height - 0.05;
    let mut parts: Vec<(bool, Vec<DVec2>)> = Vec::new();
    for (a, b) in line.iter().zip(line.iter().skip(1)) {
        let middle = if is_below(*a) == is_below(*b) {
            None
        } else {
            Some(a.lerp(*b, ((height - a.y) / (b.y - a.y)).clamp(0.0, 1.0)))
        };
        let ends = [Some(*a), middle, Some(*b)];
        let ends: Vec<DVec2> = ends.into_iter().flatten().collect();
        for (from, to) in ends.iter().zip(ends.iter().skip(1)) {
            let below = is_below(from.midpoint(*to));
            match parts.last_mut() {
                Some((own, points)) if *own == below => points.push(*to),
                _ => parts.push((below, vec![*from, *to])),
            }
        }
    }
    parts
}

/// Shortens a dashed line at both ends. Without a gap there it would run on from the full lines it
/// meets.
fn set_off(mut line: Vec<DVec2>) -> Vec<DVec2> {
    const OFF: f64 = 0.6;
    let shorten = |end: Option<&mut DVec2>, next: Option<DVec2>| {
        if let (Some(end), Some(next)) = (end, next)
            && end.distance(next) > 2.4 * OFF
        {
            *end += (next - *end).normalize_or_zero() * OFF;
        }
    };
    let second = line.get(1).copied();
    shorten(line.first_mut(), second);
    let last = line
        .len()
        .checked_sub(2)
        .and_then(|at| line.get(at).copied());
    shorten(line.last_mut(), last);
    line
}

/// The values of a chain on the paper and all its places in the picture, none if the overall dimension says it all.
fn items(
    places: &[Place],
    (frame, is_up): (&Frame<'_>, bool),
    ((low, high), base): ((f64, f64), Option<f64>),
    zero: Option<f64>,
    scale: f64,
    write: impl Fn(f64, usize) -> String,
    (band, group): (f64, bool),
) -> (Vec<Item>, Vec<Span>, Vec<f64>) {
    let picture = frame.picture;
    let says_nothing = |places: &[f64]| {
        let places: Vec<DVec2> = places.iter().map(|at| DVec2::X * *at).collect();
        base.is_none() && only_ends(&places, |place| place.x, low, high)
    };
    let own: Vec<f64> = places.iter().map(|place| place.at).collect();
    let was_bare = says_nothing(&own);
    let mut places = places.to_vec();
    let ends = [low, high].into_iter().filter(|_| base.is_none());
    for end in ends {
        // Half of a timber of 160 is exactly this far at 1:20, and turning the parts must not decide it.
        if places
            .iter()
            .all(|p| (p.at - end).abs() > CLOSE * scale + ROUNDING)
        {
            places.push(Place {
                at: end,
                inset: 0.0,
                owners: picture.owners_at(is_up, end),
            });
        }
    }
    places.sort_by(|a, b| a.at.total_cmp(&b.at));
    let mut wanted: Vec<f64> = places.iter().map(|place| place.at).collect();
    let name = Named::plain(if is_up { "chain/left" } else { "chain/below" });
    frame.edit(&name, is_up, &mut wanted);
    // A place that somebody added is reason enough for the row.
    if was_bare && says_nothing(&wanted) {
        return (Vec::new(), Vec::new(), Vec::new());
    }
    let known = |at: &f64| {
        let known = places.iter().find(|place| place.at == *at).cloned();
        known.unwrap_or_else(|| Place {
            at: *at,
            inset: 0.0,
            owners: picture.owners_at(is_up, *at),
        })
    };
    let places: Vec<Place> = wanted.iter().map(known).collect();
    let runs = if group {
        equal_runs(&places, |step| write(step, 1))
    } else {
        Vec::new()
    };
    let name = |place: &Place| picture.name(is_up, place.at, &place.owners);
    // The ends of a row keep their running values; the row itself says `n × e` along the line.
    let spans = runs
        .iter()
        .filter_map(|run| {
            let (a, b) = (places.get(run.first)?, places.get(run.last)?);
            Some(Span {
                from: (a.at - low) / scale,
                to: (b.at - low) / scale,
                text: format!("{} × {}", run.count, write(run.step, 2)),
                name: Named::between(&name(a), &name(b)),
            })
        })
        .collect();
    let items = places
        .iter()
        .enumerate()
        .filter(|(at, _)| !runs.iter().any(|run| run.inside.contains(at)))
        .map(|(_, place)| {
            let value = place.at - zero.or(base).unwrap_or(low);
            let mut text = write(value, 1);
            if zero.is_some() {
                let sign = if text == "0" { "±" } else { "+" };
                if !text.starts_with('-') {
                    text = format!("{sign}{text}");
                }
            }
            let inset = place.inset / scale;
            Item {
                along: (place.at - low) / scale,
                inset: band + if inset <= LONGEST_REACH { inset } else { 0.0 },
                text,
                name: name(place),
            }
        })
        .collect();
    (items, spans, wanted)
}

/// At least this many places at equal distances are written as one value.
const EQUAL_PLACES: usize = 4;
/// Places this close to equal distances are equal.
const EQUAL_WITHIN: f64 = 0.06;

/// A row of places at equal distances: only its ends keep their ticks and values, and the row says
/// how many distances there are, written along the line.
struct Run {
    /// The places between the first and the last.
    inside: std::ops::Range<usize>,
    first: usize,
    last: usize,
    count: u32,
    step: f64,
}

/// The rows of equal distances among sorted places, such as rafters at one axis distance.
fn equal_runs(places: &[Place], write: impl Fn(f64) -> String) -> Vec<Run> {
    let mut runs = Vec::new();
    let mut first = 0;
    while first + 1 < places.len() {
        let (Some(a), Some(b)) = (places.get(first), places.get(first + 1)) else {
            break;
        };
        let step = b.at - a.at;
        let by_itself = write(step);
        let mut last = first + 1;
        while let (Some(x), Some(y)) = (places.get(last), places.get(last + 1)) {
            let own = y.at - x.at;
            if (own - step).abs() > EQUAL_WITHIN || write(own) != by_itself {
                break;
            }
            last += 1;
        }
        if last + 1 - first >= EQUAL_PLACES {
            if let Ok(count) = u32::try_from(last - first) {
                runs.push(Run {
                    inside: first + 1..last,
                    first,
                    last,
                    count,
                    step,
                });
            }
            first = last;
        } else {
            first += 1;
        }
    }
    runs
}

/// Sets the circles of the grid in two rows where they would touch.
fn rows(lines: &[(String, f64)], scale: f64) -> Vec<GridMark> {
    let mut marks: Vec<GridMark> = Vec::new();
    for (name, at) in lines {
        let is_close = |mark: &GridMark| (at - mark.at) / scale < 2.0 * BUBBLE + 0.6;
        let row = match marks.last() {
            Some(last) if last.row == 0 && is_close(last) => 1,
            _ => 0,
        };
        marks.push(GridMark {
            name: name.clone(),
            at: *at,
            row,
        });
    }
    marks
}

/// A dimension line from `a` to `b` with its value over the middle, or beside it if something runs
/// through there.
fn measure(canvas: &mut Canvas<'_>, a: DVec2, b: DVec2, value: &str) {
    dimension_line(canvas, a, b);
    let goes_on = [false; 2];
    let piece = Stretch {
        from: a,
        to: b,
        goes_on,
    };
    let own = canvas.drawn_as();
    figure(canvas, piece, value, own);
}

/// A piece of a dimension line, on the paper.
#[derive(Clone, Copy)]
pub(super) struct Stretch {
    pub(super) from: DVec2,
    pub(super) to: DVec2,
    /// Whether another piece begins at its start and at its end.
    pub(super) goes_on: [bool; 2],
}

pub(super) fn dimension_line(canvas: &mut Canvas<'_>, a: DVec2, b: DVec2) {
    canvas.tick(a);
    canvas.tick(b);
    canvas.line(LineKind::Dimension, vec![a, b]);
}

/// The value of a dimension line, where nothing is in its way. It never stands beside another piece of the line, whose
/// value it would seem to be: before that it goes out with a line to its own, which belongs to the thing `line_of`.
/// Over a slanting line it stands level.
pub(super) fn figure(canvas: &mut Canvas<'_>, piece: Stretch, value: &str, line_of: Option<u32>) {
    let (a, b) = (piece.from, piece.to);
    let along = (b - a).normalize_or(DVec2::X);
    let is_upright = along.x.abs() < 1e-3;
    let width = canvas.faces.width(value, FIGURE, false);
    let half = if is_upright {
        DVec2::new(FIGURE, width) / 2.0
    } else {
        DVec2::new(width, FIGURE) / 2.0
    };
    let over = if is_upright {
        DVec2::NEG_X
    } else {
        along.perp() * along.x.signum()
    };
    let over = over * (0.9 + half.dot(over.abs()));
    // Half of what it takes of the line.
    let reach = half.dot(along.abs());
    let length = a.distance(b);
    // Two values in one line would be read as one without a gap between them.
    let apart = DVec2::splat(0.7) + along.abs() * 0.6;
    let is_good = |canvas: &Canvas<'_>, middle: &DVec2| {
        let (low, high) = (*middle - half, *middle + half);
        canvas.is_free(low - apart, high + apart) && !canvas.is_crossed(low - 0.2, high + 0.2)
    };
    let within = (0..=10).flat_map(|step| {
        let shift = 0.05 * f64::from(step);
        [0.5 - shift, 0.5 + shift]
    });
    let within = within
        .filter(|share| share.min(1.0 - share) * length >= reach + 0.5)
        .map(|share| a.lerp(b, share) + over);
    let within: Vec<DVec2> = within.collect();
    // Too short for its value: beyond one of its ends if the line stops there. Else over or under its middle, a little
    // farther off because of the strokes at its ends, and at last beyond an end where no other piece begins.
    let middle = a.midpoint(b);
    let out = reach + 1.4;
    let ends = [b + along * out, a - along * out];
    let [before, after] = piece.goes_on;
    let last = ends.into_iter().zip([after, before]);
    let last: Vec<DVec2> = last
        .filter_map(|(end, goes_on)| (!goes_on).then_some(end))
        .collect();
    let mut others = last.clone();
    others.extend([middle + over * 1.15, middle - over * 1.15]);
    others.extend([0.5, -0.5, 1.0, -1.0].map(|aside| middle + along * aside - over * 1.15));
    others.extend(last.iter().map(|end| *end + over));
    others.extend(last.iter().map(|end| *end - over));
    // The lines of other chains give way before a value stands where it does not belong or is left out.
    let margin = DVec2::splat(0.3);
    let is_clearable = |canvas: &Canvas<'_>, middle: &DVec2| {
        let (low, high) = (*middle - half, *middle + half);
        canvas.is_free(low - apart, high + apart)
            && canvas.is_clearable(low - margin, high + margin)
    };
    let find = |places: &[DVec2], is_fit: &dyn Fn(&DVec2) -> bool| {
        places.iter().find(|middle| is_fit(middle)).copied()
    };
    // Not on the line itself: that would interrupt it.
    let beside = others.get(last.len()..).unwrap_or_default();
    // Whether it stands over its line or beyond the end of that, as usual.
    let is_near = |canvas: &Canvas<'_>, middle: &DVec2| {
        let (low, high) = (*middle - half, *middle + half);
        canvas.is_free(low - 0.4, high + 0.4) && !canvas.is_crossed(low - 0.2, high + 0.2)
    };
    let mut usual = within
        .iter()
        .copied()
        .chain(last.iter().copied())
        .chain(last.iter().map(|end| *end + over));
    // A value that stands aside because of a ring asks for no larger sheet.
    let before = canvas.cover_rings(true);
    let is_usual = usual.any(|middle| is_near(canvas, &middle));
    canvas.cover_rings(before);
    let place = canvas.beside_rings(|canvas| {
        let cleared = |places| {
            let place = find(places, &|middle| is_clearable(canvas, middle));
            place.map(|place| (place, true, None))
        };
        let good = |places| {
            let place = find(places, &|middle| is_good(canvas, middle));
            place.map(|place| (place, false, None))
        };
        let led = || {
            let half = DVec2::new(width, FIGURE) / 2.0;
            // Farther from every other line than a value stands from its own.
            let has_room = |middle: DVec2| {
                let (low, high) = (middle - half, middle + half);
                canvas.is_free(low - DVec2::new(1.8, 0.7), high + DVec2::new(1.8, 0.7))
                    && !canvas.is_crossed(low - ALONE, high + ALONE)
                    && !canvas.is_in_row(low, high)
            };
            let found = led(canvas, half, &[(middle, over)], (FAR, 0.0), &has_room);
            found.map(|(place, tip, end)| (place, false, Some([tip, end])))
        };
        good(&within)
            .or_else(|| cleared(&within))
            .or_else(|| good(&others))
            .or_else(|| cleared(beside))
            .or_else(led)
    });
    canvas.sheet.squeezed += usize::from(!is_usual);
    match place {
        Some((middle, is_crossed, line)) => {
            if is_crossed {
                canvas.clear(middle - half - margin, middle + half + margin);
            }
            if let Some([tip, end]) = line {
                canvas.lead(tip, end, line_of);
            }
            canvas.text_middle(middle, is_upright && line.is_none(), value);
        }
        None => canvas.sheet.leave_out(NoRoom::Value(value.to_owned())),
    }
}
