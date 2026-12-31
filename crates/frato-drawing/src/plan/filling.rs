//! What cut faces are filled with: lines, waves and dots by the material, and solid where they are thin. All
//! in millimetres of the paper. The patterns are described in `docs/specs/plans.md`, "Cut faces".

use std::f64::consts::{FRAC_1_SQRT_2, TAU};

use frato_geom::{DVec2, DVec3, Plane, narrow_side};
use frato_materials::Filling;

use super::input::PlanPart;
use super::section::{Strip, hatch, lifted};
use crate::canvas::stretches;
use crate::hidden::{Viewer, united};

/// Narrower faces are filled solid: between their outlines nothing could be drawn.
const SOLID: f64 = 0.7;
/// The same for metal and foils, which are solid in every small drawing.
const SOLID_METAL: f64 = 2.0;
/// Narrower faces stay empty.
const LEAST: f64 = 1.1;
/// From line to line in the crossed lines of a planned body.
const PLANNED: f64 = 1.5;
/// From line to line in end grain and along the grain.
const END_GRAIN: f64 = 1.9;
const LONG_GRAIN: f64 = 2.2;
/// The least height of a lamella that is drawn.
const LEAST_LAMELLA: f64 = 1.9;
/// Bounds the dots and waves of one face: with more of them they get larger.
const MOST_MARKS: f64 = 4000.0;
/// A face with more pieces has straight lines only, which take less work.
const MOST_STRIPS: usize = 500;

/// A value that grows evenly over the picture.
#[derive(Debug, Clone, Copy)]
struct Ramp {
    start: f64,
    way: DVec2,
}

impl Ramp {
    fn at(self, place: DVec2) -> f64 {
        self.start + self.way.dot(place)
    }

    /// How far one has to go for one more.
    fn each(self) -> f64 {
        self.way.length().recip()
    }
}

/// How the material lies in a cut face.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Course {
    filling: Filling,
    /// Wood that is cut across its grain.
    is_across: bool,
    /// The direction of the grain or of the layer.
    along: DVec2,
    /// A place on the middle line of the layer.
    middle: DVec2,
    /// From face to face of the layer; 0 if it is opened nearly in its own plane.
    thickness: f64,
    /// Which lamella of glued timber a place is in, counted from the lowest.
    lamellas: Option<Ramp>,
    slants_left: bool,
    /// Not a material but a body as it is planned, with all that is in it.
    is_planned: bool,
}

impl Course {
    pub(crate) fn planned() -> Self {
        Self {
            filling: Filling::Other,
            is_across: false,
            along: DVec2::X,
            middle: DVec2::ZERO,
            thickness: 0.0,
            lamellas: None,
            slants_left: false,
            is_planned: true,
        }
    }

    /// `index` is the place of the part in the plan. Neighbours there slant to different sides.
    pub(crate) fn new(part: &PlanPart, index: usize, plane: &Plane, viewer: &Viewer) -> Self {
        let (frame, filling, normal) = (&part.frame, part.filling, plane.normal());
        let bounds = part.blank.bounds();
        let (centre, size) = (frame.point_to_world(bounds.centre()), bounds.size());
        let mut course = Self {
            filling,
            is_across: false,
            along: DVec2::X,
            middle: viewer.flat(centre),
            thickness: 0.0,
            lamellas: None,
            slants_left: index % 2 == 1,
            is_planned: false,
        };
        if filling.is_wood() {
            let axis = frame.x();
            course.is_across = Filling::is_across(axis.dot(normal));
            course.along = viewer.flat(axis).normalize_or(DVec2::X);
            if filling == Filling::Glued {
                let each = Filling::lamella(size.z);
                let number = |at: DVec2| {
                    let place = frame.point_to_local(lifted(plane, viewer, at));
                    (place.z - bounds.min.z) / each.max(1e-3)
                };
                let start = number(DVec2::ZERO);
                let way = DVec2::new(number(DVec2::X) - start, number(DVec2::Y) - start);
                course.lamellas = Some(Ramp { start, way });
            }
            return course;
        }
        let axes = [
            (frame.z(), size.z),
            (frame.y(), size.y),
            (frame.x(), size.x),
        ];
        let thinnest = axes.into_iter().min_by(|a, b| a.1.total_cmp(&b.1));
        let (way, thickness) = thinnest.unwrap_or((DVec3::Z, 0.0));
        let steepness = normal.dot(way);
        if Filling::is_through(steepness) {
            // Within the layer the shortest way to the plane, and within the plane the one across the layer.
            let shortest = normal - way * steepness;
            let far = plane.signed_distance(centre) / normal.dot(shortest);
            course.middle = viewer.flat(centre - shortest * far);
            course.along = viewer.flat(normal.cross(way)).normalize_or(DVec2::X);
            let across = (way - normal * steepness) / (1.0 - steepness * steepness);
            course.thickness = viewer.flat(across * thickness).perp_dot(course.along).abs();
        }
        course
    }

