//! How sheets, boards and battens are laid on a flat field, be it a floor or the surface of a roof. In
//! its plan X runs across the timbers under the field and Y along them.

use frato_geom::{DVec2, Region};
use frato_wall::{PanelRules, StartEdge, row_boundaries, row_joints};
use i_overlay::core::fill_rule::FillRule;
use i_overlay::core::overlay::{IntOverlayOptions, Overlay};
use i_overlay::core::overlay_rule::OverlayRule;
use i_overlay::i_float::int::point::IntPoint;
use i_overlay::i_shape::int::shape::{IntContour, IntShape};

pub use crate::area::{Bound, Range, without};
use crate::area::{EPS, nexts, overlap, spans};
use crate::error::{FloorError, Result};
use crate::plan::MAX_PARTS;

/// Steps per millimetre while outlines are cut.
const STEPS: f64 = 1.0e6;
/// A strip or a corner smaller than this is dust.
pub(crate) const SMALLEST: f64 = 1.0;
const SMALLEST_AREA: f64 = 400.0;
/// What is smaller is no room but a corner between walls or timbers.
pub(crate) const SMALLEST_ROOM: f64 = 100_000.0;
/// Shorter battens are not made.
pub(crate) const SHORTEST_BATTEN: f64 = 100.0;
/// Battens side by side keep at least this distance.
const BATTEN_GAP: f64 = 20.0;
/// Corners of a sheet that are nearer to each other are one, in millimetres.
const SAME_CORNER: f64 = 0.05;
/// Corners further out than this are brought back, in millimetres.
const REACH: f64 = 1.0e7;

pub(crate) type Shapes = Vec<IntShape<i64>>;

/// A part of a layer's plane that the layer covers.
#[derive(Debug, Clone, Default)]
pub struct Field {
    pub(crate) shapes: Shapes,
    /// The corners of the rectangle around it, from which rows are counted. Holes do not change them.
    pub low: DVec2,
    pub high: DVec2,
}

/// The lines on which joints may lie, ascending, each with the stretches where nothing is under it.
pub type Lines = Vec<(f64, Vec<Range>)>;

/// What the next layer lies on.
#[derive(Debug, Clone, Default)]
pub struct Bearing {
    /// The lines run along X.
    pub is_across: bool,
    pub lines: Lines,
    /// Where the timbers go on in other lines, along them: a row of sheets ends there.
    pub breaks: Vec<f64>,
}

/// How rows of sheets are laid.
#[derive(Debug, Clone)]
pub struct Rows {
    /// `standing` sheets have their long side along the timbers. With [`StartEdge::Grid`] the first joint
    /// lies there; the edge of the field is `Grid(field.low.x)`.
    pub rules: PanelRules,
    /// From where to where [`StartEdge::WallEnd`] counts back.
    pub length: f64,
    /// The rows with an even number begin with a whole sheet in layer 0, those with an odd one in the next.
    pub number: usize,
}

/// A sheet in its place.
#[derive(Debug, Clone, PartialEq)]
pub struct Sheet {
    /// `r0c1`, and `r0c1-1` for a second piece of the same sheet.
    pub key: String,
    /// Where the outline has its origin.
    pub corner: DVec2,
    pub outline: Region,
}

/// A batten in its place.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Strip {
    /// The place in the list of middles.
    pub number: usize,
    /// More than 0 behind a gap in the field.
    pub piece: usize,
    /// Both sides of it, across its length.
    pub sides: Range,
    pub low: Bound,
    pub high: Bound,
}

impl Field {
    /// What closed lines enclose anticlockwise. Where they lie over each other the field is still one.
    pub fn new(outlines: &[Vec<DVec2>]) -> Self {
        Self::of(combine(&shapes(outlines), &[], OverlayRule::Subject))
    }

