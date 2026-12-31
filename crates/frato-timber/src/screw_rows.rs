//! Rows of screws that hold two timbers together over the whole stretch that they have in common: where they
//! run, how long they are and how many it takes. Which timbers are meant and by which rule is for the caller.
//! Specification: `docs/specs/element-screws.md`, section 3.

use std::cell::{OnceCell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;
use std::sync::Arc;

use frato_geom::{Aabb, Cut, DVec2, DVec3, Frame};

use crate::element::{ElementId, Kind, Role, Section};
use crate::fastener::{
    Axes, Bodies, Fastener, FastenerParts, LEAST_THREAD, MAX_GROUP, SCREW_DIAMETERS,
};
use crate::fastener_sizes::{usual_at_least, usual_at_most};
use crate::joint::{JointId, JointParams};
use crate::model::Model;
use crate::part::HoldingScrew;

/// To the edges along the grain, in diameters: EN 1995-1-1, table 8.2, to an unloaded edge, for bored holes.
pub(crate) const EDGE: f64 = 3.0;
/// To an end across the grain, in diameters: the largest of the same table.
const END: f64 = 12.0;
/// How much of the thread is wanted in the last timber, in diameters: EN 1995-1-1, 8.7.2 (3).
const THREAD: f64 = 6.0;
/// Two rows are at least so far apart, in diameters.
const ROWS_APART: f64 = 4.0;
/// Timbers with no more air between them than this touch each other. Our own choice, like all that follow.
const MOST_AIR: f64 = 5.0;
/// Through more than this between the timbers no screw holds.
const MOST_BETWEEN: f64 = 100.0;
/// Another timber is at least so far from the axis beside the head.
const BESIDE: f64 = 20.0;
/// So much room the driver needs behind the screw.
const DRIVER: f64 = 150.0;
/// So many more places are tried before a stretch is parted.
const TRIES: u32 = 5;
/// A stretch is parted into so many pieces at most.
const MOST_PIECES: usize = 50;
/// Timbers side by side with less than this between them are one behind the other without a gap.
const CONTACT: f64 = 0.5;
/// The cosine of the steepest angle at which a screw goes into the second timber: 45 degrees.
const STEEP: f64 = std::f64::consts::FRAC_1_SQRT_2;
/// Edges of sheets may be off by so much without being further apart.
const FINE: f64 = 1e-3;
/// Two sheets with no more than this between them lie below a screw as one.
const SEAM: f64 = 20.0;
/// Directions with a larger share than this along each other are the same way.
const ALONG: f64 = 0.99;
/// Thinner than this no screw holds elements together. Our own choice.
const THINNEST: f64 = 5.0;
const EPS: f64 = 1e-6;

/// The usual screws below this one that can hold elements together, the thickest first.
pub fn thinner(diameter: f64) -> impl Iterator<Item = f64> {
    let all = SCREW_DIAMETERS.into_iter();
    all.filter(move |own| *own < diameter - EPS && *own >= THINNEST)
}

/// How the screws of a row are.
#[derive(Debug, Clone, PartialEq)]
pub struct RowRule {
    /// Without a length the usual one is found.
    pub parts: FastenerParts,
    /// The largest distance from one to the next.
    pub spacing: f64,
    /// From the ends of the common stretch.
    pub ends: f64,
    pub has_two_rows: bool,
    /// The places of the second row lie between those of the first.
    pub is_staggered: bool,
}

/// How places are counted over the whole of the first timber, whatever pieces the others have.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Whole {
    /// Where no timber is behind the sheet that lies between, a screw goes in all the same. Without either there is none.
    Open,
    /// In the middle between the places of an open row with the same values. Each needs a timber.
    Between,
}

/// The timbers that a row may hold together.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Ask {
    /// From the head to the tip, about; the side of the first timber decides.
    pub direction: DVec3,
    /// Which way the places are counted, along one of the two timbers.
    pub along: DVec3,
    /// Where the head may sit, and where the thread may hold.
    pub first: Vec<ElementId>,
    pub second: Vec<ElementId>,
    /// Timbers that belong to the row if they lie on its way and touch.
    pub through: Vec<ElementId>,
    /// Sheets on the first timber that the head lies on.
    pub over: Vec<ElementId>,
    /// How thick what is known to be between the timbers is at most.
    pub between: f64,
    /// Of an open row: the sheets that this is. If none is named, it lies there all along.
    pub sheets: Vec<ElementId>,
    /// Stretches without a screw, as places on `along` in the world. An open row has its other places all the same.
    pub without: Vec<(f64, f64)>,
    /// Nothing stands beside the head yet when it is driven.
    pub is_free: bool,
    /// Joints that are not in the way, as a row that somebody changed and that stands where this one would.
    pub ignored: Vec<JointId>,
    /// The timber that should have another one below it all along.
    pub carried: Option<ElementId>,
    /// Without it, every timber behind the first one has a stretch or a place of its own.
    pub whole: Option<Whole>,
}

/// One row, or a piece of one.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub fastener: Fastener,
    pub first: ElementId,
    pub second: ElementId,
    /// 1, or 2 for the second of two rows.
    pub line: u32,
    /// From 1 on, along the stretch.
    pub piece: u32,
    pub length: f64,
    /// How much of the thread is in the second timber.
    pub holds: f64,
    /// Where that is less than usual: the thickest screw of the usual ones that would hold with all of it in the same place.
    pub better: Option<HoldingScrew>,
    /// From one to the next; 0 for a single one.
    pub spacing: f64,
    /// What it goes through between the timbers.
    pub between: f64,
    taken: Vec<Taken>,
}

impl Row {
    pub fn count(&self) -> u32 {
        self.fastener.axes.count
    }
}

/// Why there is no row.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Lack {
    /// Nothing lies behind the first timber.
    NoSecond,
    /// They do not touch: so much air is between them.
    Apart(f64),
    /// So much is between them.
    Thick(f64),
    /// The timbers meet at such an angle that no screw holds, in radians off the square.
    Slant(f64),
    /// They cover each other by `is` only.
    Narrow { is: f64, needed: f64 },
    /// So much of the thread would hold.
    Thin { holds: f64, needed: f64 },
    /// The tip of the given length would come closer to the far side than a diameter.
    Deep { by: f64 },
    /// The common stretch is this long.
    Short { is: f64, needed: f64 },
    /// They are wide enough, but this one ends so near to the other that every screw would sit closer to its end than it may.
    AtEnd { of: ElementId, is: f64, needed: f64 },
    /// Other timbers or bores are in the way everywhere, and what takes the most of the stretch.
    Blocked(Option<InTheWay>),
    /// More places than a row may have.
    TooMany,
}

/// What takes the room of a row. `is` is always less than `needed`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum InTheWay {
    /// Behind the heads there is only so much room to this timber, for the screw and the driver.
    Timber { id: ElementId, is: f64, needed: f64 },
    /// A bore or a fastener comes this near to the middle of the screws. Without a number it is one of the rows that were
    /// found before.
    Round {
        joint: Option<JointId>,
        is: f64,
        needed: f64,
    },
}

impl Lack {
    /// How far the search got before this came up.
    fn rank(&self) -> u32 {
        match self {
            Self::NoSecond => 0,
            Self::Thick(_) => 1,
            Self::Apart(_) => 2,
            Self::Slant(_) => 3,
            Self::Narrow { .. } => 4,
            Self::Thin { .. } | Self::Deep { .. } => 5,
            Self::Short { .. } | Self::AtEnd { .. } => 6,
            Self::Blocked(_) => 7,
            Self::TooMany => 8,
        }
    }
}

/// What came of an [`Ask`].
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Found {
    pub rows: Vec<Row>,
    /// Stretches that got none. If there is no row at all, there is at least one.
    pub lacks: Vec<Lack>,
    /// There is one row instead of two, which would be only so far apart.
    pub is_single: Option<f64>,
    /// The timbers across lie so far apart, more than the rule wants.
    pub is_wide: Option<f64>,
    /// Beside what is in the way there is no screw for so long, more than the rule wants.
    pub is_parted: Option<f64>,
    /// Along so much of the carried timber there is none for the row.
    pub is_bare: Option<f64>,
    /// Of an open row: so many screws have no timber behind what lies between, and how many there are.
    pub is_open: Option<(u32, u32)>,
    /// Of an open row: at so many places there is no screw, as neither a timber nor a sheet is there, and how many places
    /// there are.
    pub is_air: Option<(u32, u32)>,
    /// Where that is, along the row and across it, and what is there instead.
    pub airs: Vec<(DVec3, Air)>,
}

/// What a screw meets that has neither a timber nor a sheet below it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Air {
    /// Two sheets so far apart.
    Gap(f64),
    /// The edge of a single sheet is close beside it.
    Edge,
    Nothing,
}

impl Found {
    /// Keeps the longest stretch between these places that is longer than the rule allows.
    fn part(&mut self, rule: &RowRule, (low, high): (f64, f64), ends: f64, places: &[f64]) {
        let ends = ends.max(rule.spacing);
        let (mut last, mut most) = (low, ends);
        let mut widest = self.is_parted.unwrap_or(rule.spacing + EPS);
        let mut step = |to: f64, most: f64| {
            if to - last > most + EPS && to - last > widest {
                widest = to - last;
                self.is_parted = Some(widest);
            }
            last = to;
        };
        for place in places {
            step(*place, most);
            most = rule.spacing;
        }
        step(high, ends);
    }
}

// ---- timbers as what is behind planes ----

/// What is on this side of every plane: `normal . p <= level`, in the world.
#[derive(Debug, Clone, PartialEq)]
struct Solid {
    id: ElementId,
    frame: Frame,
    planes: Vec<(DVec3, f64)>,
    /// Along the timber.
    x: DVec3,
    /// Its two other axes.
    sides: [DVec3; 2],
    centre: DVec3,
}

/// Along the row, along the screws and across both.
#[derive(Debug, Clone, Copy)]
struct Axis3 {
    u: DVec3,
    a: DVec3,
    c: DVec3,
}

