//! What a view shows apart from its parts: lines and short texts that the caller gives, such as the swing of a door,
//! the way up a stair and the size of an opening.

use frato_geom::DVec2;

use super::block::Block;
use super::input::{Drawn, DrawnKind, Note, PlanView};
use crate::canvas::{Canvas, circle, cross, length};
use crate::chain::FIGURE;
use crate::hidden::crosses;
use crate::sheet::{LineKind, NoRoom};
use crate::things::{Moves, Named, ThingKind, tidy, tidy_key};
use crate::words::clean;

/// From one line of a text to the next.
const LINE: f64 = 3.1;
/// A longer text is cut.
const LONGEST: f64 = 60.0;
/// So is the first line of a text for an area that has no place as it is.
const SHORTER: f64 = 25.0;
/// Both edges of something dashed are drawn if they are so far apart, else its axis.
const LEAST_BAND: f64 = 1.4;
/// The circle at the start of a way.
const START: f64 = 0.8;
/// How far a text may stand from its place without a line there, and how far to the side.
const AWAY: [f64; 5] = [1.2, 2.4, 3.6, 5.0, 6.5];
const ASIDE: [f64; 9] = [0.0, 2.5, -2.5, 5.0, -5.0, 8.0, -8.0, 12.0, -12.0];
/// The same for a text that is there only if there is room.
const NEAR: usize = 3;
/// How far a text may stand from its place with a line there.
pub(super) const FAR: f64 = 60.0;
/// From one place to the next that is tried for a text within an area, and at most so many each way.
const STEP: f64 = 1.0;
const MOST_STEPS: f64 = 80.0;
/// Between the words of two things in one area, so that they do not read as one, where there is room for it.
const APART: f64 = 1.5;
/// So far a text stays off all lines that is to stand well off them, on the paper.
const WELL_OFF: f64 = 2.0;

/// The lines, but for the dashed ones.
pub(super) fn lines(canvas: &mut Canvas<'_>, block: &Block<'_>, at: DVec2, all: &[Drawn]) {
    if all.is_empty() {
        return;
    }
    canvas.begin(ThingKind::Lines, Moves::Not, Named::plain("lines"));
    for own in all {
        let points = on_paper(block, at, own);
        match own.kind {
            DrawnKind::Existing => canvas.line(LineKind::Existing, points),
            DrawnKind::Demolished => canvas.line(LineKind::Demolished, points),
            DrawnKind::NewWork => canvas.line(LineKind::NewWork, points),
            DrawnKind::Edge => canvas.line(LineKind::Edge, points),
            DrawnKind::Thin => canvas.line(LineKind::Dimension, points),
            DrawnKind::Way => way(canvas, points),
            DrawnKind::Dashed { .. } => {}
        }
    }
    canvas.draw_as(None);
}

fn on_paper(block: &Block<'_>, at: DVec2, own: &Drawn) -> Vec<DVec2> {
    let viewer = &block.frame.picture.viewer;
    let points = own.points.iter();
    points
        .map(|point| block.place(at, viewer.flat(*point)))
        .collect()
}

/// A line with a circle at its start and an arrow at its end.
fn way(canvas: &mut Canvas<'_>, mut points: Vec<DVec2>) {
    let towards = |from: Option<&DVec2>, to: Option<&DVec2>| {
        let way = from.zip(to).map(|(from, to)| *to - *from);
        way.unwrap_or_default().normalize_or_zero()
    };
    let begins = towards(points.first(), points.get(1));
    let ends = towards(points.iter().rev().nth(1), points.last());
    if let Some(tip) = points.last() {
        canvas.arrow(*tip, ends);
    }
    if let Some(start) = points.first_mut() {
        canvas.line(LineKind::Dimension, circle(*start, START));
        *start += begins * START;
    }
    canvas.line(LineKind::Dimension, points);
}

