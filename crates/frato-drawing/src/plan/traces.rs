//! The marks of sections that run close beside each other. Their arrows and letters stand in rows: each letter stands at
//! the end of its own stroke, nearer to its line than to any other, and no arrow lies on another. Both ends of a line
//! look alike, so a mark is judged at both together, with the strokes and arrows as they are printed.

use frato_geom::DVec2;

use crate::canvas::MARGIN;
use crate::hidden::crosses;

/// The stroke of a mark, where its arrow leaves the stroke, and how long the arrow and its head are.
pub(super) const STROKE: f64 = 4.6;
pub(super) const FOOT: f64 = 3.4;
pub(super) const ARROW: f64 = 4.4;
const HEAD: f64 = 1.8;
/// From the tip of an arrow or the foot of it to a letter in its line, and from a stroke to a letter beside or over it.
pub(super) const BEFORE: f64 = 1.2;
pub(super) const BESIDE: f64 = 0.8;
/// The same where there is little room.
const LEAST_BESIDE: f64 = 0.3;
/// Lines that are nearer than this on the paper look like one.
const ONE_LINE: f64 = 0.5;
/// Lines nearer than this are placed together.
const CLOSE: f64 = 12.0;
/// Marks further from each other than this have nothing to do with each other.
const FAR: f64 = 30.0;
/// The shortest and the longest arrow that gives way to a stroke, and how far its head stays from it.
const SHORTEST: f64 = 2.2;
const LONGEST: f64 = 7.0;
const CLEAR: f64 = 0.5;
/// So many marks are placed together. More of them side by side cannot be read anyhow.
const MOST: usize = 6;

/// How the mark of a section stands that has another one close to it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Mark {
    /// So much longer than the usual stroke it is.
    pub(super) lift: f64,
    pub(super) arrow: f64,
    /// From the end of its stroke to the letter over it, in the direction one looks. `None` for one before the arrow.
    pub(super) shift: Option<f64>,
}

impl Mark {
    /// How far it is from how a mark usually stands.
    fn unusual(self) -> f64 {
        0.3 * self.lift + (self.arrow - ARROW).abs() + 2.0 * self.shift.map_or(0.0, f64::abs)
    }
}

/// Where the strokes of a section begin on the paper, which way one looks and half the size of its letter.
#[derive(Clone, Copy)]
pub(super) struct Line {
    pub(super) ends: [DVec2; 2],
    pub(super) look: DVec2,
    pub(super) half: DVec2,
}

/// One end of a mark as it is printed.
struct Drawn {
    stroke: (DVec2, DVec2),
    arrow: (DVec2, DVec2),
    head: DVec2,
    letter: DVec2,
    half: DVec2,
}

impl Line {
    /// How far a point is from the line, however far that reaches.
    fn distance(&self, point: DVec2) -> f64 {
        let [end, _] = self.ends;
        (point - end).dot(self.look).abs()
    }

    /// The middle of the letter at one of the ends, `out` of the view.
    pub(super) fn letter(&self, mark: Mark, end: DVec2, out: DVec2) -> DVec2 {
        let half = |way: DVec2| self.half.dot(way.abs());
        match mark.shift {
            Some(shift) => {
                let over = STROKE + mark.lift + half(out) + BESIDE;
                end + out * over + self.look * shift
            }
            None => {
                let before = mark.arrow + BEFORE + half(self.look);
                end + out * (FOOT + mark.lift) + self.look * before
            }
        }
    }

    fn drawn(&self, mark: Mark) -> [Drawn; 2] {
        let along = self.look.perp();
        let [first, second] = self.ends;
        [(first, -along), (second, along)].map(|(end, out)| {
            let foot = end + out * (FOOT + mark.lift);
            let tip = foot + self.look * mark.arrow;
            let top = end + out * (STROKE + mark.lift);
            Drawn {
                stroke: (end, top),
                arrow: (foot, tip),
                head: tip - self.look * HEAD,
                letter: self.letter(mark, end, out),
                half: self.half,
            }
        })
    }

    /// Whether a letter somewhere at the arrow of one line can come near to the other.
    fn is_close_to(&self, other: &Self) -> bool {
        let (first, second) = (self.ends.iter(), other.ends);
        self.look.dot(other.look).abs() > 0.7
            && first
                .flat_map(|end| second.map(|own| (*end, own)))
                .any(|(end, own)| {
                    let off = other.distance(end).min(self.distance(own));
                    (ONE_LINE..CLOSE).contains(&off) && end.distance(own) < FAR
                })
    }