/// The corners of what is behind all of these lines, each given as `normal . p <= level`.
fn corners(lines: &[(DVec2, f64)]) -> Vec<DVec2> {
    let mut found = Vec::new();
    for (index, (n, k)) in lines.iter().enumerate() {
        for (m, l) in lines.iter().skip(index + 1) {
            let det = n.perp_dot(*m);
            if det.abs() < 1e-9 {
                continue;
            }
            let at = DVec2::new(k * m.y - l * n.y, l * n.x - k * m.x) / det;
            if lines.iter().all(|(n, k)| n.dot(at) <= k + EPS) {
                found.push(at);
            }
        }
    }
    found
}

/// Where a line across a timber goes in and comes out, along `a`, with the faces.
#[derive(Debug, Clone, Copy)]
struct Pass {
    from: f64,
    to: f64,
    enter: usize,
    leave: usize,
}

/// From where to where across the row a face reaches, and how much of that a screw keeps clear of at both sides.
#[derive(Debug, Clone, Copy)]
struct Face {
    low: f64,
    high: f64,
    margins: (f64, f64),
}

/// A timber cut square to the row: lines in the plane of `a` and `c`.
struct Slice<'a> {
    solid: &'a Solid,
    lines: Vec<(DVec2, f64)>,
    faces: OnceCell<Vec<Option<Face>>>,
}

impl Solid {
    /// Square to the side where the heads of a row along `u` sit, as near to the direction as there is one.
    fn within(&self, u: DVec3, direction: DVec3) -> Option<DVec3> {
        let direction = direction.normalize_or_zero();
        let own = self.sides.into_iter();
        let own = own.filter(|axis| axis.dot(u).abs() < 1e-6);
        let own = own.max_by(|a, b| {
            let share = |axis: &DVec3| axis.dot(direction).abs();
            share(a).total_cmp(&share(b))
        });
        let own = own.map(|a| a * a.dot(direction).signum());
        own.filter(|a| a.dot(direction) > STEEP)
    }

    fn slice(&self, axes: &Axis3, u: f64) -> Slice<'_> {
        let lines = self.planes.iter().map(|(n, level)| {
            let flat = DVec2::new(n.dot(axes.a), n.dot(axes.c));
            (flat, level - n.dot(axes.u) * u)
        });
        Slice {
            solid: self,
            lines: lines.collect(),
            faces: OnceCell::new(),
        }
    }

    /// From where to where along the row it has its full section, seen within `across`, and at least `inset` away
    /// from the faces that bound it there.
    fn stretch(&self, axes: &Axis3, across: Option<(f64, f64)>, inset: f64) -> Option<(f64, f64)> {
        let is_end = |n: &DVec3| n.dot(axes.u).abs() > EPS;
        let around = self.planes.iter().filter(|(n, _)| !is_end(n));
        let mut section: Vec<(DVec2, f64)> = around
            .map(|(n, k)| (DVec2::new(n.dot(axes.a), n.dot(axes.c)), *k))
            .collect();
        if let Some((low, high)) = across {
            section.push((DVec2::NEG_Y, -low));
            section.push((DVec2::Y, high));
        }
        let corners = corners(&section);
        corners.first()?;
        let (mut low, mut high) = (f64::MIN, f64::MAX);
        for (n, k) in self.planes.iter().filter(|(n, _)| is_end(n)) {
            let along = n.dot(axes.u);
            for corner in &corners {
                let rest = n.dot(axes.a) * corner.x + n.dot(axes.c) * corner.y;
                let at = (k - inset - rest) / along;
                if along > 0.0 {
                    high = high.min(at);
                } else {
                    low = low.max(at);
                }
            }
        }
        (high - low > EPS).then_some((low, high))
    }
}

/// From where to where along the axis a screw holds in one timber, and how it sits there.
type Held = ((f64, f64), Fit);

/// Where screws on one line hold in a timber that lies level below them.
#[derive(Debug, Clone, Copy)]
struct Below {
    /// Its upper and its lower side, along the screws.
    from: f64,
    to: f64,
    /// From where to where along the row they meet it, and where they are far enough from its edges and ends.
    met: (f64, f64),
    held: (f64, f64),
}

impl Solid {
    /// Seen at the axis alone, however wide what lies on it is and at whatever angle it runs. None if it does not lie square to
    /// the screws.
    fn below(&self, axes: &Axis3, line: f64, diameter: f64) -> Option<Below> {
        let (mut from, mut to) = (f64::MIN, f64::MAX);
        let is_side = |n: &DVec3| n.dot(axes.a).abs() <= STEEP;
        for (n, k) in self.planes.iter().filter(|(n, _)| !is_side(n)) {
            let into = n.dot(axes.a);
            if into < 1.0 - EPS && into > EPS - 1.0 {
                return None;
            }
            let at = (k - n.dot(axes.c) * line) / into;
            if into > 0.0 {
                to = to.min(at);
            } else {
                from = from.max(at);
            }
        }
        let within = |inset: &dyn Fn(&DVec3) -> f64| {
            let (mut low, mut high) = (f64::MIN, f64::MAX);
            for (n, k) in self.planes.iter().filter(|(n, _)| is_side(n)) {
                // The side may lean: over the whole height the screw keeps clear of it.
                let lean = (n.dot(axes.a) * from).max(n.dot(axes.a) * to);
                let left = k - n.dot(axes.c) * line - lean - inset(n);
                let along = n.dot(axes.u);
                if along.abs() < EPS {
                    if left < -EPS {
                        return (f64::MAX, f64::MIN);
                    }
                } else if along > 0.0 {
                    high = high.min(left / along);
                } else {
                    low = low.max(left / along);
                }
            }
            (low, high)
        };
        let is_end = |n: &DVec3| n.dot(self.x).abs() > STEEP;
        let inset = |n: &DVec3| diameter * if is_end(n) { END } else { EDGE };
        (to - from > EPS && from.is_finite() && to.is_finite()).then(|| Below {
            from,
            to,
            met: within(&|_| 0.0),
            held: within(&inset),
        })
    }

    /// Its outline as the screws see it. None if it does not lie square to them.
    fn outline(&self, axes: &Axis3, line: f64) -> Option<Outline> {
        let Below { from, to, .. } = self.below(axes, line, 0.0)?;
        let sides = self.planes.iter().filter_map(|(n, k)| {
            let into = n.dot(axes.a);
            let across = DVec2::new(n.dot(axes.u), n.dot(axes.c));
            let long = across.length();
            let lean = (into * from).max(into * to);
            (into.abs() <= STEEP).then(|| (across / long, (k - lean) / long))
        });
        let sides = sides.collect();
        Some(Outline { from, to, sides })
    }
}

/// A level sheet with its sides as `normal . p <= level`. The first axis is along the row, the second across it.
#[derive(Debug, Clone)]
struct Outline {
    from: f64,
    to: f64,
    sides: Vec<(DVec2, f64)>,
}

impl Outline {
    fn is_near(&self, at: DVec2, by: f64) -> bool {
        self.sides.iter().all(|(n, k)| n.dot(at) <= k + by)
    }

    /// Whether they lie in one layer.
    fn is_beside(&self, other: &Self) -> bool {
        other.from.max(self.from) < other.to.min(self.to) - FINE
    }

    /// How far it is to the sheet that way; 0 in it.
    fn away(&self, at: DVec2, way: DVec2) -> Option<f64> {
        let (mut low, mut high) = (0.0_f64, f64::MAX);
        for (n, k) in &self.sides {
            let (left, along) = (k - n.dot(at), n.dot(way));
            if along.abs() < EPS {
                if left < -FINE {
                    return None;
                }
            } else if along > 0.0 {
                high = high.min(left / along);
            } else {
                low = low.max(left / along);
            }
        }
        (low <= high + FINE).then_some(low)
    }
}

/// Whether a screw there meets a sheet, or the seam between sheets of one layer. The edge of a single one is no seam.
fn is_on_one(sheets: &[Outline], at: DVec2) -> bool {
    let near = sheets.iter().filter(|own| own.is_near(at, 2.0 * SEAM));
    let near: Vec<&Outline> = near.collect();
    near.iter().any(|own| own.is_near(at, FINE))
        || near.iter().any(|own| {
            let layer = near.iter().filter(|other| own.is_beside(other));
            let layer: Vec<&Outline> = layer.copied().collect();
            is_in_seam(&layer, at) || is_at_crossing(&layer, at)
        })
}

/// What is there where none of them holds.
fn air_at(sheets: &[Outline], at: DVec2) -> Air {
    let gaps = sheets.iter().map(|own| {
        let beside = sheets.iter().filter(|other| own.is_beside(other));
        gap(&beside.collect::<Vec<_>>(), at)
    });
    let least = gaps.fold(f64::INFINITY, f64::min);
    if least <= MOST_BETWEEN {
        Air::Gap(least)
    } else if sheets.iter().any(|own| own.is_near(at, SEAM)) {
        Air::Edge
    } else {
        Air::Nothing
    }
}

/// How far it is across an edge of one of these sheets from what begins on one side to what begins on the other.
fn width(layer: &[&Outline], away: impl Fn(DVec2) -> f64) -> f64 {
    let sides = layer.iter().flat_map(|own| &own.sides);
    let all = sides.map(|(way, _)| away(*way) + away(-*way));
    all.fold(f64::INFINITY, f64::min)
}

/// How wide the gap is there between two sheets. Without one on both sides it has no end.
fn gap(layer: &[&Outline], at: DVec2) -> f64 {
    width(layer, |way| {
        let all = layer.iter().filter_map(|own| own.away(at, way));
        all.fold(f64::INFINITY, f64::min)
    })
}

fn is_in_seam(layer: &[&Outline], at: DVec2) -> bool {
    gap(layer, at) <= SEAM + FINE
}

/// Whether seams meet there: on both sides of one there is a sheet or another seam.
fn is_at_crossing(layer: &[&Outline], at: DVec2) -> bool {
    let across = width(layer, |way| {
        let sides = layer.iter().flat_map(|own| &own.sides);
        let edges = sides.map(|(n, k)| (k - n.dot(at)) / n.dot(way));
        let edges = edges.filter(|by| (0.0..=SEAM + FINE).contains(by));
        let begins = edges.filter(|by| {
            let behind = at + way * (by + 2.0 * FINE);
            layer.iter().any(|own| own.is_near(behind, FINE)) || is_in_seam(layer, behind)
        });
        begins.fold(f64::INFINITY, f64::min)
    });
    across <= SEAM + FINE
}

