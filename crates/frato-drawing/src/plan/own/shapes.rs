//! Lines, outlines and faces that somebody drew.

use std::f64::consts::{PI, TAU};

use frato_geom::DVec2;
use serde::{Deserialize, Serialize};

use super::super::section::{hatch, strips};
use super::{Ground, Own};
use crate::canvas::{Canvas, length};
use crate::hidden::Budget;
use crate::layout::rectangle;
use crate::sheet::{LineKind, Oddity, Pen};
use crate::things::{Moves, ThingKind};

/// The chord of an arc of a revision cloud, in mm on the paper.
const PUFF: f64 = 6.0;
/// A drawn arc is nowhere farther than this from the true one.
const SAG: f64 = 0.02;
/// Hatching lines of one face, and pieces of all grey ones.
const MOST_HATCHING: usize = 20_000;
const MOST_PIECES: usize = 100_000;

/// The pen of a line on a plan.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OwnPen {
    /// That of what a line stands for.
    Like(LineKind),
    Own(Pen),
}

impl OwnPen {
    fn draw(self, canvas: &mut Canvas<'_>, points: Vec<DVec2>) {
        match self {
            Self::Like(kind) => canvas.line(kind, points),
            Self::Own(pen) => canvas.stroke(LineKind::Dimension, Some(pen), points),
        }
    }
}

/// What the points of a line mean.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OwnForm {
    Line,
    /// The same with a line from the last point to the first.
    Closed,
    /// Two corners that lie across from each other.
    Rectangle,
    /// The middle and a point on the edge.
    Circle,
    /// The start, a point on the way and the end.
    Arc,
    /// The corners of a rectangle around which it runs. The arcs keep their size on the paper.
    Cloud,
}

#[derive(Debug, Clone, PartialEq)]
pub struct OwnShape {
    pub form: OwnForm,
    /// In the plane of the view in mm of the building, or on the sheet in mm from its lower left corner.
    pub points: Vec<DVec2>,
    pub pen: OwnPen,
    /// Whether an arrow stands at the start and at the end.
    pub arrows: [bool; 2],
}