/// The dashed lines. They come after all texts and leave them out.
pub(super) fn dashed(canvas: &mut Canvas<'_>, block: &Block<'_>, at: DVec2, all: &[Drawn]) {
    if all.is_empty() {
        return;
    }
    canvas.begin(ThingKind::Lines, Moves::Not, Named::plain("dashed"));
    for own in all {
        let DrawnKind::Dashed { width } = own.kind else {
            continue;
        };
        let points = on_paper(block, at, own);
        let half = width / block.scale / 2.0;
        let across = match points.as_slice() {
            [from, to] if 2.0 * half >= LEAST_BAND => (*to - *from).normalize_or_zero().perp(),
            _ => DVec2::ZERO,
        };
        let sides = if across == DVec2::ZERO {
            [Some(0.0), None]
        } else {
            [Some(half), Some(-half)]
        };
        for side in sides.into_iter().flatten() {
            let line: Vec<DVec2> = points.iter().map(|point| *point + across * side).collect();
            for piece in canvas.beside_texts(&line) {
                // A single stroke between two texts would read as a sign.
                if length(&piece) > 2.7 || length(&piece) > 0.9 * length(&line) {
                    canvas.line(LineKind::Above, piece);
                }
            }
        }
    }
    canvas.draw_as(None);
}

/// A text with the outlines of what it belongs to and of what it does not, on the paper.
struct Written {
    lines: Vec<String>,
    bold: bool,
    width: f64,
    height: f64,
    own: Vec<DVec2>,
    others: Vec<Vec<DVec2>>,
}

impl Written {
    /// Its lines, or all in one, of which the last is never cut then.
    fn new(canvas: &Canvas<'_>, note: &Note, in_one_line: bool, longest: f64) -> Self {
        let fit = |line: &str, longest| canvas.faces.fit(&clean(line), FIGURE, note.bold, longest);
        let lines: Vec<String> = match note.lines.as_slice() {
            [first @ .., last] if in_one_line && !first.is_empty() => {
                let last = format!("  {}", clean(last));
                let left = longest - canvas.faces.width(&last, FIGURE, note.bold);
                vec![fit(&first.join("  "), left.max(0.0)) + &last]
            }
            lines => lines.iter().map(|line| fit(line, longest)).collect(),
        };
        let width = |line: &String| canvas.faces.width(line, FIGURE, note.bold);
        let width = lines.iter().map(width).fold(0.0, f64::max);
        #[expect(clippy::cast_precision_loss, reason = "a few lines")]
        let height = FIGURE + LINE * lines.len().saturating_sub(1) as f64;
        Self {
            lines,
            bold: note.bold,
            width,
            height,
            own: Vec::new(),
            others: Vec::new(),
        }
    }

    /// The first of these places where it stands wholly in the area with nothing in its way.
    fn within(
        &self,
        canvas: &Canvas<'_>,
        rings: &[Vec<DVec2>],
        (dashes, apart, off): (&[(DVec2, DVec2)], f64, f64),
        spots: &[DVec2],
        is_upright: bool,
    ) -> Option<DVec2> {
        let half = self.half(is_upright);
        let mut spots = spots.iter().copied();
        spots.find(|middle| {
            let (low, high) = (*middle - half, *middle + half);
            let sides = rings.iter().flat_map(|ring| sides(ring));
            let mut sides = sides.chain(dashes.iter().copied());
            !sides.any(|(a, b)| crosses(a, b, low, high))
                && canvas.is_free(low - apart, high + apart)
                && (off <= 0.0 || !canvas.is_crossed(low - off, high + off))
                && self.has_room(canvas, *middle, is_upright)
        })
    }

    fn half(&self, is_upright: bool) -> DVec2 {
        if is_upright {
            DVec2::new(self.height, self.width) / 2.0
        } else {
            DVec2::new(self.width, self.height) / 2.0
        }
    }

