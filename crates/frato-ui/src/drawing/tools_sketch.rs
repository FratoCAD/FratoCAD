//! What a line, a shape, a face or a note will look like while its points are clicked, with the lengths that one wants to
//! know meanwhile.

use frato_command::{DrawnView, Language};
use frato_geom::DVec2;

use super::Place;
use super::dimension::Asked;
use super::dimension_sketch::{Sketch, So};
use crate::format;

/// In so many pieces a circle or an arc is drawn.
const PIECES: u8 = 48;

/// `points` are those that were clicked, on the paper, and `to` is the pointer.
pub(super) fn drawn(
    asked: &Asked,
    view: &DrawnView,
    points: &[DVec2],
    to: Place,
    language: Language,
) -> Sketch {
    let to = DVec2::from_array(to);
    let mut sketch = Sketch {
        points: points.iter().map(DVec2::to_array).collect(),
        ..Sketch::default()
    };
    let Some((first, last)) = points.first().zip(points.last()) else {
        return sketch;
    };
    // On the paper something can be left out between two points.
    let way = |from: DVec2, to: DVec2| DVec2::from_array(view.way(from.to_array(), to.to_array()));
    let length = |own: f64| format::decimal(own, 0, language);
    let mut say = |at: DVec2, text: String| sketch.texts.push((at.to_array(), text));
    let form = asked.params.get("form").and_then(|form| form.as_str());
    let line: Vec<DVec2> = match (asked.command, form) {
        ("drawing.line" | "drawing.area" | "drawing.note" | "drawing.sign", _) => {
            if !matches!(asked.command, "drawing.note" | "drawing.sign") {
                say(last.midpoint(to), length(way(*last, to).length()));
            }
            points.iter().copied().chain([to]).collect()
        }
        ("drawing.shape", Some("circle")) => {
            let radius = first.distance(to);
            say(
                first.midpoint(to),
                format!("R{}", length(way(*first, to).length())),
            );
            circle(*first, radius)
        }
        ("drawing.shape", Some("arc")) => match points {
            [from, over] => arc([*from, *over, to]).unwrap_or_else(|| vec![*from, *over, to]),
            _ => vec![*first, to],
        },
        ("drawing.shape", _) => {
            let size = way(*first, to).abs();
            let top = DVec2::new(first.midpoint(to).x, first.y.max(to.y));
            say(top, format!("{} × {}", length(size.x), length(size.y)));
            let (across, up) = (DVec2::new(to.x, first.y), DVec2::new(first.x, to.y));
            vec![*first, across, to, up, *first]
        }
        _ => return sketch,
    };
    if asked.command == "drawing.area" && points.len() > 1 {
        sketch.line(&[to, *first], So::Dashed);
    }
    sketch.line(&line, So::Full);
    sketch
}

fn circle(middle: DVec2, radius: f64) -> Vec<DVec2> {
    let at = |piece: u8| {
        let turn = std::f64::consts::TAU * f64::from(piece) / f64::from(PIECES);
        middle + DVec2::from_angle(turn) * radius
    };
    (0..=PIECES).map(at).collect()
}

/// From the first point over the second to the third. None if they lie in one line.
fn arc([from, over, to]: [DVec2; 3]) -> Option<Vec<DVec2>> {
    let (one, other) = (over - from, to - from);
    let turn = 2.0 * one.perp_dot(other);
    if turn.abs() < 1e-6 {
        return None;
    }
    let (square, other_square) = (one.length_squared(), other.length_squared());
    let way = DVec2::new(
        other.y * square - one.y * other_square,
        one.x * other_square - other.x * square,
    ) / turn;
    let middle = from + way;
    let begin = (from - middle).to_angle();
    // To the left if the second point lies on the right of the way from the first to the third.
    let full = std::f64::consts::TAU;
    let end = (to - middle).to_angle() - begin;
    let sweep = if turn > 0.0 {
        end.rem_euclid(full)
    } else {
        end.rem_euclid(full) - full
    };
    let radius = way.length();
    let at = |piece: u8| {
        let angle = begin + sweep * f64::from(piece) / f64::from(PIECES);
        middle + DVec2::from_angle(angle) * radius
    };
    Some((0..=PIECES).map(at).collect())
}