    /// The same on the paper. `place` leads there from the picture, which is `scale` times as large.
    pub(crate) fn on_paper(self, place: impl Fn(DVec2) -> DVec2, scale: f64) -> Self {
        let lamellas = self.lamellas.map(|ramp| {
            let way = ramp.way * scale;
            let start = ramp.start - way.dot(place(DVec2::ZERO));
            Ramp { start, way }
        });
        Self {
            middle: place(self.middle),
            thickness: self.thickness / scale,
            lamellas,
            ..self
        }
    }
}

/// What is drawn in a cut face, inside its outline.
#[derive(Debug, Default)]
pub(crate) struct Fill {
    pub(crate) lines: Vec<Vec<DVec2>>,
    /// The whole of a thin face.
    pub(crate) solids: Vec<[DVec2; 4]>,
    /// The middle and the corners of each dot.
    pub(crate) dots: Vec<(DVec2, [DVec2; 4])>,
}

/// A cut face on the paper.
pub(crate) struct Face {
    pub(crate) outline: Vec<(DVec2, DVec2)>,
    /// The same area in pieces.
    pub(crate) strips: Vec<Strip>,
    pub(crate) course: Course,
    /// On a ground plan timber is solid black, thin layers show both faces, and what has no known material is empty.
    pub(crate) is_ground: bool,
}

fn turned(way: DVec2, degrees: f64) -> DVec2 {
    DVec2::from_angle(degrees.to_radians()).rotate(way)
}