    /// Whether nothing is in its way there.
    fn has_room(&self, canvas: &Canvas<'_>, middle: DVec2, is_upright: bool) -> bool {
        let half = self.half(is_upright);
        let (low, high) = (middle - half, middle + half);
        // Two texts in one line need more between them than two lines.
        let room = if is_upright {
            DVec2::new(0.7, 1.8)
        } else {
            DVec2::new(1.8, 0.7)
        };
        canvas.is_free(low - room, high + room)
            && !canvas.is_crossed(low - 0.5, high + 0.5)
            && !canvas.is_in_row(low, high)
    }

    /// Whether it clearly stands nearer to its own outline than to all others.
    fn is_by_its_own(&self, middle: DVec2, is_upright: bool) -> bool {
        if self.own.is_empty() {
            return true;
        }
        let half = self.half(is_upright);
        let (low, high) = (middle - half, middle + half);
        let away = apart(low, high, &self.own);
        self.others
            .iter()
            .all(|other| apart(low, high, other) > away + 1.0)
    }

    fn write(&self, canvas: &mut Canvas<'_>, middle: DVec2, is_upright: bool) {
        let half = self.half(is_upright);
        let (low, high) = (middle - half, middle + half);
        for (index, line) in self.lines.iter().enumerate() {
            #[expect(clippy::cast_precision_loss, reason = "a few lines")]
            let down = FIGURE + LINE * index as f64;
            let spare = (self.width - canvas.faces.width(line, FIGURE, self.bold)) / 2.0;
            let corner = if is_upright {
                DVec2::new(low.x + down, low.y + spare)
            } else {
                DVec2::new(low.x + spare, high.y - down)
            };
            canvas.text(corner, is_upright, FIGURE, self.bold, line);
        }
    }
}

fn sides(ring: &[DVec2]) -> impl Iterator<Item = (DVec2, DVec2)> + '_ {
    let next = ring.iter().cycle().skip(1);
    ring.iter().copied().zip(next.copied())
}

/// Places all over an area, the nearest to `start` first.
fn spots(rings: &[Vec<DVec2>], start: DVec2) -> Vec<DVec2> {
    let corners = || rings.iter().flatten().copied();
    let low = corners().fold(DVec2::MAX, DVec2::min);
    let high = corners().fold(DVec2::MIN, DVec2::max);
    let size = high - low;
    if !size.is_finite() || size.min_element() <= 0.0 {
        return Vec::new();
    }
    let step = STEP.max(size.max_element() / MOST_STEPS);
    let is_inside = |at: DVec2| {
        let sides = rings.iter().flat_map(|ring| sides(ring));
        let over = sides.filter(|(a, b)| {
            (a.y > at.y) != (b.y > at.y) && at.x < a.x + (b.x - a.x) * (at.y - a.y) / (b.y - a.y)
        });
        over.count() % 2 == 1
    };
    let steps = |least: f64, most: f64| {
        let first = (least / step).ceil() as i32;
        first..=(most / step).floor() as i32
    };
    let across = steps(low.x - start.x, high.x - start.x);
    let mut spots: Vec<DVec2> = across
        .flat_map(|x| {
            let up = steps(low.y - start.y, high.y - start.y);
            up.map(move |y| start + DVec2::new(f64::from(x), f64::from(y)) * step)
        })
        .filter(|at| is_inside(*at))
        .collect();
    spots.sort_by(|a, b| {
        let away = |at: &DVec2| at.distance_squared(start);
        away(a).total_cmp(&away(b))
    });
    spots
}