    fn of(shapes: Shapes) -> Self {
        let corners = shapes
            .iter()
            .filter_map(|shape| Some(bounds(shape.first()?)));
        let around = corners.reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)));
        let (low, high) = around.unwrap_or_default();
        Self { shapes, low, high }
    }

    /// The field without what the outlines cover. Its rows are still counted from where they were, so that the sheets
    /// beyond a hole that takes a whole row at the edge keep their keys.
    #[must_use]
    pub fn without(&self, holes: &[Vec<DVec2>]) -> Self {
        Self {
            shapes: combine(&self.shapes, &shapes(holes), OverlayRule::Difference),
            ..*self
        }
    }

    /// What of the field the outlines cover. Rows are counted from the rectangle around them, if that is smaller; a
    /// hole that is already in the field does not count.
    #[must_use]
    pub fn within(&self, outlines: &[Vec<DVec2>]) -> Self {
        let around = Self::of(shapes(outlines));
        let low = self.low.max(around.low);
        Self {
            shapes: combine(&self.shapes, &around.shapes, OverlayRule::Intersect),
            low,
            high: self.high.min(around.high).max(low),
        }
    }

    /// The same with the rectangle around what is left of it.
    #[must_use]
    pub fn fitted(self) -> Self {
        Self::of(self.shapes)
    }

    /// The parts that do not hang together, in an order that does not depend on how they were cut.
    pub fn rooms(&self) -> Vec<Self> {
        let rooms = self.shapes.iter();
        let rooms = rooms.filter(|shape| area_of(shape) >= SMALLEST_ROOM);
        let mut rooms: Vec<Self> = rooms.map(|shape| Self::of(vec![shape.clone()])).collect();
        rooms.sort_by(|a, b| {
            let (a, b) = (a.low.round(), b.low.round());
            a.y.total_cmp(&b.y).then(a.x.total_cmp(&b.x))
        });
        rooms
    }

    /// Those of its parts for which this holds.
    #[must_use]
    pub fn only(&self, holds: impl Fn(&Self) -> bool) -> Self {
        let shapes = self.shapes.iter();
        let shapes = shapes.filter(|shape| holds(&Self::of(vec![(*shape).clone()])));
        Self {
            shapes: shapes.cloned().collect(),
            ..*self
        }
    }

    /// In square millimetres.
    pub fn area(&self) -> f64 {
        self.shapes.iter().map(area_of).sum()
    }

    /// Its outlines and holes.
    pub fn rings(&self) -> Vec<Vec<DVec2>> {
        let rings = self.shapes.iter().flatten();
        rings
            .map(|ring| ring.iter().map(|point| unstep(*point)).collect())
            .collect()
    }

    /// Its parts, each with its holes.
    pub fn regions(&self) -> Result<Vec<Region>> {
        let all = self.shapes.iter();
        let all = all.filter_map(|shape| region(shape, DVec2::ZERO).transpose());
        all.collect()
    }

    /// The field in a plan with its axes changed.
    fn turned(&self) -> Self {
        Self {
            shapes: transposed(&self.shapes),
            low: swapped(self.low),
            high: swapped(self.high),
        }
    }

    /// The rows of sheets on what bears them. Where that runs across the timbers, so do the rows.
    pub fn sheets(&self, rows: &Rows, bearing: &Bearing) -> Result<Vec<Sheet>> {
        let turned = bearing.is_across;
        let field = if turned { self.turned() } else { self.clone() };
        let turn = |point: DVec2| if turned { swapped(point) } else { point };
        let (low, high, rules) = (field.low, field.high, &rows.rules);
        let mut out = Vec::new();
        let breaks = bearing.breaks.iter().copied();
        let breaks = breaks.filter(|at| *at > low.y + SMALLEST && *at < high.y - SMALLEST);
        let mut ends = vec![low.y];
        for to in breaks.chain([high.y]) {
            let from = ends.last().copied().unwrap_or(low.y);
            ends.extend(row_boundaries(from, to, rules).into_iter().skip(1));
        }
        for (row, ends) in ends.windows(2).enumerate() {
            let &[y0, y1] = ends else { continue };
            let all = rectangle([low.x - 1.0, high.x + 1.0], [y0, y1]);
            let strip = combine(&field.shapes, &[all], OverlayRule::Intersect);
            let supports: Option<Vec<f64>> = rules
                .joints_on_studs
                .then(|| backed(&bearing.lines, [y0, y1]));
            let shift = if (row + rows.number) % 2 == 1 {
                rules.row_offset
            } else {
                0.0
            };
            let mut column = 0;
            for [x0, x1] in stretches(&strip) {
                let joints = row_joints(rules, rows.length, (x0, x1), shift, supports.as_deref());
                let mut from = x0;
                for to in joints.into_iter().chain([x1]) {
                    let cell = rectangle([from, to], [y0, y1]);
                    let corner = turn(DVec2::new(from, y0));
                    let mut piece = 0;
                    let mut cells = combine(&strip, &[cell], OverlayRule::Intersect);
                    if turned {
                        cells = transposed(&cells);
                    }
                    for shape in cells {
                        let Some(outline) = region(&shape, corner)? else {
                            continue;
                        };
                        out.push(Sheet {
                            key: format!("r{row}c{column}{}", again(piece)),
                            corner,
                            outline,
                        });
                        piece += 1;
                    }
                    if out.len() > MAX_PARTS {
                        return Err(FloorError::TooManyParts);
                    }
                    from = to;
                    column += 1;
                }
            }
        }
        Ok(out)
    }

    /// Battens with their middles at these places, along the timbers or across them.
    pub fn strips(&self, middles: &[f64], width: f64, is_across: bool) -> Result<Vec<Strip>> {
        // In the plan of `spans` a strip runs along Y.
        let turned = if is_across {
            self.turned()
        } else {
            self.clone()
        };
        let rings = turned.rings();
        let mut out = Vec::new();
        for (number, middle) in middles.iter().enumerate() {
            let sides = [middle - width / 2.0, middle + width / 2.0];
            let long = spans(&rings, sides).into_iter().filter(|span| {
                let [from, to] = span.range();
                to - from >= SHORTEST_BATTEN
            });
            out.extend(long.enumerate().map(|(piece, span)| Strip {
                number,
                piece,
                sides,
                low: span.low,
                high: span.high,
            }));
            if out.len() > MAX_PARTS {
                return Err(FloorError::TooManyParts);
            }
        }
        Ok(out)
    }
}

