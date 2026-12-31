//! Points on the paper that one can catch: ends, middles, crossings and feet of the lines that show edges of the
//! model, also of those that are not drawn, as the axis of a wall. They know nothing of how a plan is drawn or moved.

use frato_command::{DrawnCircle, DrawnLine, DrawnSheet, DrawnView};

use super::Place;
use super::hit::{Box2, distance};

/// What was caught, the better one first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Kind {
    /// The centre of a circle.
    Centre,
    /// The end or a corner of a line.
    End,
    Crossing,
    Middle,
    /// The nearest place on a line.
    Foot,
}

/// A place on the paper with what it is in the model.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Point<'a> {
    pub at: Place,
    /// None if there was no line near, and it is just where the pointer is.
    pub kind: Option<Kind>,
    /// It is on the jamb of an opening.
    pub is_of_opening: bool,
    pub view: Option<&'a DrawnView>,
    /// On the plane of the view through the origin of the world: a view does not know how deep.
    pub world: Option<[f64; 3]>,
}

/// The view at a place: the smallest one, as a detail can lie on another view.
pub(crate) fn view_at(sheet: &DrawnSheet, at: Place) -> Option<&DrawnView> {
    let room = |view: &DrawnView| Box2 {
        low: view.low,
        high: view.high,
    };
    let area = |view: &DrawnView| {
        let ([ax, ay], [bx, by]) = (view.low, view.high);
        (bx - ax) * (by - ay)
    };
    // What stands a little off the parts, such as a point beside them, still belongs to the view.
    let near = sheet
        .views
        .iter()
        .filter(|view| room(view).wider(5.0).has(at));
    near.min_by(|one, other| area(one).total_cmp(&area(other)))
}

/// How far beyond everything that belongs to a view one can still begin to draw in it, in mm of the paper.
const FIELD: f64 = 15.0;

/// The view in which somebody begins to draw at a place: the one at the place, else the nearest one in whose field it
/// lies. The field holds the dimensions of the view and a margin, as a section line begins beside the parts.
pub(crate) fn view_to_draw_in(sheet: &DrawnSheet, at: Place) -> Option<&DrawnView> {
    if let Some(view) = view_at(sheet, at) {
        return Some(view).filter(|view| view.shows.is_flat);
    }
    let off = |view: &DrawnView| {
        let ([x, y], [ax, ay], [bx, by]) = (at, view.low, view.high);
        (ax - x)
            .max(x - bx)
            .max(0.0)
            .hypot((ay - y).max(y - by).max(0.0))
    };
    let has = |view: &&DrawnView| {
        let mut things = sheet.things.iter();
        let own = things.find(|thing| thing.key == view.key);
        view.shows.is_flat && own.is_some_and(|own| Box2::of(own).wider(FIELD).has(at))
    };
    let near = sheet.views.iter().filter(has);
    near.min_by(|one, other| off(one).total_cmp(&off(other)))
}

/// Whether both ends of a line and its middle lie on a circle, as those of a rim do that is drawn in pieces.
fn is_on_rim(circle: &DrawnCircle, [[ax, ay], [bx, by]]: [Place; 2]) -> bool {
    let [x, y] = circle.middle;
    let off = |[own_x, own_y]: Place| ((own_x - x).hypot(own_y - y) - circle.radius).abs();
    let middle = [ax.midpoint(bx), ay.midpoint(by)];
    off([ax, ay]) < 0.02 && off([bx, by]) < 0.02 && off(middle) < 0.02 + 0.1 * circle.radius
}

/// The nearest point within `reach`. A foot counts only where there is nothing else, since it is always near. Of a
/// circle that is the centre or else a place on its rim, and never an end of one of the pieces that it is drawn in.
pub(crate) fn nearest(sheet: &DrawnSheet, at: Place, reach: f64) -> Point<'_> {
    nearest_of(sheet, at, reach, |line| line.is_edge)
}

/// The same, also on the lines that somebody put on the plan.
pub(crate) fn nearest_drawn(sheet: &DrawnSheet, at: Place, reach: f64) -> Point<'_> {
    nearest_of(sheet, at, reach, |line| {
        let thing = line.thing.and_then(|thing| usize::try_from(thing).ok());
        let thing = thing.and_then(|thing| sheet.things.get(thing));
        line.is_edge || thing.is_some_and(|thing| thing.key.starts_with("own/"))
    })
}

/// What is no farther from the pointer lies directly under it, in mm of the paper.
const UNDER: f64 = 1.0;
/// Of two points whose ways to the pointer differ by less than this share of the reach nobody can choose one with the mouse.
const BLUR: f64 = 0.25;