impl Slice<'_> {
    /// Whether the timber ends before the place where it is cut, or begins behind it: then no line meets it.
    fn is_beside(&self) -> bool {
        let mut ends = self.lines.iter();
        ends.any(|(n, k)| n.abs().max_element() < 1e-9 && *k < -CONTACT)
    }

    fn pass(&self, c: f64) -> Option<Pass> {
        let mut pass = Pass {
            from: f64::MIN,
            to: f64::MAX,
            enter: 0,
            leave: 0,
        };
        for (index, (n, k)) in self.lines.iter().enumerate() {
            let left = k - n.y * c;
            if n.x.abs() < 1e-9 {
                if left < -EPS {
                    return None;
                }
            } else if n.x > 0.0 {
                let at = left / n.x;
                if at < pass.to {
                    (pass.to, pass.leave) = (at, index);
                }
            } else {
                let at = left / n.x;
                if at > pass.from {
                    (pass.from, pass.enter) = (at, index);
                }
            }
        }
        (pass.to - pass.from > EPS).then_some(pass)
    }

    /// The faces of the timber, for screws of this diameter.
    fn face(&self, index: usize, diameter: f64) -> Option<Face> {
        let all = self.faces.get_or_init(|| {
            let corners = corners(&self.lines);
            let faces = (0..self.lines.len()).map(|index| self.reaches(index, &corners, diameter));
            faces.collect()
        });
        *all.get(index)?
    }

    fn reaches(&self, index: usize, corners: &[DVec2], diameter: f64) -> Option<Face> {
        let meets = |(n, k): &(DVec2, f64), at: DVec2| (n.dot(at) - k).abs() < 1e-5;
        let line = self.lines.get(index)?;
        let on = || corners.iter().filter(|at| meets(line, **at));
        let low = on().min_by(|a, b| a.y.total_cmp(&b.y))?;
        let high = on().max_by(|a, b| a.y.total_cmp(&b.y))?;
        // Where the timber ends there, and not only its side, the distance is the one to an end.
        let margin = |at: DVec2| {
            let mut lines = self.lines.iter().zip(&self.solid.planes).enumerate();
            let is_end = lines.any(|(other, (line, (normal, _)))| {
                other != index
                    && line.0.length_squared() > EPS
                    && meets(line, at)
                    && normal.dot(self.solid.x).abs() > STEEP
            });
            diameter * if is_end { END } else { EDGE }
        };
        (low.y < high.y).then(|| Face {
            low: low.y,
            high: high.y,
            margins: (margin(*low), margin(*high)),
        })
    }

    /// The cosine of the angle between the row's screws and the square to this face.
    fn square(&self, axes: &Axis3, index: usize) -> f64 {
        let plane = self.solid.planes.get(index);
        plane.map_or(0.0, |(n, _)| n.dot(axes.a).abs())
    }
}

// ---- what is in the way ----

/// Something round that sits in timbers already.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Taken {
    from: DVec3,
    to: DVec3,
    radius: f64,
    by: Option<JointId>,
}

/// The shortest way between two straight pieces.
pub fn distance((p, q): (DVec3, DVec3), (r, s): (DVec3, DVec3)) -> f64 {
    let (d, e, w) = (q - p, s - r, p - r);
    let (a, b, c) = (d.dot(d), d.dot(e), e.dot(e));
    let (f, g) = (d.dot(w), e.dot(w));
    let det = a * c - b * b;
    let on_first = |t: f64| ((b * t - f) / a.max(1e-12)).clamp(0.0, 1.0);
    let on_second = |t: f64| ((b * t + g) / c.max(1e-12)).clamp(0.0, 1.0);
    let start = if det > 1e-9 * a * c {
        ((b * g - c * f) / det).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let t = on_second(start);
    let u = on_first(t);
    (p + d * u).distance(r + e * t)
}

/// The place in `low` to `high` where a function is least that falls and then rises.
fn least(low: f64, high: f64, value: &dyn Fn(f64) -> f64) -> f64 {
    let (mut low, mut high) = (low, high);
    for _ in 0..80 {
        let third = (high - low) / 3.0;
        if value(low + third) <= value(high - third) {
            high -= third;
        } else {
            low += third;
        }
    }
    f64::midpoint(low, high)
}

/// Between `inside`, where it is less than `level`, and `outside`: where it gets there.
fn reached(inside: f64, outside: f64, level: f64, value: &dyn Fn(f64) -> f64) -> f64 {
    if value(outside) < level {
        return outside;
    }
    let (mut inside, mut outside) = (inside, outside);
    for _ in 0..60 {
        let middle = f64::midpoint(inside, outside);
        if value(middle) < level {
            inside = middle;
        } else {
            outside = middle;
        }
    }
    outside
}

/// Where screws may not go along a row, in order.
#[derive(Debug, Clone, Default)]
struct Blocked(Vec<(f64, f64)>);

/// From where to where along a row something is in the way.
type Hit = ((f64, f64), InTheWay);

/// What takes the most of a stretch.
fn worst(hits: &[Hit], (low, high): (f64, f64)) -> Lack {
    let taken = |((from, to), _): &&Hit| to.min(high) - from.max(low);
    let hits = hits.iter().filter(|own| taken(own) > EPS);
    // Of two that take the same it is the first one.
    let most = hits.reduce(|best, own| {
        if taken(&own) > taken(&best) + EPS {
            own
        } else {
            best
        }
    });
    Lack::Blocked(most.map(|(_, way)| *way))
}

impl Blocked {
    fn at(&self, place: f64) -> Option<(f64, f64)> {
        let mut all = self.0.iter();
        all.find(|(from, to)| place > from + EPS && place < to - EPS)
            .copied()
    }

    /// The next free place in whole millimetres from here, up to a limit.
    fn free(&self, from: f64, to: f64) -> Option<f64> {
        let way = (to - from).signum();
        let mut place = from;
        while let Some((low, high)) = self.at(place) {
            let edge = if way < 0.0 { low } else { high };
            let steps = ((edge - from).abs() - EPS).ceil().max(0.0);
            let next = from + way * steps;
            if (next - place) * way <= 0.0 || (to - next) * way < -EPS {
                return None;
            }
            place = next;
        }
        Some(place)
    }
}

// ---- places in a row ----

/// The places of one or two rows in one piece of the stretch.
type Places = Vec<Vec<f64>>;

struct Laying<'a> {
    rule: &'a RowRule,
    /// For each row.
    blocked: &'a [Blocked],
    /// The places lie between those that the row would have.
    is_between: bool,
}

impl Laying<'_> {
    fn hit(&self, places: &Places) -> Option<(f64, f64)> {
        let rows = places.iter().zip(self.blocked);
        let hits = rows.flat_map(|(row, blocked)| row.iter().filter_map(|at| blocked.at(*at)));
        hits.min_by(|a, b| a.0.total_cmp(&b.0))
    }

    fn equal(&self, from: f64, to: f64, count: u32) -> Places {
        let step = (to - from) / f64::from(count.max(1));
        let between = || (0..count).map(|i| from + step * (f64::from(i) + 0.5));
        let first = match self.is_between {
            true => between().collect(),
            false => (0..=count).map(|i| from + step * f64::from(i)).collect(),
        };
        let second = || match self.rule.is_staggered {
            true => between().collect(),
            false => (0..=count).map(|i| from + step * f64::from(i)).collect(),
        };
        let mut rows: Places = vec![first];
        if self.blocked.len() > 1 {
            rows.push(second());
        }
        rows
    }

    fn single(&self, low: f64, high: f64) -> Option<Places> {
        let middle = f64::midpoint(low, high);
        let blocked = self.blocked.first()?;
        let ways = [blocked.free(middle, high), blocked.free(middle, low)];
        let near = ways.into_iter().flatten();
        let near = near.min_by(|a, b| (a - middle).abs().total_cmp(&(b - middle).abs()));
        near.map(|at| vec![vec![at]])
    }

    /// The pieces between two places that may both have a screw.
    fn between(&self, from: f64, to: f64, out: &mut Vec<Places>) {
        if out.len() >= MOST_PIECES {
            return;
        }
        let free = |start: f64, limit: f64| {
            if self.is_between {
                return Some(start);
            }
            let of_ends = if self.rule.is_staggered { 1 } else { 2 };
            let rows = self.blocked.iter().take(of_ends);
            let all = Blocked(rows.flat_map(|row| row.0.iter().copied()).collect());
            all.free(start, limit)
        };
        let (Some(from), Some(to)) = (free(from, to), free(to, from)) else {
            return;
        };
        let length = to - from;
        let close = END * self.rule.parts.diameter;
        if length < close - EPS {
            if length > -EPS {
                out.extend(self.single(from, to));
            }
            return;
        }
        let needed = (length / self.rule.spacing - 0.001).ceil().max(1.0);
        let most = (length / close).floor().max(needed);
        if needed > f64::from(MAX_GROUP) {
            return;
        }
        // Small and whole.
        let (needed, most) = (needed as u32, most.min(f64::from(MAX_GROUP)) as u32);
        let tries = needed..=most.min(needed + TRIES);
        let mut tries = tries.map(|count| self.equal(from, to, count));
        if let Some(places) = tries.find(|places| self.hit(places).is_none()) {
            out.push(places);
            return;
        }
        let Some((low, high)) = self.hit(&self.equal(from, to, needed)) else {
            return;
        };
        self.between(from, low.min(to), out);
        self.between(high.max(from), to, out);
    }
}

// ---- pairs ----

/// How a row lies in two timbers.
#[derive(Debug, Clone)]
struct Fit {
    first: ElementId,
    second: ElementId,
    axes: Axis3,
    /// The timbers that it goes through, the second one last.
    chain: Vec<ElementId>,
    /// Along the row, where all of them have their full section.
    stretch: (f64, f64),
    /// Only one of the two runs along the row.
    is_across: bool,
    /// The lines across that will do.
    run: (f64, f64),
    /// How far they are from the middle of the timber along the row.
    aside: f64,
    /// Where the row was looked at.
    looked: f64,
    /// What a screw meets there, if that is known without looking.
    known: Option<Reach>,
}

