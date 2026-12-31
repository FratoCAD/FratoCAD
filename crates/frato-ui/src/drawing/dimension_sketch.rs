//! What a dimension will look like, while its points are clicked. It is drawn from the sheet alone and is only a look:
//! the numbers on the plan come from the parts.

use frato_command::{DrawnCircle, DrawnNumber, DrawnView, Language};
use frato_geom::{DVec2, DVec3};
use serde_json::Value;

use super::Place;
use super::dimension::Asked;
use super::{tools_own, tools_sketch};
use crate::format;
use crate::input::vector;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum So {
    Full,
    Dashed,
}

/// Everything on the paper.
#[derive(Debug, Default, PartialEq)]
pub(super) struct Sketch {
    pub lines: Vec<(Vec<Place>, So)>,
    /// The points that were clicked.
    pub points: Vec<Place>,
    pub texts: Vec<(Place, String)>,
}

/// The language, and how the plan writes a number.
type Writes<'a> = (Language, &'a mut dyn FnMut(DrawnNumber) -> String);

/// Places closer than this along a line are one, in mm of the model.
const SAME_PLACE: f64 = 0.1;
/// Points that differ by less than this in one direction can only be measured in the other one, in mm of the model.
const NO_SIZE: f64 = 1e-3;
/// In so many pieces an arc is drawn.
const PIECES: u8 = 24;

impl Sketch {
    /// With the pointer at `to`.
    pub fn of(asked: &Asked, view: &DrawnView, to: Place, (language, number): Writes<'_>) -> Self {
        let answer = |name: &str| asked.params.get(name);
        let list = answer("points").and_then(Value::as_array);
        let all = list.into_iter().flatten().chain(answer("at"));
        let world: Vec<DVec3> = all.filter_map(vector).collect();
        let on_paper = |at: &DVec3| DVec2::from_array(view.to_paper(at.to_array()));
        let points: Vec<DVec2> = world.iter().map(on_paper).collect();
        if tools_own::is_drawn(asked.command) {
            return tools_sketch::drawn(asked, view, &points, to, language);
        }
        let to = DVec2::from_array(to);
        let mut sketch = Self {
            points: points.iter().map(DVec2::to_array).collect(),
            ..Self::default()
        };
        if asked.name != "through" {
            if let Some(last) = points.last() {
                sketch.line(&[*last, to], So::Dashed);
            }
            let clicked = points.windows(2);
            clicked.for_each(|pair| sketch.line(pair, So::Dashed));
            return sketch;
        }
        let word = |name: &str| answer(name).and_then(Value::as_str);
        match asked.command {
            "drawing.dimension" => {
                let is_overall = word("kind") == Some("overall");
                sketch.dimension(&points, to, (word("along"), is_overall), (view, number));
            }
            "drawing.angle" => {
                let is_plumb = word("against") == Some("plumb");
                sketch.angle(&points, to, is_plumb, language);
            }
            "drawing.diameter" => {
                sketch.pointer(&points, to);
                // The point is its middle or lies on its rim.
                let at = points.first().copied().unwrap_or(to);
                let off = |circle: &DrawnCircle| {
                    let way = at.distance(DVec2::from_array(circle.middle));
                    way.min((way - circle.radius).abs())
                };
                let drawn = view.circles.iter().filter(|circle| circle.radius > 0.0);
                let near = drawn.min_by(|a, b| off(a).total_cmp(&off(b)));
                if let Some(circle) = near.filter(|circle| off(circle) < 0.1) {
                    let diameter = 2.0 * circle.radius * view.scale;
                    let text = number(DrawnNumber::Round(diameter));
                    sketch.texts.push((to.to_array(), text));
                }
            }
            "drawing.level" => {
                sketch.pointer(&points, to);
                let ([left, right], tip) = ([-1.5, 1.5], to);
                let corner = |x: f64| tip + DVec2::new(x, 2.6);
                sketch.line(&[tip, corner(left), corner(right), tip], So::Full);
                if let Some(point) = world.first() {
                    let above = tip + DVec2::new(0.0, 3.0);
                    let text = number(DrawnNumber::Height(point.z));
                    sketch.texts.push((above.to_array(), text));
                }
            }
            _ => {}
        }
        sketch
    }