fn nearest_of(
    sheet: &DrawnSheet,
    at: Place,
    reach: f64,
    fits: impl Fn(&DrawnLine) -> bool,
) -> Point<'_> {
    let near = Box2 { low: at, high: at }.wider(reach);
    let mut lines: Vec<[Place; 2]> = Vec::new();
    let mut found: Vec<(Kind, f64, Place)> = Vec::new();
    let mut add = |kind: Kind, place: Place| {
        let ([x, y], [own_x, own_y]) = (at, place);
        let way = (own_x - x).hypot(own_y - y);
        if way <= reach {
            found.push((kind, way, place));
        }
    };
    let [x, y] = at;
    let circles = sheet.views.iter().flat_map(|view| &view.circles);
    let off = |circle: &DrawnCircle| {
        let [own_x, own_y] = circle.middle;
        (x - own_x).hypot(y - own_y)
    };
    let circles: Vec<&DrawnCircle> = circles
        .filter(|circle| off(circle) <= circle.radius + reach)
        .collect();
    for circle in &circles {
        let ([own_x, own_y], radius, way) = (circle.middle, circle.radius, off(circle));
        add(Kind::Centre, circle.middle);
        if way > reach {
            for [right, up] in [[1.0, 0.0], [0.0, 1.0], [-1.0, 0.0], [0.0, -1.0]] {
                add(Kind::End, [own_x + right * radius, own_y + up * radius]);
            }
            let share = radius / way;
            add(
                Kind::Foot,
                [own_x + (x - own_x) * share, own_y + (y - own_y) * share],
            );
        }
    }
    let edges = sheet.lines.iter().filter(|line| fits(line));
    let edges = edges.map(|line| (line.points.as_slice(), line.points.len() == 2));
    // Of a line that is not drawn the middle says nothing.
    let guides = sheet.views.iter().flat_map(|view| &view.guides);
    let guides = guides.map(|line| (line.as_slice(), false));
    for (points, is_straight) in edges.chain(guides) {
        for pair in points.windows(2) {
            let Ok([from, to]) = <[Place; 2]>::try_from(pair) else {
                continue;
            };
            let bounds = Box2::between(from, to).wider(reach);
            if !bounds.has(at) || distance(at, from, to) > reach {
                continue;
            }
            if circles.iter().any(|own| is_on_rim(own, [from, to])) {
                continue;
            }
            let ([ax, ay], [bx, by]) = (from, to);
            add(Kind::End, from);
            add(Kind::End, to);
            if is_straight {
                add(Kind::Middle, [ax.midpoint(bx), ay.midpoint(by)]);
            }
            add(Kind::Foot, foot(at, from, to));
            if lines.len() < MOST_LINES {
                lines.push([from, to]);
            }
        }
    }
    for (index, one) in lines.iter().enumerate() {
        for other in lines.iter().skip(index + 1) {
            if let Some(place) = crossing(*one, *other).filter(|place| near.has(*place)) {
                add(Kind::Crossing, place);
            }
        }
    }
    let better = |one: &&(Kind, f64, Place), other: &&(Kind, f64, Place)| {
        let ranks = (one.0 == Kind::Foot).cmp(&(other.0 == Kind::Foot));
        // Where two lines end on each other the crossing is the same place, and the end is the better word.
        let ways = if (one.1 - other.1).abs() < 1e-6 {
            one.0.cmp(&other.0)
        } else {
            one.1.total_cmp(&other.1)
        };
        ranks.then(ways)
    };
    let mut best = found.iter().min_by(better);
    // A frame stands a little inside its opening or laps over its edge. What is measured is the opening, as long as it
    // is within reach as well and the pointer is not clearly on something else.
    let on_jamb = |own: &(Kind, f64, Place)| own.0 != Kind::Foot && is_on_jamb(sheet, own.2);
    if let Some(first) = best.filter(|best| !on_jamb(best) && is_at_opening(sheet, best.2)) {
        let is_under_pointer = first.0 != Kind::Foot && first.1 <= UNDER;
        let is_as_near = |own: &&(Kind, f64, Place)| own.1 - first.1 <= BLUR * reach;
        let jambs = found.iter().filter(|own| on_jamb(own));
        let jambs = jambs.filter(|own| !is_under_pointer || is_as_near(own));
        best = jambs.min_by(better).or(best);
    }
    let is_of_opening = best.is_some_and(on_jamb);
    let (kind, place) = best.map_or((None, at), |(kind, _, place)| (Some(*kind), *place));
    let view = view_at(sheet, place);
    Point {
        at: place,
        kind,
        is_of_opening,
        view,
        world: view.map(|view| view.to_world(place)),
    }
}

/// A point so close to a jamb is on it, in mm of the paper.
const ON_JAMB: f64 = 0.01;
/// So far a frame or a sill laps over the edge of its opening, in mm of the model.
const LAPS: f64 = 60.0;

fn is_on_jamb(sheet: &DrawnSheet, at: Place) -> bool {
    let views = sheet.views.iter();
    let mut jambs = views.flat_map(|view| view.openings.iter().flatten());
    jambs.any(|[from, to]| distance(at, *from, *to) <= ON_JAMB)
}