/// How far a box and a convex outline are apart, 0 if they touch.
fn apart(low: DVec2, high: DVec2, outline: &[DVec2]) -> f64 {
    let corners = [
        low,
        DVec2::new(high.x, low.y),
        high,
        DVec2::new(low.x, high.y),
    ];
    let own: Vec<_> = sides(&corners).collect();
    let other: Vec<_> = sides(outline).collect();
    let holds = |sides: &[(DVec2, DVec2)], at: DVec2| {
        let turns = sides.iter().map(|(a, b)| (*b - *a).perp_dot(at - *a));
        let (least, most) = turns.fold((f64::MAX, f64::MIN), |(least, most), turn| {
            (least.min(turn), most.max(turn))
        });
        least >= 0.0 || most <= 0.0
    };
    let is_within = outline.first().is_some_and(|at| holds(&own, *at)) || holds(&other, low);
    let is_crossed = other.iter().any(|(a, b)| crosses(*a, *b, low, high));
    if is_within || is_crossed {
        return 0.0;
    }
    let to_side = |at: DVec2, (a, b): (DVec2, DVec2)| {
        let way = b - a;
        let share = (at - a).dot(way) / way.length_squared().max(1e-12);
        at.distance(a + way * share.clamp(0.0, 1.0))
    };
    let from_box = corners
        .iter()
        .flat_map(|at| other.iter().map(|side| to_side(*at, *side)));
    let from_outline = outline
        .iter()
        .flat_map(|at| own.iter().map(|side| to_side(*at, *side)));
    from_box.chain(from_outline).fold(f64::MAX, f64::min)
}

/// The texts, each at the first of its places that is free and where it is clear what it belongs to. Without such a
/// place a line leads from the text to the first one.
pub(super) fn notes(canvas: &mut Canvas<'_>, block: &Block<'_>, at: DVec2, view: &PlanView) {
    let viewer = &block.frame.picture.viewer;
    let bodies: Vec<Vec<DVec2>> = view
        .bodies
        .iter()
        .map(|body| {
            let corners = body.iter().map(|at| viewer.flat(*at));
            corners.map(|corner| block.place(at, corner)).collect()
        })
        .collect();
    let dashed = view.drawn.iter().filter(|own| {
        // A pair of lines is as wide as a timber, and there are many of them.
        matches!(own.kind, DrawnKind::Dashed { width } if width == 0.0)
    });
    let dashes: Vec<(DVec2, DVec2)> = dashed
        .flat_map(|own| {
            let points = on_paper(block, at, own);
            let nexts = points.clone().into_iter().skip(1);
            points.into_iter().zip(nexts).collect::<Vec<_>>()
        })
        .collect();
    for note in &view.notes {
        let first = note.lines.first().map_or("", String::as_str);
        let name = if note.key.is_empty() {
            Named::plain(&format!("note/{}", tidy(first)))
        } else {
            let named = |key: &String| format!("note/{}", tidy_key(key));
            Named {
                also: note.also.iter().map(named).collect(),
                ..Named::plain(&named(&note.key))
            }
        };
        canvas.begin(ThingKind::Note, Moves::Freely, name);
        canvas.in_room(note.room.as_ref());
        let own = note.of.and_then(|own| bodies.get(own)).cloned();
        let own = own.unwrap_or_default();
        // An empty one lies outside of the piece that is drawn.
        let others = bodies.iter().enumerate();
        let others = others.filter(|(_, body)| !body.is_empty());
        let others =
            others.filter(|(index, _)| Some(*index) != note.of && !note.beside.contains(index));
        let others: Vec<Vec<DVec2>> = others.map(|(_, body)| body.clone()).collect();
        let places: Vec<(DVec2, DVec2)> = note
            .places
            .iter()
            .map(|(place, out)| {
                let out = viewer.flat(*out).normalize_or_zero();
                (block.place(at, viewer.flat(*place)), out)
            })
            .collect();
        let rings = note.within.iter().map(|ring| {
            let corners = ring.iter().map(|corner| viewer.flat(*corner));
            corners.map(|corner| block.place(at, corner)).collect()
        });
        let rings: Vec<Vec<DVec2>> = rings.collect();
        let first = places.first().map_or(at, |place| place.0);
        canvas.belongs_to(first);
        let spots = spots(&rings, first);
        let lengths: &[f64] = if rings.is_empty() {
            &[LONGEST]
        } else {
            &[LONGEST, SHORTER]
        };
        let found = lengths.iter().find_map(|longest| {
            let written = Written {
                own: own.clone(),
                others: others.clone(),
                ..Written::new(canvas, note, false, *longest)
            };
            if !rings.is_empty() {
                let in_line = Written::new(canvas, note, true, *longest);
                let ways = [(false, false), (true, false), (false, true), (true, true)];
                let inside = canvas.beside_rings(|canvas| {
                    let find = |others: (&[(DVec2, DVec2)], f64, f64)| {
                        ways.into_iter().find_map(|(is_in_line, is_upright)| {
                            let written = if is_in_line { &in_line } else { &written };
                            let middle =
                                written.within(canvas, &rings, others, &spots, is_upright)?;
                            Some((is_in_line, middle, is_upright))
                        })
                    };
                    // A dashed line gives way to a text, but better none has to.
                    let first = note.well_off.then(|| find((&dashes, APART, WELL_OFF)));
                    first
                        .flatten()
                        .or_else(|| find((&dashes, APART, 0.0)))
                        .or_else(|| find((&dashes, 0.0, 0.0)))
                        .or_else(|| find((&[], 0.0, 0.0)))
                });
                if let Some((is_in_line, middle, is_upright)) = inside {
                    let written = if is_in_line { in_line } else { written };
                    return Some((written, middle, is_upright, None));
                }
            }
            let (middle, is_upright, line) = canvas.beside_rings(|canvas| {
                let near = || near(canvas, &written, &places, note.if_room);
                let near = rings.is_empty().then(near).flatten();
                let near = near.map(|(middle, is_upright)| (middle, is_upright, None));
                near.or_else(|| {
                    let far = (!note.if_room).then(|| far(canvas, &written, &places));
                    let (middle, tip, end) = far.flatten()?;
                    Some((middle, false, Some([tip, end])))
                })
            })?;
            Some((written, middle, is_upright, line))
        });
        let Some((written, middle, is_upright, line)) = found else {
            if !note.if_room {
                canvas
                    .sheet
                    .leave_out(NoRoom::Text(clean(&note.lines.join(" "))));
            }
            continue;
        };
        if let Some([tip, end]) = line {
            canvas.lead(tip, end, None);
        }
        written.write(canvas, middle, is_upright);
    }
    canvas.draw_as(None);
}