impl Face {
    pub(crate) fn fill(&self) -> Fill {
        let area = self.strips.iter().map(Strip::area).sum();
        let girth = self.outline.iter().map(|(a, b)| a.distance(*b)).sum();
        let narrow = narrow_side(area, girth);
        let course = &self.course;
        let solid = match course.filling {
            Filling::Metal | Filling::Membrane => SOLID_METAL,
            _ => SOLID,
        };
        let mut fill = Fill::default();
        if course.is_planned && narrow >= solid {
            let slant = DVec2::splat(FRAC_1_SQRT_2);
            fill.lines = self.ruled(slant, PLANNED, 0.0);
            fill.lines.extend(self.ruled(slant.perp(), PLANNED, 0.0));
            return fill;
        }
        let is_timber = matches!(course.filling, Filling::Timber | Filling::Glued);
        let is_black = if self.is_ground && !course.is_planned {
            is_timber
        } else {
            narrow < solid
        };
        if is_black {
            fill.solids = self.strips.iter().map(|strip| strip.0).collect();
            return fill;
        }
        if narrow < LEAST || self.is_ground && course.filling == Filling::Other {
            return fill;
        }
        // Lines slant by 45 degrees to the edges of the paper.
        let slant = DVec2::splat(FRAC_1_SQRT_2);
        let (slant, other) = if course.slants_left {
            (slant.perp(), slant)
        } else {
            (slant, slant.perp())
        };
        fill.lines = match course.filling {
            _ if self.strips.len() > MOST_STRIPS => self.ruled(slant, 2.2, 0.0),
            Filling::Timber if course.is_across => self.ruled(slant, END_GRAIN, 0.0),
            Filling::Timber => self.long_grain(),
            Filling::Glued => self.glued(slant),
            Filling::Sheet if course.thickness > 0.0 => {
                let lean = if course.slants_left { 77.0 } else { 103.0 };
                let spacing = (course.thickness / 2.0).clamp(1.2, 2.4);
                self.ruled(turned(course.along, lean), spacing, 0.0)
            }
            // Opened in its own plane.
            Filling::Sheet => self.ruled(other, 3.0, 0.0),
            Filling::Gypsum => {
                fill.dots = self.dots(area);
                Vec::new()
            }
            Filling::Insulation => self.waves(area),
            Filling::Mineral => {
                let mut lines = self.ruled(slant, 3.6, 0.0);
                lines.extend(broken(&self.ruled(slant, 3.6, 1.8), slant, 1.7, 0.9));
                lines
            }
            Filling::Covering => {
                let mut lines = self.ruled(slant, 2.6, 0.0);
                lines.extend(self.ruled(other, 2.6, 0.0));
                lines
            }
            Filling::Metal => {
                let mut lines = self.ruled(slant, 2.4, 0.0);
                lines.extend(self.ruled(slant, 2.4, 0.5));
                lines
            }
            Filling::Glass => self.strokes(area, slant),
            // Steeper than wood.
            Filling::Membrane | Filling::Other => {
                let steep = if course.slants_left { 115.0 } else { 65.0 };
                self.ruled(turned(DVec2::X, steep), 2.6, 0.0)
            }
        };
        fill
    }

    /// Lines in a direction with this distance; `phase` is the place of one of them.
    fn ruled(&self, way: DVec2, spacing: f64, phase: f64) -> Vec<Vec<DVec2>> {
        let lines = hatch(&self.outline, way, spacing, phase);
        lines
            .into_iter()
            .flatten()
            .map(|(a, b)| vec![a, b])
            .collect()
    }

    /// Lines along the grain, every second one broken. They divide the width evenly, so that none runs along
    /// an edge.
    fn long_grain(&self) -> Vec<Vec<DVec2>> {
        let way = self.course.along;
        let across = self.outline.iter().map(|(a, _)| a.dot(way.perp()));
        let (low, high) = across.fold((f64::MAX, f64::MIN), |(low, high), at| {
            (low.min(at), high.max(at))
        });
        // An even number of strips, so that the full lines do not lie on the edges.
        let pairs = ((high - low) / (2.0 * LONG_GRAIN)).round().max(1.0);
        let each = ((high - low) / (2.0 * pairs)).max(0.1);
        let mut lines = self.ruled(way, 2.0 * each, low + each);
        let mut others = self.ruled(way, 2.0 * each, low);
        others.retain(|line| {
            let at = line.first().map_or(low, |at| at.dot(way.perp()));
            at > low + 0.5 * each && at < high - 0.5 * each
        });
        lines.extend(broken(&others, way, 14.0, 1.6));
        lines
    }

    /// Glued timber: the joints between the lamellas are full lines. Between them the lines slant the other way
    /// from lamella to lamella, or run broken along the grain.
    fn glued(&self, slant: DVec2) -> Vec<Vec<DVec2>> {
        let course = &self.course;
        // Opened in the plane of a lamella, none of the joints shows.
        let shown = LEAST_LAMELLA..1e6;
        let ramp = course.lamellas.filter(|ramp| shown.contains(&ramp.each()));
        let Some(ramp) = ramp else {
            return if course.is_across {
                self.ruled(slant, END_GRAIN, 0.0)
            } else {
                self.long_grain()
            };
        };
        let (way, each) = (ramp.way.normalize_or(DVec2::Y), ramp.each());
        // Lines that stand at the same height in every lamella, for `share` = 0 on its lower face.
        let level = |share: f64| self.ruled(-way.perp(), each, (share - ramp.start) * each);
        let is_inside = |line: &Vec<DVec2>| {
            let ends = line.first().zip(line.last());
            ends.is_some_and(|(a, b)| {
                let middle = a.midpoint(*b);
                self.holds(middle + way * 0.3) && self.holds(middle - way * 0.3)
            })
        };
        let mut lines = level(0.0);
        lines.retain(is_inside);
        if course.is_across {
            lines.extend(self.herringbone(ramp));
        } else {
            let count = (each / LONG_GRAIN).round().max(1.0);
            for (_, at) in places(1.0, count, 1.0).filter(|(_, at)| *at < count) {
                lines.extend(broken(&level(at / count), course.along, 14.0, 1.6));
            }
        }
        lines
    }