    /// What is wrong with this mark beside another one, the worst first: a letter nearer to the wrong line, something in
    /// a letter, arrows on each other, a head on a stroke.
    fn faults(&self, mark: Mark, other: &Self, theirs: Mark) -> f64 {
        let mut sum = 0.0;
        let (own, others) = (self.drawn(mark), other.drawn(theirs));
        for (a, b) in own.iter().flat_map(|a| others.iter().map(move |b| (a, b))) {
            for (letter, line, foreign) in [(a, self, other), (b, other, self)] {
                let nearer = line.distance(letter.letter) - foreign.distance(letter.letter);
                if nearer > -0.05 && a.stroke.0.distance(b.stroke.0) < FAR {
                    sum += 1000.0 + 100.0 * nearer;
                }
            }
            for (letter, mark) in [(a, b), (b, a)] {
                let is_in = |(from, to), room: f64| {
                    let half = letter.half + room;
                    crosses(from, to, letter.letter - half, letter.letter + half)
                };
                for line in [mark.stroke, mark.arrow] {
                    let rooms = [
                        (0.05, 300.0),
                        (LEAST_BESIDE - 0.05, 30.0),
                        (BESIDE - 0.25, 3.0),
                    ];
                    let struck = rooms.into_iter().find(|(room, _)| is_in(line, *room));
                    sum += struck.map_or(0.0, |(_, harm)| harm);
                }
                if gap((mark.head, mark.arrow.1), letter.stroke) < CLEAR - 1e-6 {
                    sum += 20.0;
                }
            }
            if ((a.letter - b.letter).abs() - a.half - b.half).max_element() < MARGIN {
                sum += 400.0;
            }
            if gap(a.arrow, b.arrow) < CLEAR {
                sum += 100.0;
            }
        }
        sum
    }
}

/// How near two pieces of lines come to each other.
fn gap(one: (DVec2, DVec2), two: (DVec2, DVec2)) -> f64 {
    let side = |(a, b): (DVec2, DVec2), point: DVec2| (b - a).perp_dot(point - a);
    let parts = |line, (a, b)| side(line, a) * side(line, b) < 0.0;
    if parts(one, two) && parts(two, one) {
        return 0.0;
    }
    let from = |(a, b): (DVec2, DVec2), point: DVec2| {
        let share = (point - a).dot(b - a) / (b - a).length_squared().max(1e-12);
        point.distance(a.lerp(b, share.clamp(0.0, 1.0)))
    };
    let ends = [from(one, two.0), from(one, two.1), from(two, one.0)];
    ends.into_iter().fold(from(two, one.1), f64::min)
}

/// How each mark stands, `None` if it has no other close to it. All marks of a group stand as usual if that is right.
pub(super) fn arranged(lines: &[Option<Line>]) -> Vec<Option<Mark>> {
    let mut marks = vec![None; lines.len()];
    let all = lines.iter().enumerate();
    let mut left: Vec<(usize, Line)> = all.filter_map(|(i, line)| Some((i, (*line)?))).collect();
    while !left.is_empty() {
        let mut group: Vec<(usize, Line)> = left.drain(..1).collect();
        loop {
            let is_close = |(_, own): &(usize, Line)| {
                let mut known = group.iter();
                known.any(|(_, other)| other.is_close_to(own))
            };
            let (more, rest) = left
                .iter()
                .partition::<Vec<(usize, Line)>, _>(|own| is_close(own));
            left = rest;
            if more.is_empty() {
                break;
            }
            group.extend(more);
        }
        if let [(_, first), _, ..] = *group {
            let at = |(_, line): &(usize, Line)| (line.ends[0] + line.ends[1]).dot(first.look);
            group.sort_by(|a, b| at(a).total_cmp(&at(b)));
            for part in group.chunks(MOST) {
                for (index, mark) in in_rows(part) {
                    if let Some(place) = marks.get_mut(index) {
                        *place = Some(mark);
                    }
                }
            }
        }
    }
    marks
}