/// A text beside one of these places on the paper, or with a line to one of them.
pub(super) fn say(canvas: &mut Canvas<'_>, note: &Note, places: &[(DVec2, DVec2)]) {
    let written = Written::new(canvas, note, false, LONGEST);
    if let Some((middle, is_upright)) = near(canvas, &written, places, note.if_room) {
        written.write(canvas, middle, is_upright);
    } else if let Some((middle, tip, end)) = far(canvas, &written, places) {
        canvas.lead(tip, end, None);
        written.write(canvas, middle, false);
    } else {
        canvas
            .sheet
            .leave_out(NoRoom::Text(clean(&note.lines.join(" "))));
    }
}

/// A free place right beside one of its places: the middle, and whether the text stands upright there.
fn near(
    canvas: &Canvas<'_>,
    written: &Written,
    places: &[(DVec2, DVec2)],
    if_room: bool,
) -> Option<(DVec2, bool)> {
    // First along the wall, then across it. What needs no place, such as the name of a wall, would there be read as
    // that of the next wall.
    let (away, turns): (&[f64], &[bool]) = if if_room {
        (&AWAY[..NEAR], &[false])
    } else {
        (&AWAY, &[false, true])
    };
    for is_turned in turns.iter().copied() {
        for off in away {
            for (place, out) in places {
                let is_upright = (out.x.abs() > out.y.abs()) != is_turned;
                let half = written.half(is_upright);
                for aside in ASIDE {
                    let middle = place + out * (off + half.dot(out.abs())) + out.perp() * aside;
                    if written.has_room(canvas, middle, is_upright)
                        && written.is_by_its_own(middle, is_upright)
                    {
                        return Some((middle, is_upright));
                    }
                }
            }
        }
    }
    None
}

