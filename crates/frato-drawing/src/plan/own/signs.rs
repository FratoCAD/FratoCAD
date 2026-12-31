//! Angles, diameters and heights.

use frato_geom::{DVec2, DVec3};

use super::super::block::{HEIGHT_BEND, TRIANGLE, triangle, turn_between};
use super::{Own, Spot, Unit, ValueText, Waiting, half_of};
use crate::canvas::Canvas;
use crate::chain::FIGURE;
use crate::figures::{Figures, metres};
use crate::sheet::{Language, LineKind};
use crate::things::{Moves, Named, ThingKind};
use crate::words::number;

/// Edges that go apart by less than this have no angle that could be drawn, as the sine of it.
const PARALLEL: f64 = 1e-4;
/// The tip of an angle lies at most this far from its value, in mm on the paper.
const FARTHEST_TIP: f64 = 2000.0;
/// From the end of an edge to the line that continues it.
const APART: f64 = 0.7;
/// Heights closer to zero than this are zero.
const NO_HEIGHT: f64 = 0.05;

/// What an angle lies between. The points are in the world.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum OwnLegs {
    /// The level and an edge.
    Level([DVec3; 2]),
    /// The plumb line and an edge.
    Plumb([DVec3; 2]),
    Edges([[DVec3; 2]; 2]),
    /// A point on one side, the tip, and a point on the other side.
    Points([DVec3; 3]),
}

#[derive(Debug, Clone, PartialEq)]
pub struct OwnAngle {
    pub legs: OwnLegs,
    /// Which of the angles between two lines it is: whether each side goes against its direction. It does not count
    /// for [`OwnLegs::Points`].
    pub against: [bool; 2],
    /// From the tip to the arc, on the paper.
    pub radius: f64,
    pub text: ValueText,
}

impl OwnLegs {
    /// The tip and the ways of both sides, of points that lie in a plane already. None without an angle.
    pub fn corner(&self, flat: impl Fn(DVec3) -> DVec2) -> Option<(DVec2, [DVec2; 2])> {
        let way = |[from, to]: [DVec3; 2]| (flat(to) - flat(from)).try_normalize();
        let (tip, ways) = match *self {
            Self::Level(edge) => (flat(edge[0]), [DVec2::X, way(edge)?]),
            Self::Plumb(edge) => (flat(edge[0]), [DVec2::Y, way(edge)?]),
            Self::Points([a, tip, b]) => (flat(tip), [way([tip, a])?, way([tip, b])?]),
            Self::Edges([a, b]) => {
                let ways = [way(a)?, way(b)?];
                let turn = ways[0].perp_dot(ways[1]);
                if turn.abs() < PARALLEL {
                    return None;
                }
                let share = (flat(b[0]) - flat(a[0])).perp_dot(ways[1]) / turn;
                (flat(a[0]) + ways[0] * share, ways)
            }
        };
        let is_open = ways[0].perp_dot(ways[1]).abs() >= PARALLEL;
        // Two sides that go straight on have an angle, two that lie on each other have none.
        (is_open || matches!(self, Self::Points(_)) && ways[0].dot(ways[1]) < 0.0)
            .then_some((tip, ways))
    }

    /// The edge that is drawn already along each side, as places from the tip on.
    fn drawn(&self, flat: impl Fn(DVec3) -> DVec2) -> [Option<[DVec2; 2]>; 2] {
        let flat = |edge: [DVec3; 2]| Some(edge.map(&flat));
        match *self {
            Self::Level(edge) | Self::Plumb(edge) => [None, flat(edge)],
            Self::Points([a, tip, b]) => [flat([tip, a]), flat([tip, b])],
            Self::Edges([a, b]) => [flat(a), flat(b)],
        }
    }
}

impl OwnAngle {
    /// The tip and both sides of the angle that is meant.
    pub fn sides(&self, flat: impl Fn(DVec3) -> DVec2) -> Option<(DVec2, [DVec2; 2])> {
        let (tip, [a, b]) = self.legs.corner(flat)?;
        let turned = |way: DVec2, is_against: bool| if is_against { -way } else { way };
        let [first, second] = self.against;
        Some(match self.legs {
            OwnLegs::Points(_) => (tip, [a, b]),
            _ => (tip, [turned(a, first), turned(b, second)]),
        })
    }