/// What a screw meets on one line.
#[derive(Debug, Clone, Copy)]
struct Reach {
    head: f64,
    last: f64,
    end: f64,
    between: f64,
}

impl Reach {
    /// The length by the rules of `fasteners.md` or the given one, how much of the thread holds, and whether that
    /// is all that is wanted.
    fn length(&self, parts: &FastenerParts) -> Result<(f64, f64, bool), Lack> {
        let d = parts.diameter;
        let room = self.end - d - self.head;
        let wanted = self.last - self.head + THREAD * d;
        let length = parts.length.unwrap_or_else(|| {
            let usual = usual_at_least(wanted);
            if usual <= room + EPS {
                usual
            } else {
                usual_at_most(room)
            }
        });
        let holds = self.head + length - self.last;
        if holds < LEAST_THREAD * d - EPS {
            let needed = LEAST_THREAD * d;
            let holds = holds.max(0.0);
            return Err(Lack::Thin { holds, needed });
        }
        if length > room + EPS {
            return Err(Lack::Deep { by: length - room });
        }
        Ok((length, holds, length >= wanted - EPS))
    }
}

/// The rows of one model. Each keeps clear of those that were found before it.
pub struct ScrewRows<'a> {
    model: &'a Model,
    bodies: Bodies<'a>,
    solids: RefCell<BTreeMap<ElementId, Option<Arc<Solid>>>>,
    /// Timbers that can stand beside a head.
    beams: Vec<(ElementId, Aabb)>,
    /// The bores and fasteners in each timber.
    joints: BTreeMap<ElementId, Vec<JointId>>,
    taken: RefCell<BTreeMap<JointId, Rc<Vec<Taken>>>>,
    placed: BTreeMap<ElementId, Vec<Taken>>,
    /// What was in the way of the row that is looked for.
    seen: RefCell<Seen>,
}

/// The rows that were found up to some moment.
pub struct PlacedRows(BTreeMap<ElementId, Vec<Taken>>);

/// What stood in the way where rows were looked for.
#[derive(Debug, Clone, Default, PartialEq)]
struct Seen {
    /// The bores and fasteners in these timbers.
    round: Vec<(Vec<ElementId>, Vec<Taken>)>,
    /// The timbers behind the heads in this area, without those of the row, each with the box around it.
    near: Vec<(Vec<ElementId>, Aabb, Vec<Near>)>,
}

/// A timber, if it has a shape.
type Near = (ElementId, Option<Boxed>);

/// The blank of a timber: its frame and two corners in it.
type Boxed = (Frame, DVec3, DVec3);

/// All that was looked at for an [`Ask`], and what came of it. As long as that is the same, so are the rows: nothing else
/// of the model counts.
#[derive(Debug, Clone)]
pub struct Kept {
    ask: Ask,
    rule: RowRule,
    solids: Vec<Option<Arc<Solid>>>,
    seen: Seen,
    pub found: Found,
}

impl<'a> ScrewRows<'a> {
    /// `except` are joints that count for nothing, as rows that are worked out anew.
    pub fn new(model: &'a Model, except: &BTreeSet<JointId>) -> Self {
        let beams = model.elements().filter(|(_, element)| {
            matches!(element.kind, Kind::Beam { .. } | Kind::Body(_))
                && element.role == Role::Production
        });
        let beams = beams.filter_map(|(id, element)| Some((id, element.bounds()?)));
        let mut joints: BTreeMap<ElementId, Vec<JointId>> = BTreeMap::new();
        for joint in model.joints().filter(|joint| joint.enabled) {
            let is_round = matches!(
                joint.params,
                JointParams::Drilling(_) | JointParams::Fastener(_)
            );
            if is_round && !except.contains(&joint.id) {
                for id in joint.elements() {
                    joints.entry(id).or_default().push(joint.id);
                }
            }
        }
        Self {
            model,
            bodies: Bodies::new(model),
            solids: RefCell::default(),
            beams: beams.collect(),
            joints,
            taken: RefCell::default(),
            placed: BTreeMap::new(),
            seen: RefCell::default(),
        }
    }

    fn solid(&self, id: ElementId) -> Option<Arc<Solid>> {
        if let Some(known) = self.solids.borrow().get(&id) {
            return known.clone();
        }
        let made = self.make(id).map(Arc::new);
        self.solids.borrow_mut().insert(id, made.clone());
        made
    }

    fn make(&self, id: ElementId) -> Option<Solid> {
        let element = self.model.element(id)?;
        let is_square = match &element.kind {
            Kind::Beam { section, .. } => matches!(section, Section::Rect { .. }),
            Kind::Panel { .. } => true,
            Kind::Body(_) => false,
        };
        let body = self.bodies.body(id);
        let body = (*body).as_ref().ok().filter(|_| is_square)?;
        let (low, high) = body.around();
        let frame = body.frame;
        let world = |n: DVec3, level: f64| {
            let n = frame.vector_to_world(n);
            (n, level + n.dot(frame.origin()))
        };
        let mut planes = Vec::new();
        for (axis, low, high) in [
            (DVec3::X, low.x, high.x),
            (DVec3::Y, low.y, high.y),
            (DVec3::Z, low.z, high.z),
        ] {
            planes.extend([world(axis, high), world(-axis, -low)]);
        }
        for cut in &body.part.cuts {
            if let Cut::Trim(plane) = &cut.cut {
                planes.push(world(plane.normal(), plane.normal().dot(plane.origin())));
            }
        }
        Some(Solid {
            id,
            frame,
            planes,
            x: frame.x(),
            sides: [frame.y(), frame.z()],
            centre: frame.point_to_world((low + high) / 2.0),
        })
    }

    /// The rows for these timbers. They are in the way of whatever is asked for next.
    pub fn find(&mut self, ask: &Ask, rule: &RowRule) -> Found {
        let found = self.look(ask, rule);
        for row in &found.rows {
            self.place(row);
        }
        found
    }

    /// From now on the row is in the way of others.
    pub fn place(&mut self, row: &Row) {
        for id in &row.fastener.elements {
            let own = self.placed.entry(*id).or_default();
            own.extend(row.taken.iter().copied());
        }
    }

    /// Takes a row away again, for as long as something else is tried.
    pub fn lift(&mut self, row: &Row) {
        for id in &row.fastener.elements {
            if let Some(own) = self.placed.get_mut(id) {
                own.retain(|taken| !row.taken.contains(taken));
            }
        }
    }

    /// What the rows that were found take, for [`Self::put_back`].
    pub fn placed(&self) -> PlacedRows {
        PlacedRows(self.placed.clone())
    }

    pub fn put_back(&mut self, before: PlacedRows) {
        self.placed = before.0;
    }

    /// As [`Self::look`], with what came of it before, if nothing that counts has changed since.
    pub fn look_again(&self, ask: Ask, rule: RowRule, known: Option<&Arc<Kept>>) -> Arc<Kept> {
        let timbers = [
            &ask.first,
            &ask.second,
            &ask.through,
            &ask.over,
            &ask.sheets,
        ];
        let timbers = timbers.into_iter().flatten().chain(&ask.carried);
        let solids: Vec<Option<Arc<Solid>>> = timbers.map(|id| self.solid(*id)).collect();
        let is_same = |old: &&Arc<Kept>| {
            let mut round = old.seen.round.iter();
            let mut near = old.seen.near.iter();
            old.ask == ask
                && old.rule == rule
                && old.solids == solids
                && round.all(|(timbers, is)| self.round(timbers, &ask.ignored) == *is)
                && near.all(|(own, area, is)| self.near(own, *area) == *is)
        };
        if let Some(old) = known.filter(is_same) {
            return Arc::clone(old);
        }
        self.seen.take();
        let found = self.look(&ask, &rule);
        Arc::new(Kept {
            ask,
            rule,
            solids,
            seen: self.seen.take(),
            found,
        })
    }

    /// The rows for these timbers. They are in nobody's way before they are placed.
    fn look(&self, ask: &Ask, rule: &RowRule) -> Found {
        let mut found = Found::default();
        if ask.whole == Some(Whole::Open) {
            let mut pieces = Vec::new();
            self.lay_open(ask, rule, &mut found, &mut pieces);
            let is_all_taken =
                pieces.is_empty() && found.lacks.is_empty() && !ask.without.is_empty();
            let mut found = Self::numbered(found, pieces);
            if is_all_taken {
                found.lacks.clear();
            }
            return found;
        }
        let fits = self.fits(ask, rule, &mut found.lacks);
        let (mut across, mut along): (Vec<Fit>, Vec<Fit>) =
            fits.into_iter().partition(|fit| fit.is_across);
        let is_across = along.is_empty();
        found.is_bare = self.bare(ask, rule, if is_across { &across } else { &along });
        let mut pieces = Vec::new();
        if ask.whole == Some(Whole::Between) {
            across.append(&mut along);
            self.lay_between(ask, rule, &across, &mut found, &mut pieces);
        } else if is_across {
            self.lay_across(ask, rule, across, &mut found, &mut pieces);
        } else {
            // The widest run first, then the one nearest to the middle, then as they were named.
            let whole = |value: f64| (value * 1e3).round() as i64;
            along.sort_by_key(|fit| (whole(fit.run.0 - fit.run.1), whole(fit.aside)));
            self.lay_along(ask, rule, &along, &mut found, &mut pieces);
        }
        Self::numbered(found, pieces)
    }

    fn numbered(mut found: Found, mut pieces: Vec<(Row, f64)>) -> Found {
        pieces.sort_by(|a, b| a.1.total_cmp(&b.1).then(a.0.line.cmp(&b.0.line)));
        let mut counts = [0; 2];
        for (mut row, _) in pieces {
            let count = counts.get_mut(usize::from(row.line == 2));
            if let Some(count) = count {
                *count += 1;
                row.piece = *count;
            }
            found.rows.push(row);
        }
        found
            .lacks
            .sort_by_key(|lack| std::cmp::Reverse(lack.rank()));
        if found.rows.is_empty() {
            found.lacks.truncate(1);
            if found.lacks.is_empty() {
                found.lacks.push(Lack::NoSecond);
            }
        } else {
            // What did not fit where another timber did is of no interest.
            found
                .lacks
                .retain(|lack| lack.rank() >= Lack::Blocked(None).rank());
        }
        found
    }