/// What a face is filled with.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OwnFill {
    /// From 0 for black to 1 for white.
    Grey(f64),
    /// Lines that rise by this angle, so far from each other on the paper, and whether others cross them.
    Lines {
        angle: f64,
        spacing: f64,
        #[serde(default)]
        is_crossed: bool,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct OwnArea {
    /// Closed outlines. What lies in two of them is a hole.
    pub outlines: Vec<Vec<DVec2>>,
    pub fill: Option<OwnFill>,
    pub border: Option<OwnPen>,
}

/// A face whose lines are drawn when all texts are there, so that they run around these.
pub(crate) struct Hatching {
    thing: Option<u32>,
    id: u64,
    outline: Vec<(DVec2, DVec2)>,
    direction: DVec2,
    spacing: f64,
}

/// How much more there may be of what costs work.
pub(super) struct Left {
    budget: Budget,
    pieces: usize,
}

impl Left {
    pub(super) fn new() -> Self {
        Self {
            budget: Budget::of(50_000_000),
            pieces: MOST_PIECES,
        }
    }
}

impl OwnShape {
    pub(super) fn draw(&self, canvas: &mut Canvas<'_>, own: &Own, ground: Ground<'_>) {
        let thing = canvas.begin_own(
            own.id,
            ThingKind::OwnShape(self.form),
            Moves::Freely,
            &own.parts,
        );
        let points = self.points.iter().map(|at| ground.place(*at));
        canvas.measured(thing, points.collect());
        let points: Vec<DVec2> = self.points.iter().map(|at| ground.unbroken(*at)).collect();
        let line = match (self.form, points.as_slice()) {
            (OwnForm::Rectangle, [a, b]) => rectangle(a.min(*b), a.max(*b)),
            (OwnForm::Circle, [middle, rim]) => round(*middle, *rim - *middle, TAU),
            (OwnForm::Arc, [from, by, to]) => through(*from, *by, *to),
            (OwnForm::Cloud, [a, b]) => cloud(a.min(*b), a.max(*b), PUFF * ground.zoom),
            (OwnForm::Closed, [first, ..]) => {
                let first = *first;
                points.into_iter().chain([first]).collect()
            }
            _ => points,
        };
        let is_open = matches!(self.form, OwnForm::Line | OwnForm::Arc);
        let ends = [self.points.first(), self.points.last()];
        let ends = ends.map(|at| at.map(|at| ground.place(*at)));
        let is_there = |own: Option<&DVec2>, end: Option<DVec2>| {
            let both = own.zip(end);
            both.is_some_and(|(own, end)| own.distance(end) < 1e-6)
        };
        let lines = ground.lines(line);
        // Of a line that a break parts only the pieces with its ends have arrows.
        let is_whole = lines.len() == 1;
        for line in &lines {
            let is_first = is_whole || is_there(line.first(), ends[0]);
            if is_open && self.arrows[0] && is_first {
                arrow_at_start(canvas, line.iter().copied());
            }
            let is_last = is_whole || is_there(line.last(), ends[1]);
            if is_open && self.arrows[1] && is_last {
                arrow_at_start(canvas, line.iter().rev().copied());
            }
        }
        for line in lines {
            self.pen.draw(canvas, line);
        }
    }
}

fn arrow_at_start(canvas: &mut Canvas<'_>, mut line: impl Iterator<Item = DVec2>) {
    if let Some(tip) = line.next()
        && let Some(from) = line.find(|at| at.distance(tip) > 0.5)
    {
        canvas.arrow(tip, (tip - from).normalize_or_zero());
    }
}

impl OwnArea {
    /// Draws it but for its hatching, which comes back.
    pub(super) fn draw(
        &self,
        canvas: &mut Canvas<'_>,
        own: &Own,
        ground: Ground<'_>,
        left: &mut Left,
    ) -> Vec<Hatching> {
        let thing = canvas.begin_own(own.id, ThingKind::OwnArea, Moves::Freely, &own.parts);
        let corners = self.outlines.iter().flatten().map(|at| ground.place(*at));
        canvas.measured(thing, corners.collect());
        let outlines = self.outlines.iter();
        let outlines: Vec<Vec<DVec2>> = outlines
            .map(|line| line.iter().map(|at| ground.unbroken(*at)).collect())
            .collect();
        let closed = |line: &Vec<DVec2>| -> Vec<DVec2> {
            line.iter().chain(line.first()).copied().collect()
        };
        if let Some(pen) = self.border {
            for line in outlines.iter().flat_map(|line| ground.lines(closed(line))) {
                pen.draw(canvas, line);
            }
        }
        let outlines = ground.outlines(outlines);
        let edges: Vec<(DVec2, DVec2)> = outlines
            .iter()
            .flat_map(|line| {
                line.iter()
                    .copied()
                    .zip(line.iter().copied().cycle().skip(1))
            })
            .collect();
        match self.fill {
            None => Vec::new(),
            Some(OwnFill::Grey(grey)) => {
                let pieces = strips(&edges, &mut left.budget).ok();
                let pieces = pieces.filter(|pieces| pieces.len() <= left.pieces);
                if let Some(pieces) = pieces {
                    left.pieces -= pieces.len();
                    let pieces = pieces.into_iter().map(|strip| strip.0).collect();
                    canvas.shade(outlines, pieces, grey);
                } else {
                    canvas.sheet.odd.push((own.id, Oddity::Hatching));
                }
                Vec::new()
            }
            Some(OwnFill::Lines {
                angle,
                spacing,
                is_crossed,
            }) => {
                let angles = [Some(angle), is_crossed.then_some(angle + PI / 2.0)];
                let of = |angle: f64| Hatching {
                    thing,
                    id: own.id,
                    outline: edges.clone(),
                    direction: DVec2::from_angle(angle),
                    spacing: spacing * ground.zoom,
                };
                angles.into_iter().flatten().map(of).collect()
            }
        }
    }
}

/// Draws the lines in the faces, around all texts.
pub(crate) fn draw_hatching(canvas: &mut Canvas<'_>, faces: &[Hatching]) {
    let mut left = 5 * MOST_HATCHING;
    for face in faces {
        let thing = face.thing.and_then(|own| usize::try_from(own).ok());
        let thing = thing.and_then(|own| canvas.sheet.things.get(own));
        if thing.is_some_and(|thing| thing.is_hidden) {
            continue;
        }
        let across = face.direction.perp();
        let places = face.outline.iter().map(|(at, _)| at.dot(across));
        let (low, high) = places.fold((f64::MAX, f64::MIN), |(low, high), at| {
            (low.min(at), high.max(at))
        });
        let count = (high - low) / face.spacing;
        #[expect(clippy::cast_precision_loss, reason = "the limit is small")]
        let is_too_much = count > MOST_HATCHING as f64;
        let lines = (!is_too_much)
            .then(|| hatch(&face.outline, face.direction, face.spacing, 0.0))
            .flatten();
        let Some(lines) = lines.filter(|lines| lines.len() <= left) else {
            canvas.sheet.odd.push((face.id, Oddity::Hatching));
            continue;
        };
        left -= lines.len();
        canvas.draw_as(face.thing);
        for (from, to) in lines {
            for line in canvas.beside_texts(&[from, to]) {
                if length(&line) > 0.3 {
                    canvas.line(LineKind::Hatch, line);
                }
            }
        }
    }
    canvas.draw_as(None);
}

/// An arc around `middle` that begins at `middle + from` and turns by `turn`.
fn round(middle: DVec2, from: DVec2, turn: f64) -> Vec<DVec2> {
    let radius = from.length();
    let step = 2.0 * (1.0 - SAG / radius.max(SAG)).clamp(-1.0, 1.0).acos();
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "`as` saturates and the limits are small"
    )]
    let steps = ((turn.abs() / step.max(1e-3)).ceil() as u32).clamp(12, 720);
    let at = |step: u32| {
        let angle = turn * f64::from(step) / f64::from(steps);
        middle + DVec2::from_angle(angle).rotate(from)
    };
    (0..=steps).map(at).collect()
}