    pub(super) fn draw(
        &self,
        canvas: &mut Canvas<'_>,
        own: &Own,
        spot: Spot<'_>,
    ) -> Option<Vec<Waiting>> {
        let see = |point: DVec3| spot.see(point);
        let (tip, sides) = if spot.block.broken().is_some() {
            // On the paper an edge across a break rises in another way than it does.
            let (tip, sides) = self.sides(|point| spot.flat(point))?;
            (spot.block.place(spot.at, tip), sides)
        } else {
            self.sides(see)?
        };
        let radius = self.radius * spot.zoom;
        if tip.distance(spot.at) > FARTHEST_TIP * spot.zoom || radius <= 0.0 {
            return None;
        }
        let turn = sides[0].angle_to(sides[1]);
        let thing = canvas.begin_own(own.id, ThingKind::OwnAngle, Moves::Freely, &own.parts);
        for (side, edge) in sides.into_iter().zip(self.legs.drawn(see)) {
            // What is no edge of a part is drawn from the tip, and an edge that ends before the arc goes on up to it.
            let (from, to) = match edge {
                None => (0.0, radius + 2.0),
                Some(ends) => {
                    let [a, b] = ends.map(|at| (at - tip).dot(side));
                    let (low, high) = (a.min(b), a.max(b));
                    if radius > high {
                        (high.max(0.0) + APART, radius + 1.5)
                    } else {
                        (radius - 1.5, low - APART)
                    }
                }
            };
            if to - from > 0.3 {
                let ends = [from, to].map(|at| tip + side * at);
                canvas.line(LineKind::Dimension, ends.to_vec());
            }
        }
        turn_between(canvas, tip, sides, radius);
        let points = match self.legs {
            OwnLegs::Level(edge) | OwnLegs::Plumb(edge) => edge.map(see).to_vec(),
            OwnLegs::Edges(edges) => edges.as_flattened().iter().map(|at| see(*at)).collect(),
            OwnLegs::Points(points) => points.map(see).to_vec(),
        };
        canvas.measured(thing, points);
        let text = self.text.angle(turn, spot.language);
        let half = half_of(canvas, &text);
        let half_turn = turn / 2.0;
        let way = |share: f64| sides[0].rotate(DVec2::from_angle(half_turn * (1.0 + share)));
        let place = |share: f64, beyond: f64| {
            let way = way(share);
            tip + way * (radius + beyond * (half.dot(way.abs()) + 0.9))
        };
        let places = [
            place(0.0, 1.0),
            place(0.4, 1.0),
            place(-0.4, 1.0),
            place(0.0, -1.0),
            place(1.3, 1.0),
            place(-1.3, 1.0),
        ];
        let name = Named::plain("value");
        let value = canvas.add_in(thing, ThingKind::Figure, Moves::Freely, name);
        let on_arc = tip + way(0.0) * radius;
        Some(vec![Waiting::At(
            places.to_vec(),
            on_arc,
            text,
            [thing, value],
        )])
    }
}

/// The diameter or the radius of what is round.
#[derive(Debug, Clone, PartialEq)]
pub struct OwnRound {
    /// Its middle in the world.
    pub at: DVec3,
    pub diameter: f64,
    pub is_radius: bool,
    /// From the middle to that of the text, on the paper.
    pub place: DVec2,
    pub text: ValueText,
}

impl OwnRound {
    pub(super) fn draw(
        &self,
        canvas: &mut Canvas<'_>,
        own: &Own,
        spot: Spot<'_>,
    ) -> Option<Vec<Waiting>> {
        let middle = spot.see(self.at);
        let radius = self.diameter / 2.0 / spot.block.scale;
        let thing = canvas.begin_own(own.id, ThingKind::OwnRound, Moves::Freely, &own.parts);
        canvas.measured(thing, vec![middle]);
        let text = self
            .text
            .round(self.diameter, self.is_radius, spot.language);
        let half = half_of(canvas, &text);
        let place = middle + self.place * spot.zoom;
        let way = (place - middle).normalize_or(DVec2::X);
        let rim = middle + way * radius;
        let exit = (half / way.abs().max(DVec2::splat(1e-9))).min_element() + 0.6;
        let end = place.distance(middle) - exit;
        let start = if self.is_radius { 0.0 } else { radius };
        if (end - start).abs() > 0.3 {
            let line = [start, end].map(|at| middle + way * at);
            canvas.line(LineKind::Dimension, line.to_vec());
        }
        // The arrow comes to the rim from where the line is.
        let is_inside = self.is_radius || end < radius;
        canvas.arrow(rim, if is_inside { way } else { -way });
        canvas.clear(place - half - 0.3, place + half + 0.3);
        canvas.text_middle(place, false, &text);
        Some(Vec::new())
    }
}