    /// Along how much of the carried timber there is none for the row, in stretches as long as the spacing or longer.
    fn bare(&self, ask: &Ask, rule: &RowRule, fits: &[Fit]) -> Option<f64> {
        let axes = &fits.first()?.axes;
        let own = self.solid(ask.carried?)?.stretch(axes, None, 0.0)?;
        let mut taken: Vec<(f64, f64)> = fits.iter().map(|fit| fit.stretch).collect();
        if fits.iter().all(|fit| fit.is_across) {
            // How far apart they lie is told by itself.
            let ends = taken.iter().fold((f64::MAX, f64::MIN), |all, own| {
                (all.0.min(own.0), all.1.max(own.1))
            });
            taken.push(ends);
        }
        taken.extend(&ask.without);
        let left = without(own, &taken).into_iter();
        let left = left.map(|(low, high)| high - low);
        let sum: f64 = left.filter(|own| *own >= rule.spacing - EPS).sum();
        (sum > 0.0).then_some(sum)
    }

    fn fits(&self, ask: &Ask, rule: &RowRule, lacks: &mut Vec<Lack>) -> Vec<Fit> {
        let mut found = Vec::new();
        for first in ask.first.iter().filter_map(|id| self.solid(*id)) {
            for second in ask.second.iter().filter_map(|id| self.solid(*id)) {
                if first.id == second.id {
                    continue;
                }
                match self.fit(ask, rule, &first, &second) {
                    Ok(fit) => found.push(fit),
                    Err(lack) => lacks.push(lack),
                }
            }
        }
        found
    }

    fn fit(&self, ask: &Ask, rule: &RowRule, first: &Solid, second: &Solid) -> Result<Fit, Lack> {
        let d = rule.parts.diameter;
        let is_long = |solid: &Solid| solid.x.dot(ask.along).abs() > ALONG;
        let base = match (is_long(first), is_long(second)) {
            (true, _) => first,
            (false, true) => second,
            _ => return Err(Lack::NoSecond),
        };
        let is_across = !(is_long(first) && is_long(second));
        let u = base.x * base.x.dot(ask.along).signum();
        let a = first.within(u, ask.direction).ok_or(Lack::NoSecond)?;
        let axes = Axis3 {
            u,
            a,
            c: u.cross(a),
        };
        let steep = second.x.dot(a).abs();
        if steep > STEEP + EPS {
            return Err(Lack::Slant(steep.clamp(0.0, 1.0).asin()));
        }

        // The stretch, and where the row is looked at.
        let middle = base.centre.dot(axes.c);
        let half = base
            .stretch(&axes, None, 0.0)
            .and_then(|(from, to)| {
                let slice = base.slice(&axes, f64::midpoint(from, to));
                let corners = corners(&slice.lines);
                let far = corners.iter().map(|at| (at.y - middle).abs());
                far.max_by(f64::total_cmp)
            })
            .ok_or(Lack::NoSecond)?;
        let width = Some((middle - half, middle + half));
        let stretch = |solid: &Solid| {
            let is_base = solid.id == base.id;
            let across = width.filter(|_| !is_base);
            solid.stretch(&axes, across, 0.0)
        };
        let (own, other) = (stretch(first), stretch(second));
        let (Some(own), Some(other)) = (own, other) else {
            return Err(Lack::NoSecond);
        };
        let mut common = (own.0.max(other.0), own.1.min(other.1));
        if common.1 - common.0 < EPS {
            return Err(Lack::NoSecond);
        }
        let looked = f64::midpoint(common.0, common.1);

        // What lies on the way there.
        let others = ask.through.iter().chain(&ask.over);
        let others = others.filter(|id| **id != first.id && **id != second.id);
        let others: Vec<Arc<Solid>> = others.filter_map(|id| self.solid(*id)).collect();
        let others = others.iter().map(|own| own.slice(&axes, looked));
        let others: Vec<Slice<'_>> = others.filter(|own| !own.is_beside()).collect();
        let (head, tip) = (first.slice(&axes, looked), second.slice(&axes, looked));
        let mut lines = Vec::new();
        let mut lack = Lack::NoSecond;
        let mut keep = |new: Lack| {
            if new.rank() >= lack.rank() {
                lack = new;
            }
        };
        // How far the timbers cover each other, how much of that is needed, and whether a line failed for it.
        let (mut covered, mut needed, mut is_narrow) = (0.0_f64, 0.0, false);
        // The lines that would do but for the angle, and the least of these angles.
        let (mut slanting, mut slant) = (0.0, f64::MAX);
        let mut met = Met::default();
        let steps = half.floor() as i64;
        let mut places = (-steps..=steps).map(|step| middle + step as f64);
        // The middle of a room that is so small that no step meets it.
        let (mut small, mut tried) = (None, None);
        while let Some(c) = places
            .next()
            .or_else(|| small.take().filter(|_| lines.is_empty()))
        {
            let Some(reach) = met.look(&head, &others, &tip, c) else {
                continue;
            };
            let faces = &met.faces;
            if reach.between > ask.between + MOST_AIR + EPS {
                keep(Lack::Apart(reach.between - ask.between));
                continue;
            }
            if reach.between > MOST_BETWEEN + EPS {
                keep(Lack::Thick(reach.between));
                continue;
            }
            let last = faces
                .last()
                .map_or(0.0, |(slice, face)| slice.square(&axes, *face));
            if last < STEEP - EPS {
                slanting += 1.0;
                slant = slant.min(last.clamp(0.0, 1.0).acos());
                keep(Lack::Slant(slant));
                continue;
            }
            let ends = faces
                .iter()
                .filter_map(|(slice, face)| slice.face(*face, d));
            let (mut both, mut room) = ((f64::MIN, f64::MAX), (f64::MIN, f64::MAX));
            for own in ends {
                both = (both.0.max(own.low), both.1.min(own.high));
                let (low, high) = own.margins;
                room = (room.0.max(own.low + low), room.1.min(own.high - high));
            }
            if both.1 - both.0 > covered || needed == 0.0 {
                covered = covered.max(both.1 - both.0);
                needed = room.0 - both.0 + both.1 - room.1;
            }
            if c < room.0 - EPS || c > room.1 + EPS {
                is_narrow = true;
                let is_small = room.0 <= room.1 + EPS && room.1 - room.0 < 1.0;
                let inside = f64::midpoint(room.0, room.1);
                if is_small && !tried.is_some_and(|at: f64| (at - inside).abs() < EPS) {
                    (small, tried) = (Some(inside), Some(inside));
                }
                continue;
            }
            match reach.length(&rule.parts) {
                Ok((_, _, is_whole)) => lines.push((c, is_whole)),
                Err(thin) => keep(thin),
            }
        }
        // Where they cover each other far enough, or would but for the angle, that is not the reason.
        let narrow = Lack::Narrow {
            is: covered,
            needed,
        };
        let is_enough = covered >= needed - EPS;
        let is_reason = is_narrow && !is_enough && slanting < 2.0 * EDGE * d;
        if is_reason && narrow.rank() >= lack.rank() {
            lack = narrow;
        }
        let run = longest(&lines, true).or_else(|| longest(&lines, false));
        let run = run.ok_or(lack)?;
        let at = f64::midpoint(run.0, run.1);
        let near = lines.iter().map(|(c, _)| *c);
        let near = near.min_by(|a, b| (a - at).abs().total_cmp(&(b - at).abs()));
        if let Some(c) = near {
            met.look(&head, &others, &tip, c);
        }
        let chain = met.chain;
        for solid in chain.iter().filter_map(|id| self.solid(*id)) {
            let is_sheet = ask.over.contains(&solid.id);
            if let Some(own) = stretch(&solid).filter(|_| !is_sheet) {
                common = (common.0.max(own.0), common.1.min(own.1));
            }
        }
        if common.1 - common.0 < EPS {
            return Err(Lack::NoSecond);
        }
        Ok(Fit {
            first: first.id,
            second: second.id,
            axes,
            chain,
            stretch: common,
            is_across,
            run,
            aside: (at - middle).abs(),
            looked,
            known: None,
        })
    }

    /// What the screws of a fit meet on the line `c`.
    fn reach(&self, ask: &Ask, fit: &Fit, c: f64) -> Option<Reach> {
        if fit.known.is_some() {
            return fit.known;
        }
        let others = ask.through.iter().chain(&ask.over);
        let others = others.filter(|id| **id != fit.first && **id != fit.second);
        let others: Vec<Arc<Solid>> = others.filter_map(|id| self.solid(*id)).collect();
        let others: Vec<Slice<'_>> = others
            .iter()
            .map(|own| own.slice(&fit.axes, fit.looked))
            .filter(|own| !own.is_beside())
            .collect();
        let (first, second) = (self.solid(fit.first)?, self.solid(fit.second)?);
        let head = first.slice(&fit.axes, fit.looked);
        let tip = second.slice(&fit.axes, fit.looked);
        Met::default().look(&head, &others, &tip, c)
    }

    /// The lines on which the rows run.
    fn lines(rule: &RowRule, run: (f64, f64), found: &mut Found) -> Vec<f64> {
        let (from, to) = run;
        let middle = f64::midpoint(from, to);
        if !rule.has_two_rows {
            return vec![middle];
        }
        let quarter = (to - from) / 4.0;
        if 2.0 * quarter < ROWS_APART * rule.parts.diameter - EPS {
            found.is_single = Some(2.0 * quarter);
            return vec![middle];
        }
        vec![from + quarter, to - quarter]
    }