/// `-1` for the second piece of the same thing, and so on.
pub fn again(piece: usize) -> String {
    match piece {
        0 => String::new(),
        _ => format!("-{piece}"),
    }
}

/// The lines that are borne all along a range.
pub fn backed(lines: &Lines, along: Range) -> Vec<f64> {
    let lines = lines
        .iter()
        .filter(|(_, gaps)| !gaps.iter().any(|gap| overlap(*gap, along)));
    lines.map(|(line, _)| *line).collect()
}

/// The middles of battens between two edges: the first and the last lie flush there, of the others those
/// that have room between them. One that has none moves aside where the field would be wider without it than any
/// between two of the others.
pub fn middles(low: f64, high: f64, width: f64, others: impl Iterator<Item = f64>) -> Vec<f64> {
    let clear = width + BATTEN_GAP;
    // Keep a grid line within 0.01 mm of the limit, including projection noise.
    // Moving a batten aside still aims at the full clearance.
    let fits = |gap: f64| gap >= clear - 0.01 - 1e-8;
    let (first, last) = (low + width / 2.0, high - width / 2.0);
    let others: Vec<f64> = others.collect();
    let nexts = others.iter().zip(others.iter().skip(1));
    let widest = nexts.map(|(from, to)| to - from).fold(0.0, f64::max);
    let mut out = vec![first];
    let mut before = first;
    let mut left_out = Vec::new();
    for at in others {
        if fits(at - before) && fits(last - at) {
            out.push(at);
            before = at;
        } else {
            left_out.push(at);
        }
    }
    if fits(last - first) {
        out.push(last);
    }
    for at in left_out {
        let mut fields = out.iter().zip(out.iter().skip(1)).enumerate();
        let wide = fields.find(|(_, (from, to))| {
            let is_here = (**from - clear..=**to + clear).contains(&at);
            is_here && widest > EPS && **to - **from > (widest + EPS).max(2.0 * clear)
        });
        if let Some((field, (from, to))) = wide {
            let least = (from + clear).max(to - widest);
            let most = (to - clear).min(from + widest);
            if least <= most {
                out.insert(field + 1, at.clamp(least, most));
            }
        }
    }
    out
}

/// Places one spacing apart, seen from an edge.
pub fn every(low: f64, high: f64, spacing: f64) -> impl Iterator<Item = f64> {
    let count = ((high - low) / spacing).ceil().clamp(0.0, MAX_PARTS as f64) as u32;
    (1..=count).map(move |number| low + f64::from(number) * spacing)
}

/// The edge of a field as the first line for joints.
pub fn from_edge(field: &Field, bearing: &Bearing) -> StartEdge {
    StartEdge::Grid(if bearing.is_across {
        field.low.y
    } else {
        field.low.x
    })
}

pub(crate) fn step(point: DVec2) -> IntPoint<i64> {
    let limit = DVec2::splat(REACH);
    let steps = (point.clamp(-limit, limit) * STEPS).round();
    IntPoint::new(steps.x as i64, steps.y as i64)
}

pub(crate) fn unstep(point: IntPoint<i64>) -> DVec2 {
    DVec2::new(point.x as f64, point.y as f64) / STEPS
}