/// Whether a place lies in an opening, or where its frame can still be.
fn is_at_opening(sheet: &DrawnSheet, at: Place) -> bool {
    sheet.views.iter().any(|view| {
        let laps = LAPS / view.scale.max(f64::MIN_POSITIVE);
        let has = |[[near, out], [far, _]]: &[[Place; 2]; 2]| {
            // How far it is from the near corner along a side of the opening, and how long that is.
            let along = |to: &Place| {
                let (right, up) = (to[0] - near[0], to[1] - near[1]);
                let long = right.hypot(up);
                let is_long = long > ON_JAMB;
                let way = (at[0] - near[0]) * right + (at[1] - near[1]) * up;
                is_long && (-laps..=long + laps).contains(&(way / long))
            };
            along(far) && along(out)
        };
        view.openings.iter().any(has)
    })
}

/// Where a hundred lines run through one place, more crossings help nobody.
const MOST_LINES: usize = 64;

fn foot([x, y]: Place, [ax, ay]: Place, [bx, by]: Place) -> Place {
    let (along, up) = (bx - ax, by - ay);
    let square = along * along + up * up;
    if square <= 0.0 {
        return [ax, ay];
    }
    let share = (((x - ax) * along + (y - ay) * up) / square).clamp(0.0, 1.0);
    [ax + along * share, ay + up * share]
}

fn crossing([a, b]: [Place; 2], [c, d]: [Place; 2]) -> Option<Place> {
    let ([ax, ay], [bx, by], [cx, cy], [dx, dy]) = (a, b, c, d);
    let (one, other) = ([bx - ax, by - ay], [dx - cx, dy - cy]);
    let turn = one[0] * other[1] - one[1] * other[0];
    let size = one[0].hypot(one[1]) * other[0].hypot(other[1]);
    if turn.abs() <= size * 1e-6 {
        return None;
    }
    let share = ((cx - ax) * other[1] - (cy - ay) * other[0]) / turn;
    let across = ((cx - ax) * one[1] - (cy - ay) * one[0]) / turn;
    let on_both = [share, across].iter().all(|at| (0.0..=1.0).contains(at));
    on_both.then(|| [ax + one[0] * share, ay + one[1] * share])
}