    pub(super) fn line(&mut self, points: &[DVec2], so: So) {
        let points = points.iter().map(DVec2::to_array).collect();
        self.lines.push((points, so));
    }

    fn pointer(&mut self, points: &[DVec2], to: DVec2) {
        if let Some(point) = points.first() {
            self.line(&[*point, to], So::Full);
        }
    }

    fn dimension(
        &mut self,
        points: &[DVec2],
        to: DVec2,
        (along, is_overall): (Option<&str>, bool),
        (view, number): (&DrawnView, &mut dyn FnMut(DrawnNumber) -> String),
    ) {
        let Some([along, out]) = ways(points, to, along, view.scale) else {
            return;
        };
        // On the paper something can be left out between two points.
        let length_of = |from: DVec2, to: DVec2| {
            let way = view.way(from.to_array(), to.to_array());
            DVec2::from_array(way).dot(along)
        };
        let mut feet: Vec<(f64, DVec2)> = points.iter().map(|at| (at.dot(along), *at)).collect();
        feet.sort_by(|one, other| one.0.total_cmp(&other.0));
        feet.dedup_by(|next, kept| length_of(kept.1, next.1) < SAME_PLACE);
        if is_overall && feet.len() > 2 {
            let last = feet.pop();
            feet.truncate(1);
            feet.extend(last);
        }
        let on_line = |at: DVec2| at + out * (to - at).dot(out);
        for (_, at) in &feet {
            self.line(&[*at, on_line(*at)], So::Full);
        }
        for ((_, at), (_, other)) in feet.iter().zip(feet.iter().skip(1)) {
            let (from_line, to_line) = (on_line(*at), on_line(*other));
            self.line(&[from_line, to_line], So::Full);
            let length = number(DrawnNumber::Length(length_of(*at, *other)));
            self.texts
                .push((from_line.midpoint(to_line).to_array(), length));
        }
    }

    fn angle(&mut self, points: &[DVec2], to: DVec2, is_plumb: bool, language: Language) {
        let Some((tip, [mut one, mut other])) = corner(points, is_plumb) else {
            return;
        };
        let way = to - tip;
        let turn = one.perp_dot(other);
        if points.len() != 3 && turn != 0.0 {
            // The one of the angles in which the pointer is.
            let is_back = [
                way.perp_dot(other) / turn < 0.0,
                one.perp_dot(way) / turn < 0.0,
            ];
            one = if is_back[0] { -one } else { one };
            other = if is_back[1] { -other } else { other };
        }
        let (turn, radius) = (one.angle_to(other), way.length());
        let at = |share: f64| tip + one.rotate(DVec2::from_angle(turn * share)) * radius;
        let arc = (0..=PIECES).map(|piece| at(f64::from(piece) / f64::from(PIECES)));
        self.line(&arc.collect::<Vec<_>>(), So::Full);
        self.line(&[tip, at(0.0)], So::Dashed);
        self.line(&[tip, at(1.0)], So::Dashed);
        let text = format::decimal(turn.abs().to_degrees(), 1, language);
        let text = format!("{text}°");
        self.texts.push((at(0.5).to_array(), text));
    }
}

/// The way that is measured along and the one aside, as the session takes them if nobody says: a line over or under the
/// points measures level, one beside them upright.
fn ways(points: &[DVec2], to: DVec2, along: Option<&str>, scale: f64) -> Option<[DVec2; 2]> {
    let (first, last) = (*points.first()?, *points.last()?);
    let (level, upright) = ([DVec2::X, DVec2::Y], [DVec2::Y, DVec2::X]);
    Some(match along {
        Some("level") => level,
        Some("upright") => upright,
        Some("straight") => {
            let along = (last - first).try_normalize()?;
            [along, along.perp()]
        }
        Some("square") => {
            let edge = (*points.get(1)? - first).try_normalize()?;
            [edge.perp(), edge]
        }
        _ => {
            let low = points.iter().fold(first, |low, at| low.min(*at));
            let high = points.iter().fold(first, |high, at| high.max(*at));
            let size = high - low;
            // How far the line lies outside of the points on each side.
            let beyond = (low - to).max(to - high).max(DVec2::ZERO);
            let is_flat = size.min_element() * scale < NO_SIZE;
            let is_level = if is_flat || beyond == DVec2::ZERO {
                size.x >= size.y
            } else {
                beyond.y >= beyond.x
            };
            if is_level { level } else { upright }
        }
    })
}