/// A free place farther off, level, and both ends of the line that leads there. The line better crosses no others.
fn far(
    canvas: &Canvas<'_>,
    written: &Written,
    places: &[(DVec2, DVec2)],
) -> Option<(DVec2, DVec2, DVec2)> {
    led(canvas, written.half(false), places, (FAR, 0.0), &|middle| {
        written.has_room(canvas, middle, false)
    })
}

/// The place of a level text of this size with a line to one of the places, and both ends of that line. It is no farther
/// off than `reach`. What the line touches in its first `clear` millimetres it does not cross.
pub(super) fn led(
    canvas: &Canvas<'_>,
    half: DVec2,
    places: &[(DVec2, DVec2)],
    how: (f64, f64),
    has_room: &dyn Fn(DVec2) -> bool,
) -> Option<(DVec2, DVec2, DVec2)> {
    led_quickly(canvas, half, places, how, (&|_| false, has_room))
}

/// The same, where `is_taken` says at once of many places that they have no room.
pub(super) fn led_quickly(
    canvas: &Canvas<'_>,
    half: DVec2,
    places: &[(DVec2, DVec2)],
    (reach, clear): (f64, f64),
    (is_taken, has_room): (&dyn Fn(DVec2) -> bool, &dyn Fn(DVec2) -> bool),
) -> Option<(DVec2, DVec2, DVec2)> {
    let mut best: Option<(f64, DVec2, DVec2, DVec2)> = None;
    let ways: [DVec2; 32] = std::array::from_fn(|step| {
        let step = u32::try_from(step).unwrap_or_default();
        DVec2::from_angle(std::f64::consts::TAU / 32.0 * f64::from(step))
    });
    // What stood in the way of the last line in the same direction most often stands in that of the next one too.
    let mut before: [(Option<_>, Vec<_>); 32] = std::array::from_fn(|_| (None, Vec::new()));
    for (tip, _) in places {
        let mut radius = 4.0;
        while radius < reach && best.is_none_or(|best| radius < best.0) {
            for (way, (text, lines)) in ways.into_iter().zip(&mut before) {
                if best.is_some_and(|best| best.0 <= radius) {
                    break;
                }
                let middle = tip + way * radius + half * way;
                if is_taken(middle) {
                    continue;
                }
                let towards = (middle - tip).normalize_or_zero();
                let exit = (half / towards.abs().max(DVec2::splat(1e-9))).min_element();
                let end = middle - towards * (exit + 0.6);
                if text.is_some_and(|(low, high)| crosses(*tip, end, low, high)) {
                    continue;
                }
                // With so many lines it is no better than the best one, and more need not be counted.
                #[expect(
                    clippy::cast_possible_truncation,
                    clippy::cast_sign_loss,
                    reason = "`as` saturates at zero"
                )]
                let most =
                    best.map_or(usize::MAX, |best| ((best.0 - radius) / 3.0).ceil() as usize);
                let start = tip + towards * clear;
                let mut known = lines.iter().filter(|line| cross(**line, (start, end)));
                if known.nth(most.saturating_sub(1)).is_some() || !has_room(middle) {
                    continue;
                }
                *text = canvas.text_on(*tip, end);
                if text.is_some() {
                    continue;
                }
                let crossed = canvas.crossings_with(start, end, most, lines);
                #[expect(clippy::cast_precision_loss, reason = "a few hundred lines")]
                let cost = radius + 3.0 * crossed as f64;
                if best.is_none_or(|best| cost < best.0) {
                    best = Some((cost, middle, *tip, end));
                }
            }
            radius += 2.0;
        }
    }
    best.map(|(_, middle, tip, end)| (middle, tip, end))
}