    fn lay_along(
        &self,
        ask: &Ask,
        rule: &RowRule,
        fits: &[Fit],
        found: &mut Found,
        out: &mut Vec<(Row, f64)>,
    ) {
        let end = END * rule.parts.diameter;
        let mut covered = ask.without.clone();
        for fit in fits {
            let free = without(fit.stretch, &covered);
            let is_first = covered.len() == ask.without.len();
            covered.push(fit.stretch);
            for (low, high) in free {
                let length = high - low;
                if length < 2.0 * end - EPS {
                    // A rest beside another timber that has its row is not worth a word.
                    if is_first {
                        let needed = 2.0 * end;
                        found.lacks.push(Lack::Short { is: length, needed });
                    }
                    continue;
                }
                let lines = Self::lines(rule, fit.run, found);
                let (blocked, hits) = self.blocked(ask, rule, fit, &lines, (low, high));
                let laying = Laying {
                    rule,
                    blocked: &blocked,
                    is_between: false,
                };
                let mut pieces = Vec::new();
                if length < 2.0 * rule.ends - EPS {
                    pieces.extend(laying.single(low + end, high - end));
                } else {
                    let many = (length - 2.0 * rule.ends) / rule.spacing;
                    if many > f64::from(MAX_GROUP) - 1.0 {
                        found.lacks.push(Lack::TooMany);
                        continue;
                    }
                    laying.between(low + rule.ends, high - rule.ends, &mut pieces);
                }
                if pieces.is_empty() {
                    found.lacks.push(worst(&hits, (low, high)));
                } else {
                    // The second row stands between the places of the first.
                    let places = pieces.iter().filter_map(|places| places.first()).flatten();
                    let places: Vec<f64> = places.copied().collect();
                    found.part(rule, (low, high), rule.ends, &places);
                }
                for places in pieces {
                    for ((line, c), row) in (1..).zip(&lines).zip(places) {
                        self.put(ask, rule, std::slice::from_ref(fit), (line, *c), &row, out);
                    }
                }
            }
        }
    }

    /// Straight on in the middle of the first timber, whatever lies below it there: in timber where some is, and in what lies
    /// between alone where none is.
    fn lay_open(&self, ask: &Ask, rule: &RowRule, found: &mut Found, out: &mut Vec<(Row, f64)>) {
        let d = rule.parts.diameter;
        let Some(first) = ask.first.first().and_then(|id| self.solid(*id)) else {
            return;
        };
        let u = first.x * first.x.dot(ask.along).signum();
        let Some(a) = first.within(u, ask.direction) else {
            return;
        };
        let axes = Axis3 {
            u,
            a,
            c: u.cross(a),
        };
        let line = first.centre.dot(axes.c);
        let Some((low, high)) = first.stretch(&axes, None, 0.0) else {
            return;
        };
        let middle = f64::midpoint(low, high);
        let Some(own) = first.slice(&axes, middle).pass(line) else {
            return;
        };
        let fit = |second: ElementId, below: Option<Below>, is_met: bool| {
            let last = below.map_or(own.to + ask.between, |own| own.from);
            let chain = [Some(first.id), is_met.then_some(second)];
            Fit {
                first: first.id,
                second,
                axes,
                chain: chain.into_iter().flatten().collect(),
                stretch: below.map_or((low, high), |own| own.met),
                is_across: false,
                run: (line, line),
                aside: 0.0,
                looked: middle,
                known: Some(Reach {
                    head: own.from,
                    last,
                    end: below.map_or(f64::MAX, |own| own.to),
                    between: last - own.to,
                }),
            }
        };
        let meets = |(from, to): (f64, f64)| from.max(low) <= to.min(high) + EPS;
        let mut near: Vec<(Below, Fit)> = Vec::new();
        for solid in ask.second.iter().filter_map(|id| self.solid(*id)) {
            let Some(below) = solid.below(&axes, line, d) else {
                continue;
            };
            let between = below.from - own.to;
            if between > ask.between + MOST_AIR + EPS {
                found.lacks.push(Lack::Apart(between - ask.between));
            } else if between > MOST_BETWEEN + EPS {
                found.lacks.push(Lack::Thick(between));
            } else {
                near.push((below, fit(solid.id, Some(below), meets(below.met))));
            }
        }
        if near.is_empty() && !found.lacks.is_empty() {
            return;
        }
        // The first one that holds says how long the screws are, else any that is there.
        near.sort_by_key(|(own, _)| (!meets(own.held), !meets(own.met)));
        let usual = match near.first() {
            Some((_, fit)) => fit.clone(),
            None => fit(first.id, None, false),
        };
        let reach = usual.known.map(|own| own.length(&rule.parts));
        if let Some(Err(lack)) = reach {
            found.lacks.push(lack);
            return;
        }
        // Another one may lie lower, so that they do not reach far enough into it.
        near.retain(|(_, fit)| fit.known.is_some_and(|own| own.length(&rule.parts).is_ok()));
        let held: Vec<Held> = near.into_iter().map(|(own, fit)| (own.held, fit)).collect();
        // Whatever is no level sheet has nothing to say about where one ends.
        let sheets = ask.sheets.iter().filter_map(|id| self.solid(*id));
        let sheets: Option<Vec<Outline>> = sheets.map(|own| own.outline(&axes, line)).collect();
        let air = |at: f64| {
            let sheets = sheets.as_ref()?;
            let is_somewhere = ask.between > EPS && !ask.sheets.is_empty();
            let is_all_along = ask.between > EPS && ask.sheets.is_empty();
            let at = DVec2::new(at, line);
            let is_met = is_all_along || is_somewhere && is_on_one(sheets, at);
            (!is_met).then(|| air_at(sheets, at))
        };
        let whole = (&*first, (low, high), line);
        self.lay_whole(ask, rule, whole, (&usual, &held, &air), found, out);
    }

    /// In the middle between the places of an open row, and only where a timber is behind.
    fn lay_between(
        &self,
        ask: &Ask,
        rule: &RowRule,
        fits: &[Fit],
        found: &mut Found,
        out: &mut Vec<(Row, f64)>,
    ) {
        let d = rule.parts.diameter;
        let Some(usual) = fits.first() else { return };
        let Some(first) = self.solid(usual.first) else {
            return;
        };
        let Some(stretch) = first.stretch(&usual.axes, None, 0.0) else {
            return;
        };
        // The line nearest to the middle that the first of them has.
        let line = f64::midpoint(usual.run.0, usual.run.1);
        let is_on = |fit: &&Fit| line >= fit.run.0 - EPS && line <= fit.run.1 + EPS;
        // From where to where a screw holds in each of them.
        let held = fits.iter().filter(is_on).map(|fit| {
            let inset = d * if fit.is_across { EDGE } else { END };
            ((fit.stretch.0 + inset, fit.stretch.1 - inset), fit.clone())
        });
        let held: Vec<Held> = held.collect();
        let whole = (&*first, stretch, line);
        self.lay_whole(
            ask,
            rule,
            whole,
            (usual, &held, &|_| Some(Air::Nothing)),
            found,
            out,
        );
    }

    /// Places in equal steps over the whole of the first timber on one line, in whatever is behind it there: `held` says from
    /// where to where a screw holds in each, `usual` how it is where there is none, and `air_at` what is there instead of a sheet:
    /// where one lies, a screw goes in all the same.
    fn lay_whole(
        &self,
        ask: &Ask,
        rule: &RowRule,
        (first, (low, high), line): (&Solid, (f64, f64), f64),
        (usual, held, air_at): (&Fit, &[Held], &dyn Fn(f64) -> Option<Air>),
        found: &mut Found,
        out: &mut Vec<(Row, f64)>,
    ) {
        let is_between = ask.whole == Some(Whole::Between);
        let length = high - low;
        let needed = 2.0 * rule.ends + END * rule.parts.diameter;
        if length < needed - EPS {
            found.lacks.push(Lack::Short { is: length, needed });
            return;
        }
        if (length - 2.0 * rule.ends) / rule.spacing > f64::from(MAX_GROUP) - 1.0 {
            found.lacks.push(Lack::TooMany);
            return;
        }
        let behind = |at: f64| {
            let mut all = held.iter();
            all.find(|((from, to), _)| at >= from - EPS && at <= to + EPS)
                .map(|(_, fit)| fit)
        };
        let mut chain: Vec<ElementId> = Vec::new();
        let chains = held.iter().map(|(_, fit)| fit).chain([usual]);
        for id in chains.flat_map(|fit| &fit.chain) {
            if !chain.contains(id) {
                chain.push(*id);
            }
        }
        let all = Fit {
            chain,
            ..usual.clone()
        };
        let (mut blocked, hits) = self.blocked(ask, rule, &all, &[line], (low, high));
        if let Some(own) = blocked.first_mut().filter(|_| is_between) {
            let held: Vec<(f64, f64)> = held.iter().map(|own| own.0).collect();
            own.0.extend(without((low, high), &held));
            own.0.sort_by(|a, b| a.0.total_cmp(&b.0));
        }
        let laying = Laying {
            rule,
            blocked: &blocked,
            is_between,
        };
        let mut pieces = Vec::new();
        laying.between(low + rule.ends, high - rule.ends, &mut pieces);
        let pieces: Vec<Vec<f64>> = pieces.into_iter().flatten().collect();
        let places: Vec<f64> = pieces.iter().flatten().copied().collect();
        if places.is_empty() {
            found.lacks.push(worst(&hits, (low, high)));
            return;
        }
        let is_air = |at: f64| behind(at).is_none() && air_at(at).is_some();
        let air = places.iter().filter(|at| is_air(**at)).count();
        if !is_between {
            let bare = places.iter().filter(|at| is_air(**at));
            let Axis3 { u, c, .. } = usual.axes;
            let bare = bare.filter_map(|at| Some((u * *at + c * line, air_at(*at)?)));
            found.airs.extend(bare);
        }
        if air == places.len() {
            found.lacks.push(Lack::NoSecond);
            return;
        }
        let open = places.iter().filter(|at| behind(**at).is_none()).count() - air;
        let ends = match is_between {
            true => rule.ends + rule.spacing / 2.0,
            false => rule.ends,
        };
        found.part(rule, (low, high), ends, &places);
        let count = |own: usize| u32::try_from(own).unwrap_or(u32::MAX);
        found.is_open = (open > 0).then(|| (count(open), count(places.len() - air)));
        found.is_air = (air > 0).then(|| (count(air), count(places.len())));
        // The other places stay where they are, and those next to each other are one piece.
        let is_out = |at: f64| ask.without.iter().any(|(from, to)| at > *from && at < *to);
        let runs = pieces
            .iter()
            .flat_map(|places| places.split(|at| is_air(*at) || is_out(*at)));
        for places in runs.filter(|places| !places.is_empty()) {
            // The first one says how long they are, and that is the same for all.
            let own = places.iter().map(|at| {
                behind(*at).cloned().unwrap_or_else(|| Fit {
                    chain: vec![first.id],
                    ..usual.clone()
                })
            });
            let own: Vec<Fit> = own.collect();
            self.put(ask, rule, &own, (1, line), places, out);
        }
    }