    /// Lines that slant the other way from lamella to lamella.
    fn herringbone(&self, ramp: Ramp) -> Vec<Vec<DVec2>> {
        let mut lines = Vec::new();
        for (parity, degrees) in [(0.0, 45.0), (1.0, -45.0)] {
            let flip = if self.course.slants_left {
                -degrees
            } else {
                degrees
            };
            for (a, b) in hatch(
                &self.outline,
                turned(ramp.way.normalize_or(DVec2::Y), flip),
                END_GRAIN,
                0.0,
            )
            .into_iter()
            .flatten()
            {
                let (from, to) = (ramp.at(a), ramp.at(b));
                let (low, high) = (from.min(to), from.max(to));
                let share = |at: f64| (at.clamp(low, high) - from) / (to - from);
                // The lamellas of this parity that the line runs through.
                for (_, lamella) in places((low - parity) / 2.0, (high - parity) / 2.0, 1.0) {
                    let lamella = 2.0 * lamella + parity;
                    let ends = [lamella, lamella + 1.0].map(|at| a.lerp(b, share(at)));
                    if ends[0].distance(ends[1]) > 0.1 {
                        lines.push(ends.to_vec());
                    }
                }
            }
        }
        lines
    }

    /// Dots, one in each square of a grid and never quite in its middle.
    fn dots(&self, area: f64) -> Vec<(DVec2, [DVec2; 4])> {
        const RADIUS: f64 = 0.17;
        let cell = (area / MOST_MARKS).sqrt().max(1.5);
        let (low, high) = self.extent();
        let ways = [DVec2::X, DVec2::Y, DVec2::NEG_X, DVec2::NEG_Y];
        let mut dots = Vec::new();
        for (row, y) in places(low.y, high.y, cell) {
            for (column, x) in places(low.x, high.x, cell) {
                let share = |factor: f64| {
                    let mixed = (column * 12.9898 + row * 78.233 + factor).sin() * 43_758.545;
                    mixed - mixed.floor() - 0.5
                };
                let at = DVec2::new(x, y) + DVec2::new(share(0.0), share(4.1)) * 0.5 * cell;
                if ways.iter().all(|way| self.holds(at + *way * 0.45)) {
                    dots.push((at, ways.map(|way| at + way * RADIUS)));
                }
            }
        }
        dots
    }

    /// A wave from face to face of the layer, or rows of them.
    fn waves(&self, area: f64) -> Vec<Vec<DVec2>> {
        let course = &self.course;
        let (along, across) = (course.along, course.along.perp());
        let reach = |way: DVec2| {
            let places = self
                .outline
                .iter()
                .map(|(a, _)| (*a - course.middle).dot(way));
            places.fold((f64::MAX, f64::MIN), |(low, high), at| {
                (low.min(at), high.max(at))
            })
        };
        let (from, to) = reach(along);
        let (row, rows) = if course.thickness > 0.0 {
            (course.thickness, vec![0.0])
        } else {
            let row = (area / 100.0).sqrt().clamp(5.0, 20.0);
            let (low, high) = reach(across);
            (row, places(low, high, row).map(|(_, at)| at).collect())
        };
        // Thin and long, the wave gets longer instead of having any number of turns.
        let length = (0.65 * row).max((to - from) / MOST_MARKS);
        let step = length / 24.0;
        let wave = |middle: f64| {
            let line = places(from, to + step, step).map(|(_, x)| {
                let rise = (TAU * x / length).sin();
                // Rounder at its ends than a sine.
                let rise = rise * (1.36 - 0.36 * rise * rise);
                course.middle + along * x + across * (middle + 0.44 * row * rise)
            });
            self.within(&line.collect::<Vec<_>>())
        };
        rows.into_iter().flat_map(wave).collect()
    }