fn shapes(outlines: &[Vec<DVec2>]) -> Shapes {
    let ring = |outline: &Vec<DVec2>| vec![outline.iter().map(|corner| step(*corner)).collect()];
    let outlines = outlines.iter().filter(|outline| outline.len() > 2);
    outlines.map(ring).collect()
}

pub(crate) fn rectangle(x: Range, y: Range) -> IntShape<i64> {
    let corners = [(x[0], y[0]), (x[1], y[0]), (x[1], y[1]), (x[0], y[1])];
    vec![corners.map(|(x, y)| step(DVec2::new(x, y))).to_vec()]
}

pub(crate) fn combine(
    first: &[IntShape<i64>],
    second: &[IntShape<i64>],
    rule: OverlayRule,
) -> Shapes {
    let options = IntOverlayOptions::ogc();
    let mut overlay =
        Overlay::from_subj_and_clip_custom(first, second, options, Default::default());
    // Walls that meet lie over each other: what one of them covers is covered. A line that crosses itself
    // encloses nothing where it runs the wrong way round.
    overlay.overlay(rule, FillRule::Positive)
}

/// The point in a plan with its axes changed.
fn swapped(point: DVec2) -> DVec2 {
    DVec2::new(point.y, point.x)
}

/// The shapes with their axes changed, each line still running the same way round.
fn transposed(shapes: &[IntShape<i64>]) -> Shapes {
    let ring = |ring: &IntContour<i64>| -> IntContour<i64> {
        let points = ring.iter().rev();
        points
            .map(|point| IntPoint::new(point.y, point.x))
            .collect()
    };
    let shape = |shape: &IntShape<i64>| shape.iter().map(ring).collect();
    shapes.iter().map(shape).collect()
}

pub(crate) fn bounds(ring: &[IntPoint<i64>]) -> (DVec2, DVec2) {
    ring.iter()
        .map(|point| unstep(*point))
        .fold((DVec2::MAX, DVec2::MIN), |(low, high), point| {
            (low.min(point), high.max(point))
        })
}

/// In square millimetres; holes run the other way round.
pub(crate) fn area_of(shape: &IntShape<i64>) -> f64 {
    let rings = shape.iter().map(|ring| {
        let points: Vec<DVec2> = ring.iter().map(|point| unstep(*point)).collect();
        nexts(&points).map(|(a, b)| a.perp_dot(b)).sum::<f64>() / 2.0
    });
    rings.sum::<f64>().abs()
}

/// From where to where the shapes reach along X. Those side by side count as one.
fn stretches(shapes: &[IntShape<i64>]) -> Vec<Range> {
    let mut all: Vec<Range> = shapes
        .iter()
        .filter_map(|shape| {
            let (low, high) = bounds(shape.first()?);
            Some([low.x, high.x])
        })
        .collect();
    all.sort_by(|a, b| a[0].total_cmp(&b[0]));
    let mut joined: Vec<Range> = Vec::new();
    for [low, high] in all {
        match joined.last_mut() {
            Some(last) if low < last[1] => last[1] = last[1].max(high),
            _ => joined.push([low, high]),
        }
    }
    joined
}

/// A closed line without corners that lie on the one before, as where two timbers meet in one cut.
fn apart(mut points: Vec<DVec2>) -> Vec<DVec2> {
    points.dedup_by(|next, before| next.distance(*before) < SAME_CORNER);
    while let [first, .., last] = points.as_slice()
        && first.distance(*last) < SAME_CORNER
    {
        points.pop();
    }
    points
}

/// A shape as seen from a corner; none if it is dust.
fn region(shape: &[IntContour<i64>], corner: DVec2) -> Result<Option<Region>> {
    let points = |contour: &IntContour<i64>| -> Vec<DVec2> {
        let points = contour.iter().map(|point| {
            let point = unstep(*point) - corner;
            (point * STEPS).round() / STEPS
        });
        apart(points.collect())
    };
    let Some(outer) = shape.first().map(points) else {
        return Ok(None);
    };
    let low = outer.iter().copied().fold(DVec2::MAX, DVec2::min);
    let high = outer.iter().copied().fold(DVec2::MIN, DVec2::max);
    if (high - low).min_element() < SMALLEST || outer.len() < 3 {
        return Ok(None);
    }
    let holes = shape.iter().skip(1).map(points);
    let holes = holes.filter(|hole| hole.len() > 2).collect();
    let region = Region::new(outer, holes).map_err(|_| FloorError::Unsolved)?;
    Ok((region.area() >= SMALLEST_AREA).then_some(region))
}