    /// Where one of the two lies across the row, there is a place at each of its timbers that is needed.
    fn lay_across(
        &self,
        ask: &Ask,
        rule: &RowRule,
        fits: Vec<Fit>,
        found: &mut Found,
        out: &mut Vec<(Row, f64)>,
    ) {
        let (end, edge) = (END * rule.parts.diameter, EDGE * rule.parts.diameter);
        let mut fits = fits;
        fits.sort_by(|a, b| a.looked.total_cmp(&b.looked));
        let mut run = None;
        fits.retain(|fit| {
            let (from, to) = run.unwrap_or(fit.run);
            let both = (fit.run.0.max(from), fit.run.1.min(to));
            let is_there = both.1 >= both.0 - EPS;
            if is_there {
                run = Some(both);
            }
            is_there
        });
        let Some(run) = run else { return };
        let lines = Self::lines(rule, run, found);
        let known = found.lacks.len();
        let mut sites: Vec<(f64, usize)> = Vec::new();
        for (index, fit) in fits.iter().enumerate() {
            let (low, high) = fit.stretch;
            let is_out = |at: f64| ask.without.iter().any(|(from, to)| at > *from && at < *to);
            // Between its edges, and not at the end of the timber that it crosses.
            let ends = [fit.first, fit.second].into_iter();
            let ends = ends.filter_map(|id| self.solid(id));
            let mut long = ends.filter(|solid| solid.x.dot(fit.axes.u).abs() > ALONG);
            let long = long.next();
            // Where a screw may sit that keeps this far from the end.
            let room = |inset: f64| {
                let own = long.as_ref();
                let own = own.and_then(|solid| solid.stretch(&fit.axes, None, inset));
                let (from, to) = own.unwrap_or((low, high));
                (from.max(low + edge), to.min(high - edge))
            };
            let is_open = |(from, to): (f64, f64)| from <= to + EPS;
            let needed = 2.0 * edge;
            if high - low < needed - EPS {
                let is = high - low;
                found.lacks.push(Lack::Narrow { is, needed });
                continue;
            }
            let inset = room(end);
            if !is_open(inset) {
                let (mut is, mut more) = (0.0, end);
                for _ in 0..40 {
                    let middle = f64::midpoint(is, more);
                    if is_open(room(middle)) {
                        is = middle;
                    } else {
                        more = middle;
                    }
                }
                let of = long.map_or(fit.first, |solid| solid.id);
                let needed = end;
                found.lacks.push(Lack::AtEnd { of, is, needed });
                continue;
            }
            let room = inset;
            let (blocked, hits) = self.blocked(ask, rule, fit, &lines, (low, high));
            let all = Blocked(blocked.into_iter().flat_map(|own| own.0).collect());
            let middle = f64::midpoint(low, high).clamp(room.0, room.1.max(room.0));
            let ways = [all.free(middle, room.1), all.free(middle, room.0)];
            let near = ways.into_iter().flatten().filter(|at| !is_out(*at));
            let near = near.min_by(|a, b| (a - middle).abs().total_cmp(&(b - middle).abs()));
            match near {
                Some(at) => sites.push((at, index)),
                None => found.lacks.push(worst(&hits, room)),
            }
        }
        sites.sort_by(|a, b| a.0.total_cmp(&b.0));
        // The furthest that is no further than the spacing, or else the next one.
        let mut chosen: Vec<(f64, usize)> = Vec::new();
        let mut index = 0;
        while let Some(site) = sites.get(index) {
            chosen.push(*site);
            let next = sites.iter().enumerate().skip(index + 1);
            let near = next.take_while(|(_, other)| other.0 - site.0 <= rule.spacing + EPS);
            index = near.last().map_or(index + 1, |(next, _)| next);
        }
        let steps = chosen.iter().zip(chosen.iter().skip(1));
        let widest = steps.map(|(a, b)| b.0 - a.0).fold(0.0, f64::max);
        found.is_wide = Some(widest).filter(|step| *step > rule.spacing + EPS);
        if !chosen.is_empty() && found.is_wide.is_none() {
            // A timber without a screw is not missed where the others are near enough.
            found.lacks.truncate(known);
        }
        for places in equal_steps(&chosen) {
            let own: Vec<Fit> = places
                .iter()
                .filter_map(|(_, index)| fits.get(*index).cloned())
                .collect();
            let row: Vec<f64> = places.iter().map(|(at, _)| *at).collect();
            for (line, c) in (1..).zip(&lines) {
                self.put(ask, rule, &own, (line, *c), &row, out);
            }
        }
    }

    /// One row through these timbers, with its places along it in equal steps.
    fn put(
        &self,
        ask: &Ask,
        rule: &RowRule,
        fits: &[Fit],
        (line, c): (u32, f64),
        places: &[f64],
        out: &mut Vec<(Row, f64)>,
    ) {
        let (Some(fit), Some(start), Some(last)) = (fits.first(), places.first(), places.last())
        else {
            return;
        };
        let Some(reach) = self.reach(ask, fit, c) else {
            return;
        };
        let Ok((length, holds, is_whole)) = reach.length(&rule.parts) else {
            return;
        };
        let own = rule.parts.diameter;
        let mut diameters = std::iter::once(own).chain(thinner(own));
        let better = diameters.find_map(|diameter| {
            let parts = FastenerParts {
                diameter,
                length: None,
                ..rule.parts.clone()
            };
            let (length, _, is_whole) = reach.length(&parts).ok()?;
            is_whole.then_some(HoldingScrew { diameter, length })
        });
        let better = better.filter(|_| !is_whole);
        let Axis3 { u, a, c: across } = fit.axes;
        let at = |place: f64, on: f64| u * place + a * on + across * c;
        let spacing = match places.len() {
            0 | 1 => 0.0,
            many => (last - start) / (many - 1) as f64,
        };
        // Each place goes through its own timbers; sheets below the head can change on the way.
        let mut elements: Vec<ElementId> = Vec::new();
        let mut fewest = usize::MAX;
        for (index, place) in places.iter().enumerate() {
            let own = fits.get(index).unwrap_or(fit);
            let sheets = ask
                .over
                .iter()
                .filter(|id| self.covers(**id, at(*place, reach.head)));
            let timbers = own.chain.iter().filter(|id| !ask.over.contains(id));
            let mut met: Vec<ElementId> = sheets.chain(timbers).copied().collect();
            fewest = fewest.min(met.len());
            met.retain(|id| !elements.contains(id));
            elements.extend(met);
        }
        let carrier = elements.first().and_then(|id| self.model.element(*id));
        let Some(carrier) = carrier else { return };
        let count = u32::try_from(places.len()).unwrap_or(u32::MAX);
        let axes = Axes {
            start: at(*start, reach.head),
            direction: a,
            reach: None,
            step: u * if count > 1 { spacing } else { rule.spacing },
            count,
            row_step: DVec3::ZERO,
            rows: 1,
            slot: None,
        };
        let tidy = |v: DVec3| (v * 1e9).round() / 1e9 + DVec3::ZERO;
        let axes = axes.to_local(&carrier.frame).mapped(tidy, tidy);
        let taken = places.iter().map(|place| Taken {
            from: at(*place, reach.head),
            to: at(*place, reach.head + length),
            radius: rule.parts.diameter / 2.0,
            by: None,
        });
        let row = Row {
            fastener: Fastener {
                elements,
                axes,
                parts: rule.parts.clone(),
                // Some hold in no timber but the first one, and that is known.
                least: match fewest {
                    0 | 1 => 0,
                    many => u32::try_from(many).unwrap_or(u32::MAX),
                },
                limited: true,
            },
            first: fit.first,
            second: fit.second,
            line,
            piece: 1,
            length,
            holds,
            better,
            spacing,
            between: reach.between,
            taken: taken.collect(),
        };
        out.push((row, *start));
    }

    /// Whether a sheet lies at this place, whatever is cut out of it.
    fn covers(&self, id: ElementId, at: DVec3) -> bool {
        let solid = self.solid(id);
        solid.is_some_and(|solid| solid.planes.iter().all(|(n, k)| n.dot(at) <= k + CONTACT))
    }

    /// Where no screw can go on each of these lines, and what is there.
    fn blocked(
        &self,
        ask: &Ask,
        rule: &RowRule,
        fit: &Fit,
        lines: &[f64],
        (low, high): (f64, f64),
    ) -> (Vec<Blocked>, Vec<Hit>) {
        let d = rule.parts.diameter;
        let reaches = lines.iter().map(|c| {
            let reach = self.reach(ask, fit, *c)?;
            let (length, ..) = reach.length(&rule.parts).ok()?;
            Some((*c, reach.head, length))
        });
        let reaches: Vec<_> = reaches.flatten().collect();
        let own: Vec<ElementId> = fit.chain.iter().chain(&ask.over).copied().collect();
        let round = self.round(&fit.chain, &ask.ignored);
        let mut seen = self.seen.borrow_mut();
        seen.round.push((fit.chain.clone(), round.clone()));
        let mut all = Vec::with_capacity(lines.len());
        let mut hits: Vec<Hit> = Vec::new();
        for (c, head, length) in reaches {
            let Axis3 { u, a, c: across } = fit.axes;
            let start = across * c + a * head;
            let mut found = Vec::new();
            for taken in &round {
                let clear = d / 2.0 + taken.radius + d;
                // Most are far from all places of the row, and that is soon seen.
                let is_far = |axis: DVec3, (from, to): (f64, f64)| {
                    let own = (axis.dot(taken.from), axis.dot(taken.to));
                    own.0.min(own.1) - to >= clear || from - own.0.max(own.1) >= clear
                };
                if is_far(u, (low, high))
                    || is_far(across, (c, c))
                    || is_far(a, (head, head + length))
                {
                    continue;
                }
                let away = |x: f64| {
                    let from = start + u * x;
                    distance((from, from + a * length), (taken.from, taken.to))
                };
                let (from, to) = (low - clear, high + clear);
                let nearest = least(from, to, &away);
                if away(nearest) < clear - EPS {
                    let span = (
                        reached(nearest, from, clear, &away),
                        reached(nearest, to, clear, &away),
                    );
                    let way = InTheWay::Round {
                        joint: taken.by,
                        is: away(nearest),
                        needed: clear,
                    };
                    found.push(span);
                    hits.push((span, way));
                }
            }
            if !ask.is_free {
                let behind = (-(length + DRIVER), 0.0);
                let reach = Aabb::around(
                    [(low, 0.0), (low, behind.0), (high, 0.0), (high, behind.0)]
                        .map(|(x, t)| start + u * x + a * t),
                );
                if let Some(area) = reach {
                    let near = self.near(&own, area);
                    for (id, timber) in &near {
                        let timber = timber.as_ref();
                        let hit =
                            timber.and_then(|own| beside(own, start, (u, a), behind, (low, high)));
                        let Some((span, is)) = hit else { continue };
                        let (id, needed) = (*id, length + DRIVER);
                        let is = is.min(needed - 1.0);
                        found.push(span);
                        hits.push((span, InTheWay::Timber { id, is, needed }));
                    }
                    seen.near.push((own.clone(), area, near));
                }
            }
            found.sort_by(|a, b| a.0.total_cmp(&b.0));
            all.push(Blocked(found));
        }
        (all, hits)
    }