/// The axes of the world that lie in the plane of a view, with their values: across a wall there is nothing to say.
pub(crate) fn coordinates(point: &Point<'_>) -> Vec<(char, f64)> {
    let (Some(view), Some(world)) = (point.view, point.world) else {
        return Vec::new();
    };
    let axes = ['x', 'y', 'z'].into_iter().zip(world);
    let ways = view.right.into_iter().zip(view.up);
    axes.zip(ways)
        .filter(|(_, (right, up))| right.hypot(*up) > 1e-6)
        .map(|(axis, _)| axis)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_can_be_caught_lies_on_the_edges_and_is_told_in_the_model() {
        let line = |points: &[Place], is_edge| DrawnLine {
            points: points.to_vec(),
            is_edge,
            ..DrawnLine::default()
        };
        // A wall seen from the side at 1:10: right is y, up is z, and its lower left corner is at y = 500. In it a hole
        // of 160 mm, drawn as a rim of 32 pieces, with its centre at y = 1100 and z = 700.
        let rim = (0..=32).map(|piece| {
            let turn = f64::from(piece) * std::f64::consts::TAU / 32.0 + 0.1;
            [160.0 + 8.0 * turn.cos(), 170.0 + 8.0 * turn.sin()]
        });
        let rim: Vec<Place> = rim.collect();
        let sheet = DrawnSheet {
            lines: vec![
                line(&[[100.0, 100.0], [200.0, 100.0]], true),
                line(&[[120.0, 90.0], [120.0, 160.0]], true),
                line(&[[100.0, 103.0], [200.0, 103.0]], false),
                line(&rim, true),
            ],
            views: vec![DrawnView {
                scale: 10.0,
                low: [100.0, 100.0],
                high: [200.0, 200.0],
                origin: [0.0, 500.0, 0.0],
                right: [0.0, 1.0, 0.0],
                up: [0.0, 0.0, 1.0],
                circles: vec![DrawnCircle {
                    middle: [160.0, 170.0],
                    radius: 8.0,
                }],
                // The axis of a wall, which is not drawn.
                guides: vec![[[140.0, 90.0], [140.0, 190.0]]],
                openings: Vec::new(),
                ..DrawnView::default()
            }],
            ..DrawnSheet::default()
        };
        let cases: [(Place, Option<Kind>, Place, [f64; 2]); 11] = [
            (
                [101.0, 101.0],
                Some(Kind::End),
                [100.0, 100.0],
                [500.0, 0.0],
            ),
            (
                [119.0, 101.0],
                Some(Kind::Crossing),
                [120.0, 100.0],
                [700.0, 0.0],
            ),
            (
                [141.0, 101.0],
                Some(Kind::Crossing),
                [140.0, 100.0],
                [900.0, 0.0],
            ),
            // Half way along the axis is no middle of anything.
            (
                [141.0, 140.5],
                Some(Kind::Foot),
                [140.0, 140.5],
                [900.0, 405.0],
            ),
            // The middle of 100 to 200.
            (
                [151.0, 99.0],
                Some(Kind::Middle),
                [150.0, 100.0],
                [1000.0, 0.0],
            ),
            (
                [170.0, 101.5],
                Some(Kind::Foot),
                [170.0, 100.0],
                [1200.0, 0.0],
            ),
            // The third line is no edge.
            ([190.0, 103.0], None, [190.0, 103.0], [1400.0, 30.0]),
            ([150.0, 150.0], None, [150.0, 150.0], [1000.0, 500.0]),
            (
                [161.0, 171.0],
                Some(Kind::Centre),
                [160.0, 170.0],
                [1100.0, 700.0],
            ),
            // The rightmost place of the rim: 80 beside the centre.
            (
                [168.5, 170.5],
                Some(Kind::End),
                [168.0, 170.0],
                [1180.0, 700.0],
            ),
            // On the rim itself and not on one of its pieces: 3-4-5, so 8 along the slope is 6.4 and 4.8.
            (
                [167.2, 175.4],
                Some(Kind::Foot),
                [166.4, 174.8],
                [1164.0, 748.0],
            ),
        ];
        for (at, kind, place, [y, z]) in cases {
            let point = nearest(&sheet, at, 2.0);
            let is_near = |own: f64, wanted: f64| (own - wanted).abs() < 1e-9;
            let is_there = is_near(point.at[0], place[0]) && is_near(point.at[1], place[1]);
            assert!(point.kind == kind && is_there, "{at:?}: {point:?}");
            let said = coordinates(&point);
            let is_said = matches!(said[..], [('y', own_y), ('z', own_z)]
                if (own_y - y).abs() < 1e-6 && (own_z - z).abs() < 1e-6);
            assert!(is_said, "{at:?}: {said:?}");
        }
        let far = nearest(&sheet, [20.0, 20.0], 2.0);
        assert!(far.view.is_none() && coordinates(&far).is_empty());
    }

    /// A window of 1200 in a wall of 200 at 1:100, that begins 1025 from the corner. Its frame begins 25 further in, and
    /// its sill laps over the wall by 25.
    #[test]
    fn the_opening_is_caught_before_its_frame_unless_the_pointer_is_on_that() {
        let line = |points: &[Place]| DrawnLine {
            points: points.to_vec(),
            is_edge: true,
            ..DrawnLine::default()
        };
        let jamb = |x: f64| [[x, 102.0], [x, 100.0]];
        let sheet = DrawnSheet {
            lines: vec![
                line(&[[100.0, 102.0], [110.25, 102.0], [110.25, 100.0]]),
                line(&[[110.5, 101.8], [122.0, 101.8]]),
                line(&[[110.0, 102.2], [122.5, 102.2]]),
                line(&[[109.65, 100.0], [109.65, 101.0]]),
            ],
            views: vec![DrawnView {
                scale: 100.0,
                low: [100.0, 100.0],
                high: [150.0, 110.0],
                right: [1.0, 0.0, 0.0],
                up: [0.0, 1.0, 0.0],
                openings: vec![[jamb(110.25), jamb(122.25)]],
                ..DrawnView::default()
            }],
            ..DrawnSheet::default()
        };
        let corner = [110.25, 102.0];
        for (at, reach, place, is_of_opening) in [
            // 1.1 from the corner of the frame, and 1.36 from the one of the opening.
            ([111.6, 101.8], 3.0, corner, true),
            // 1.12 from the end of the sill, and 1.42 from the opening.
            ([109.0, 102.7], 3.0, corner, true),
            ([111.6, 101.8], 1.2, [110.5, 101.8], false),
            // On the frame itself, as far as one can tell: 0.32 is less than two points on the screen here, and more
            // there.
            ([110.5, 101.8], 3.0, corner, true),
            ([110.5, 101.8], 1.2, [110.5, 101.8], false),
            ([110.0, 102.2], 1.2, [110.0, 102.2], false),
            // The outer edge of a stud of 60 beside the opening.
            ([109.6, 101.0], 1.2, [109.65, 101.0], false),
            ([100.1, 102.0], 3.0, [100.0, 102.0], false),
        ] {
            let point = nearest(&sheet, at, reach);
            let found = (point.at, point.is_of_opening);
            assert_eq!(found, (place, is_of_opening), "{at:?}, {reach}");
        }
    }
}