/// The height of a point over the zero of the building.
#[derive(Debug, Clone, PartialEq)]
pub struct OwnLevel {
    pub at: DVec3,
    /// From the point to the tip of the triangle, on the paper.
    pub place: DVec2,
    /// The height that counts as zero, if it is another one than [`PlanInput::zero`](crate::PlanInput::zero).
    pub zero: Option<f64>,
    pub text: ValueText,
}

/// A height with its sign, in metres unless something else is asked for.
fn height(value: f64, text: &ValueText, plan: super::Writing, language: Language) -> String {
    let writing = text.writing.or(plan);
    let is_zero = value.abs() < NO_HEIGHT;
    let sign = match value {
        _ if is_zero => "±",
        value if value > 0.0 => "+",
        _ => "–",
    };
    let value = if is_zero { 0.0 } else { value.abs() };
    let written = match writing.unit {
        None if writing.step.is_none() => metres(value, language),
        None => {
            let unit = Some(Unit::Metres);
            let writing = super::Writing { unit, ..writing };
            writing.length(value, 1, Figures::Metres, language)
        }
        Some(_) => writing.length(value, 1, Figures::Metres, language),
    };
    let written = text.told(written, plan.unit.or(Some(Unit::Metres)));
    text.around(&format!("{sign}{written}"))
}

impl ValueText {
    /// An angle in radians, written in degrees as on a dimension arc.
    pub fn angle(&self, turn: f64, language: Language) -> String {
        let value = number(turn.abs().to_degrees(), 1, language);
        self.around(&format!("{value}°"))
    }

    /// The height of a point over the zero of the building, as a height mark writes it.
    pub fn height(&self, over_zero: f64, plan: super::Writing, language: Language) -> String {
        height(over_zero, self, plan, language)
    }

    /// The size of something round. That of a hole is that of the drill, also where lengths are in metres.
    pub fn round(&self, diameter: f64, is_radius: bool, language: Language) -> String {
        let (sign, value) = if is_radius {
            ("R", diameter / 2.0)
        } else {
            ("Ø", diameter)
        };
        let value = (self.writing).length(value, 1, Figures::Millimetres, language);
        let value = self.told(value, Some(Unit::Millimetres));
        self.around(&format!("{sign}{value}"))
    }
}

impl OwnLevel {
    pub(super) fn draw(
        &self,
        canvas: &mut Canvas<'_>,
        own: &Own,
        spot: Spot<'_>,
    ) -> Option<Vec<Waiting>> {
        let frame = spot.block.frame;
        if !frame.picture.is_elevation() {
            return None;
        }
        let from = spot.see(self.at);
        let tip = from + self.place * spot.zoom;
        let value = self.at.z - self.zero.or(frame.zero).unwrap_or(0.0);
        let text = height(value, &self.text, frame.writing, spot.language);
        let thing = canvas.begin_own(own.id, ThingKind::OwnLevel, Moves::Freely, &own.parts);
        canvas.measured(thing, vec![from]);
        let is_left = tip.x < from.x;
        let side = if is_left { -1.0 } else { 1.0 };
        let level = |x: f64| DVec2::new(x, tip.y);
        let width = canvas.faces.width(&text, FIGURE, false);
        let bend = tip.x - side * (1.0 + TRIANGLE * 0.6);
        let end = tip.x + side * (TRIANGLE * 1.4 + width);
        let is_level = (tip.y - from.y).abs() < 0.3;
        // Level away from the point, and bent only as far as there is room for that.
        let turn = bend - side * HEIGHT_BEND;
        let mut line = vec![from];
        if is_level {
            line = vec![level(if (bend - from.x) * side > 0.7 {
                from.x + side * 0.7
            } else {
                bend
            })];
        } else if (turn - from.x) * side > 0.7 {
            line = vec![from + DVec2::X * side * 0.7, DVec2::new(turn, from.y)];
        }
        if !is_level {
            line.push(level(bend));
        }
        line.push(level(end));
        canvas.line_from(LineKind::Dimension, line, &[None]);
        triangle(canvas, tip, is_left, &text);
        Some(Vec::new())
    }
}