    /// The timbers in or beside an area, but for these.
    fn near(&self, own: &[ElementId], area: Aabb) -> Vec<Near> {
        let near = self.beams.iter().filter(|(id, around)| {
            let gap = (area.min - around.max).max(around.min - area.max);
            gap.max_element() < BESIDE && !own.contains(id)
        });
        let boxed = near.map(|(id, _)| {
            let body = self.bodies.body(*id);
            let body = (*body).as_ref().ok();
            let boxed = body.map(|body| {
                let (low, high) = body.around();
                (body.frame, low, high)
            });
            (*id, boxed)
        });
        boxed.collect()
    }

    /// The bores and fasteners in these timbers.
    fn round(&self, timbers: &[ElementId], ignored: &[JointId]) -> Vec<Taken> {
        let mut seen: BTreeSet<JointId> = ignored.iter().copied().collect();
        let mut found = Vec::new();
        for id in timbers {
            found.extend(self.placed.get(id).into_iter().flatten().copied());
            let joints = self.joints.get(id).into_iter().flatten();
            for joint in joints.filter(|joint| seen.insert(**joint)) {
                found.extend(self.taken_by(*joint).iter().copied());
            }
        }
        found
    }

    fn taken_by(&self, id: JointId) -> Rc<Vec<Taken>> {
        if let Some(known) = self.taken.borrow().get(&id) {
            return Rc::clone(known);
        }
        const FAR: f64 = 1.0e5;
        let made = match self.model.joint(id).map(|joint| &joint.params) {
            Some(JointParams::Drilling(bore)) => {
                let (origin, direction) = bore.place(&self.bodies);
                let direction = direction.normalize_or_zero();
                let (from, to) = bore.depth.map_or((-FAR, FAR), |depth| (0.0, depth));
                vec![Taken {
                    from: origin + direction * from,
                    to: origin + direction * to,
                    radius: bore.diameter / 2.0,
                    by: Some(id),
                }]
            }
            Some(JointParams::Fastener(fastener)) => {
                let radius = fastener.parts.diameter.max(fastener.parts.hole()) / 2.0;
                let group = self.bodies.group(id, fastener);
                let shafts = group.map(|group| group.shafts).unwrap_or_default();
                let taken = shafts.iter().map(|shaft| Taken {
                    from: shaft.frame.origin(),
                    to: shaft.frame.origin() + shaft.frame.z() * shaft.length,
                    radius,
                    by: Some(id),
                });
                taken.collect()
            }
            _ => Vec::new(),
        };
        let made = Rc::new(made);
        self.taken.borrow_mut().insert(id, Rc::clone(&made));
        made
    }
}

/// What one line meets. It looks at one line after the other and keeps the room for its lists.
#[derive(Default)]
struct Met<'a> {
    /// The timbers in contact with the first one, then the second.
    chain: Vec<ElementId>,
    /// Every face that the line goes through, up to where it enters the second timber.
    faces: Vec<(&'a Slice<'a>, usize)>,
    left: Vec<(&'a Slice<'a>, Pass)>,
    through: Vec<(&'a Slice<'a>, Pass)>,
}

impl<'a> Met<'a> {
    fn look(
        &mut self,
        head: &'a Slice<'a>,
        others: &'a [Slice<'a>],
        tip: &'a Slice<'a>,
        c: f64,
    ) -> Option<Reach> {
        self.chain.clear();
        self.faces.clear();
        self.left.clear();
        self.through.clear();
        let (own, last) = (head.pass(c)?, tip.pass(c)?);
        let (mut start, mut end) = (own, own);
        let others = others.iter();
        self.left
            .extend(others.filter_map(|slice| Some((slice, slice.pass(c)?))));
        while let Some(index) = self.left.iter().position(|(_, pass)| {
            (pass.to - start.from).abs() <= CONTACT && pass.from < start.from - CONTACT
        }) {
            let (slice, pass) = self.left.swap_remove(index);
            start = pass;
            self.through.push((slice, pass));
        }
        self.through.reverse();
        self.through.push((head, own));
        while let Some(index) = self.left.iter().position(|(_, pass)| {
            (pass.from - end.to).abs() <= CONTACT
                && pass.to > end.to + CONTACT
                && pass.to <= last.from + CONTACT
        }) {
            let (slice, pass) = self.left.swap_remove(index);
            end = pass;
            self.through.push((slice, pass));
        }
        let between = last.from - end.to;
        if between < -CONTACT {
            return None;
        }
        for (slice, pass) in &self.through {
            self.chain.push(slice.solid.id);
            self.faces
                .extend([(*slice, pass.enter), (*slice, pass.leave)]);
        }
        self.chain.push(tip.solid.id);
        self.faces.push((tip, last.enter));
        Some(Reach {
            head: start.from,
            last: last.from,
            end: last.to,
            between: between.max(0.0),
        })
    }
}

/// The longest unbroken run of lines one millimetre apart, only of those with the whole thread or of all.
fn longest(lines: &[(f64, bool)], is_whole: bool) -> Option<(f64, f64)> {
    let mut best: Option<(f64, f64)> = None;
    let mut run: Option<(f64, f64)> = None;
    for (at, _) in lines.iter().filter(|(_, whole)| *whole || !is_whole) {
        run = match run {
            Some((from, to)) if at - to < 1.5 => Some((from, *at)),
            _ => Some((*at, *at)),
        };
        let length = |run: Option<(f64, f64)>| run.map_or(-1.0, |(from, to)| to - from);
        if length(run) > length(best) + EPS {
            best = run;
        }
    }
    best
}

/// What is left of a stretch without these.
fn without(stretch: (f64, f64), taken: &[(f64, f64)]) -> Vec<(f64, f64)> {
    let mut left = vec![stretch];
    for (from, to) in taken {
        left = left
            .into_iter()
            .flat_map(|(low, high)| [(low, high.min(*from)), (low.max(*to), high)])
            .filter(|(low, high)| high - low > EPS)
            .collect();
        left.dedup();
    }
    left
}

/// Places with equal steps between them belong together.
fn equal_steps(places: &[(f64, usize)]) -> Vec<Vec<(f64, usize)>> {
    let mut found: Vec<Vec<(f64, usize)>> = Vec::new();
    for place in places {
        let fits = found.last().is_some_and(|run| match run.as_slice() {
            [_] => true,
            [a, b, ..] => {
                let last = run.last().map_or(0.0, |last| last.0);
                ((place.0 - last) - (b.0 - a.0)).abs() < 0.01
            }
            [] => false,
        });
        match found.last_mut().filter(|_| fits) {
            Some(run) => run.push(*place),
            None => found.push(vec![*place]),
        }
    }
    found
}

/// Where along the row a timber stands too close behind the heads, and how much room there is up to it.
fn beside(
    (frame, least, most): &Boxed,
    start: DVec3,
    (u, a): (DVec3, DVec3),
    (from, to): (f64, f64),
    (low, high): (f64, f64),
) -> Option<((f64, f64), f64)> {
    let origin = frame.point_to_local(start);
    let (u, a) = (frame.vector_to_local(u), frame.vector_to_local(a));
    let margin = BESIDE - EPS;
    let mut area = vec![
        DVec2::new(low, from),
        DVec2::new(high, from),
        DVec2::new(high, to),
        DVec2::new(low, to),
    ];
    for axis in [DVec3::X, DVec3::Y, DVec3::Z] {
        // Square to the screws only: what ends where the head sits is not beside it.
        let out = margin * (1.0 - a.dot(axis).powi(2)).max(0.0).sqrt();
        let line = DVec2::new(u.dot(axis), a.dot(axis));
        let at = origin.dot(axis);
        area = clipped(&area, line, most.dot(axis) + out - at);
        area = clipped(&area, -line, -(least.dot(axis) - out - at));
    }
    let ends = area.iter().fold((f64::MAX, f64::MIN), |(low, high), at| {
        (low.min(at.x), high.max(at.x))
    });
    // Something that only touches the plane of the heads takes no room behind it.
    let deep = area.iter().map(|at| at.y).fold(f64::MAX, f64::min);
    let near = area.iter().map(|at| at.y).fold(f64::MIN, f64::max);
    (ends.0 < ends.1 && deep < to - CONTACT).then_some((ends, (to - near).max(0.0)))
}

/// The part of a convex area behind a line, `normal . p <= level`.
fn clipped(area: &[DVec2], normal: DVec2, level: f64) -> Vec<DVec2> {
    let mut found = Vec::with_capacity(area.len() + 1);
    let next = area.iter().cycle().skip(1);
    for (a, b) in area.iter().zip(next) {
        let (over_a, over_b) = (normal.dot(*a) - level, normal.dot(*b) - level);
        if over_a <= 0.0 {
            found.push(*a);
        }
        if over_a * over_b < 0.0 {
            found.push(*a + (*b - *a) * (over_a / (over_a - over_b)));
        }
    }
    found
}