/// Places the marks one after the other where they do least harm, from outside inwards and from side to side, and takes
/// what is best in the end.
fn in_rows(group: &[(usize, Line)]) -> Vec<(usize, Mark)> {
    let count = group.len();
    let usual = Mark {
        lift: 0.0,
        arrow: ARROW,
        shift: None,
    };
    let is_right = |marks: &[Option<Mark>]| (0..count).all(|own| harm(group, marks, own) < 20.0);
    if is_right(&vec![Some(usual); count]) {
        return group.iter().map(|(index, _)| (*index, usual)).collect();
    }
    let inwards = (0..count).map(|n| if n % 2 == 0 { n / 2 } else { count - 1 - n / 2 });
    let orders: [Vec<usize>; 3] = [
        inwards.collect(),
        (0..count).collect(),
        (0..count).rev().collect(),
    ];
    let tried = orders.iter().map(|order| {
        let mut marks = vec![None; count];
        for index in order.iter().cycle().take(3 * count) {
            let best = best_of(group, &marks, *index);
            if let Some(place) = marks.get_mut(*index) {
                *place = best;
            }
        }
        let sum: f64 = (0..count).map(|index| harm(group, &marks, index)).sum();
        (sum, marks)
    });
    let best = tried.min_by(|a, b| a.0.total_cmp(&b.0));
    let marks = best.map(|(_, marks)| marks).unwrap_or_default();
    let placed = group.iter().zip(marks);
    placed
        .filter_map(|((index, _), mark)| Some((*index, mark?)))
        .collect()
}

/// What is wrong with one mark beside all others that are placed, and a little for whatever is not as usual.
fn harm(group: &[(usize, Line)], marks: &[Option<Mark>], index: usize) -> f64 {
    let (Some((_, own)), Some(Some(mark))) = (group.get(index), marks.get(index)) else {
        return 0.0;
    };
    let others = group.iter().zip(marks).enumerate();
    let others = others.filter(|(other, _)| *other != index);
    let others = others.filter_map(|(_, ((_, line), theirs))| Some((line, (*theirs)?)));
    let faults = others.map(|(line, theirs)| own.faults(*mark, line, theirs));
    faults.sum::<f64>() + mark.unusual()
}

/// The best place of one mark while the others stand as they do.
fn best_of(group: &[(usize, Line)], marks: &[Option<Mark>], index: usize) -> Option<Mark> {
    let (_, own) = group.get(index)?;
    let tall = |line: &Line| 2.0 * line.half.dot(line.look.perp().abs());
    let letter = group.iter().map(|(_, line)| tall(line)).fold(0.0, f64::max);
    // The arrow of the next row stands clear over the letter.
    let row_height = STROKE - FOOT + BESIDE + letter + 0.6;
    let wide = own.half.dot(own.look.abs());
    let (mut arrows, mut shifts) = (vec![ARROW], vec![0.0]);
    let others = group
        .iter()
        .enumerate()
        .filter(|(other, _)| *other != index);
    for (_, (_, line)) in others {
        for end in own.ends {
            let ahead = line.ends.map(|other| (other - end).dot(own.look));
            let near = ahead.into_iter().filter(|at| at.abs() < LONGEST + CLEAR);
            for at in near {
                arrows.extend([at - CLEAR, at + HEAD + CLEAR]);
                // As far to either side as the letter is still nearer to its own line.
                let most = at.abs() / 2.0 - 0.05;
                if most > 0.0 && most < wide {
                    shifts.extend([-most, most]);
                }
                for room in [BESIDE, LEAST_BESIDE] {
                    let shift = wide + room - at.abs();
                    if shift > 0.0 {
                        shifts.push(-shift * at.signum());
                    }
                }
            }
        }
    }
    arrows.retain(|length| (SHORTEST..=LONGEST).contains(length));
    for list in [&mut arrows, &mut shifts] {
        list.sort_by(f64::total_cmp);
        // Slanting lines give many lengths that hardly differ.
        list.dedup_by(|a, b| (*a - *b).abs() < 1e-6);
    }
    let mut marks = marks.to_vec();
    let mut best: Option<(f64, Mark)> = None;
    let mut lift = 0.0;
    for _ in 0..=group.len() {
        for (shift, arrow) in shifts
            .iter()
            .flat_map(|s| arrows.iter().map(move |a| (*s, *a)))
        {
            let mark = Mark {
                lift,
                arrow,
                shift: Some(shift),
            };
            if best.is_some_and(|(least, _)| least <= mark.unusual()) {
                continue;
            }
            *marks.get_mut(index)? = Some(mark);
            let harm = harm(group, &marks, index);
            if best.is_none_or(|(least, _)| harm < least) {
                best = Some((harm, mark));
            }
        }
        lift += row_height;
    }
    best.map(|(_, mark)| mark)
}