/// The middle of the circle through three points, or none if they lie on one line.
pub(crate) fn middle_of(a: DVec2, b: DVec2, c: DVec2) -> Option<DVec2> {
    let (b, c) = (b - a, c - a);
    let twice = 2.0 * b.perp_dot(c);
    if twice.abs() < 1e-9 * (b.length_squared() + c.length_squared()) {
        return None;
    }
    let (bb, cc) = (b.length_squared(), c.length_squared());
    let to = DVec2::new(c.y * bb - b.y * cc, b.x * cc - c.x * bb) / twice;
    Some(a + to)
}

/// An arc through three points, or the lines between them if they lie on one.
fn through(from: DVec2, by: DVec2, to: DVec2) -> Vec<DVec2> {
    let Some(middle) = middle_of(from, by, to) else {
        return vec![from, by, to];
    };
    let start = from - middle;
    let turn = |at: DVec2| start.angle_to(at - middle).rem_euclid(TAU);
    let whole = turn(to);
    let whole = if turn(by) <= whole {
        whole
    } else {
        whole - TAU
    };
    round(middle, start, whole)
}

/// Arcs side by side around a rectangle, round to the outside.
fn cloud(low: DVec2, high: DVec2, chord: f64) -> Vec<DVec2> {
    const STEPS: u32 = 8;
    let corners = rectangle(low, high);
    let mut line: Vec<DVec2> = corners.first().copied().into_iter().collect();
    for (from, to) in corners.iter().zip(corners.iter().skip(1)) {
        let along = *to - *from;
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "`as` saturates and the limits are small"
        )]
        let count = ((along.length() / chord).round() as u32).clamp(1, 1000);
        let step = along / f64::from(count);
        let out = (*from + *to - low - high).normalize_or_zero();
        // Of the two ways square to the side the one that leads away from the middle.
        let out = step.perp() / 2.0 * step.perp().dot(out).signum();
        for index in 0..count {
            let middle = *from + step * (f64::from(index) + 0.5);
            line.extend((1..=STEPS).map(|at| {
                let angle = PI * f64::from(at) / f64::from(STEPS);
                middle - step / 2.0 * angle.cos() + out * 0.7 * angle.sin()
            }));
        }
    }
    line
}