    /// Groups of three short slanting strokes with much room between them.
    fn strokes(&self, area: f64, slant: DVec2) -> Vec<Vec<DVec2>> {
        let course = &self.course;
        let cell = (area / MOST_MARKS).sqrt().max(7.0);
        let (along, across) = (course.along, course.along.perp());
        let (low, high) = self.extent();
        let (middle, reach) = (
            low.midpoint(high) - course.middle,
            (high - low).length() / 2.0,
        );
        let most = if course.thickness > 0.0 {
            (0.3 * cell).min(0.36 * course.thickness)
        } else {
            0.3 * cell
        };
        // `most` is meant across the layer.
        let steep = slant.dot(across).abs().max(0.3);
        let around = |way: DVec2| places(middle.dot(way) - reach, middle.dot(way) + reach, cell);
        let mut lines = Vec::new();
        for (row, y) in around(across) {
            let shift = if row % 2.0 == 0.0 { 0.0 } else { 0.5 * cell };
            for (_, x) in around(along) {
                let at = course.middle + along * (x + shift) + across * y;
                for (off, share) in [(-0.6, 0.6), (0.0, 1.0), (0.6, 0.6)] {
                    let place = at + slant.perp() * off;
                    let half = slant * (most * share / steep);
                    lines.extend(self.within(&[place - half, place + half]));
                }
            }
        }
        lines
    }

    fn extent(&self) -> (DVec2, DVec2) {
        let corners = self.outline.iter().map(|(a, _)| *a);
        corners.fold((DVec2::MAX, DVec2::MIN), |(low, high), at| {
            (low.min(at), high.max(at))
        })
    }

    fn holds(&self, place: DVec2) -> bool {
        self.strips.iter().any(|strip| strip.holds(place))
    }

    /// The stretches of a line that lie in the face.
    fn within(&self, line: &[DVec2]) -> Vec<Vec<DVec2>> {
        stretches(line, |a, b| {
            let spans = self.strips.iter().filter_map(|strip| strip.span(a, b));
            united(spans.collect(), 1e-6)
        })
    }
}

/// The multiples of a length from the last one before `low` to the first one after `high`, with their numbers.
fn places(low: f64, high: f64, each: f64) -> impl Iterator<Item = (f64, f64)> {
    let (first, last) = ((low / each).floor(), (high / each).ceil());
    let numbers = std::iter::successors(Some(first), |number| Some(number + 1.0));
    let numbers = numbers.take_while(move |number| *number <= last);
    numbers
        .take(100_000)
        .map(move |number| (number, number * each))
}

/// Straight lines in one direction as strokes with gaps between them. From line to line the gaps move on.
fn broken(lines: &[Vec<DVec2>], way: DVec2, stroke: f64, gap: f64) -> Vec<Vec<DVec2>> {
    let period = stroke + gap;
    let mut out = Vec::new();
    for (a, b) in lines
        .iter()
        .filter_map(|line| line.first().zip(line.last()))
    {
        let (from, to) = (a.dot(way).min(b.dot(way)), a.dot(way).max(b.dot(way)));
        let height = a.dot(way.perp());
        let shift = (height * 0.41).rem_euclid(1.0) * period;
        for (_, at) in places(from - period, to, period) {
            let (start, end) = ((at + shift).max(from), (at + shift + stroke).min(to));
            if end - start > 0.3 {
                out.push(
                    [start, end]
                        .map(|at| way.perp() * height + way * at)
                        .to_vec(),
                );
            }
        }
    }
    out
}