/// The tip of an angle and both ways from it.
fn corner(points: &[DVec2], is_plumb: bool) -> Option<(DVec2, [DVec2; 2])> {
    let way = |from: DVec2, to: DVec2| (to - from).try_normalize();
    Some(match *points {
        [a, b] => {
            let against = if is_plumb { DVec2::Y } else { DVec2::X };
            (a, [against, way(a, b)?])
        }
        [a, tip, b] => (tip, [way(tip, a)?, way(tip, b)?]),
        [a, b, c, d] => {
            let ways = [way(a, b)?, way(c, d)?];
            let turn = ways[0].perp_dot(ways[1]);
            if turn.abs() < 1e-3 {
                return None;
            }
            (a + ways[0] * ((c - a).perp_dot(ways[1]) / turn), ways)
        }
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn the_numbers_of_a_sketch_are_those_that_the_command_will_write() {
        // A view at 1:20 with its lower left corner at the origin of the world.
        let view = DrawnView {
            scale: 20.0,
            low: [100.0, 100.0],
            high: [200.0, 250.0],
            right: [1.0, 0.0, 0.0],
            up: [0.0, 0.0, 1.0],
            // A hole of 14 mm at x = 30 and z = 600.
            circles: vec![DrawnCircle {
                middle: [101.5, 130.0],
                radius: 0.35,
            }],
            ..DrawnView::default()
        };
        // Up by 1000 over 1000 · √3, so 30°.
        let edge = json!([[0, 0, 0], [1_732.050_807_568_877, 0, 1000]]);
        let chain = json!([[1250, 0, 0], [0, 0, 0], [625, 0, 40]]);
        let cases = [
            (
                "drawing.dimension",
                json!({"points": chain}),
                [130.0, 80.0],
                vec!["625", "625"],
            ),
            (
                "drawing.dimension",
                json!({"points": chain, "kind": "overall"}),
                [130.0, 80.0],
                vec!["1250"],
            ),
            // Over the points level, beside them upright.
            (
                "drawing.dimension",
                json!({"points": edge}),
                [130.0, 190.0],
                vec!["1732"],
            ),
            (
                "drawing.dimension",
                json!({"points": edge}),
                [80.0, 120.0],
                vec!["1000"],
            ),
            (
                "drawing.dimension",
                json!({"points": edge, "along": "straight"}),
                [130.0, 190.0],
                vec!["2000"],
            ),
            (
                "drawing.angle",
                json!({"points": edge}),
                [140.0, 110.0],
                vec!["30°"],
            ),
            // To the left of the tip it is what is missing to 180°, and against the plumb line to 90°.
            (
                "drawing.angle",
                json!({"points": edge}),
                [90.0, 120.0],
                vec!["150°"],
            ),
            (
                "drawing.angle",
                json!({"points": edge, "against": "plumb"}),
                [105.0, 140.0],
                vec!["60°"],
            ),
            (
                "drawing.level",
                json!({"at": [0, 0, 2860]}),
                [130.0, 243.0],
                vec!["height 2860"],
            ),
            // The corner of a post and its hole, 30 aside and 600 up. A line 400 below and 100 beside them lies below.
            (
                "drawing.dimension",
                json!({"points": [[0, 0, 0], [30, 0, 600]]}),
                [106.5, 80.0],
                vec!["30"],
            ),
            (
                "drawing.diameter",
                json!({"at": [30, 0, 600]}),
                [110.0, 140.0],
                vec!["round 14"],
            ),
        ];
        for (command, params, to, wanted) in cases {
            let what = format!("{command} {params}");
            let asked = Asked {
                command,
                name: "through",
                params,
            };
            let mut number = |number| match number {
                DrawnNumber::Length(value) => format!("{value:.0}"),
                DrawnNumber::Height(value) => format!("height {value:.0}"),
                DrawnNumber::Round(value) => format!("round {value:.0}"),
            };
            let sketch = Sketch::of(&asked, &view, to, (Language::German, &mut number));
            let texts = sketch.texts.iter().map(|(_, text)| text.as_str());
            assert_eq!(texts.collect::<Vec<_>>(), wanted, "{what}");
        }
    }
}
