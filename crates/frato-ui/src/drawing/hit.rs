//! What of a sheet is meant by a place on the paper or by a frame around it.

use frato_command::{DrawnSheet, DrawnText, DrawnThing};

use super::Place;

/// How many steps from a value to its view are followed. More would be a circle.
const DEEPEST: usize = 16;

/// Which lines, texts and fillings belong to which thing, worked out once for a sheet.
#[derive(Debug, Default)]
pub(crate) struct Index {
    own: Vec<Own>,
}

#[derive(Debug, Default, Clone)]
struct Own {
    lines: Vec<usize>,
    texts: Vec<usize>,
    fills: Vec<usize>,
}

/// A rectangle on the paper.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Box2 {
    pub low: Place,
    pub high: Place,
}

impl Box2 {
    pub fn between([ax, ay]: Place, [bx, by]: Place) -> Self {
        Self {
            low: [ax.min(bx), ay.min(by)],
            high: [ax.max(bx), ay.max(by)],
        }
    }

    pub fn of(thing: &DrawnThing) -> Self {
        Self {
            low: thing.low,
            high: thing.high,
        }
    }

    pub fn wider(self, by: f64) -> Self {
        Self {
            low: self.low.map(|at| at - by),
            high: self.high.map(|at| at + by),
        }
    }

    pub fn moved(self, [right, up]: Place) -> Self {
        let go = |[x, y]: Place| [x + right, y + up];
        Self {
            low: go(self.low),
            high: go(self.high),
        }
    }

    pub fn has(self, [x, y]: Place) -> bool {
        let ([low_x, low_y], [high_x, high_y]) = (self.low, self.high);
        (low_x..=high_x).contains(&x) && (low_y..=high_y).contains(&y)
    }

    pub fn contains(self, other: Self) -> bool {
        self.has(other.low) && self.has(other.high)
    }

    /// Its width and height together: a chain is long, but as a single line it covers nothing.
    fn size(self) -> f64 {
        let ([low_x, low_y], [high_x, high_y]) = (self.low, self.high);
        (high_x - low_x) + (high_y - low_y)
    }

    /// Whether a straight line runs through it or touches it.
    fn meets(self, [ax, ay]: Place, [bx, by]: Place) -> bool {
        let ([low_x, low_y], [high_x, high_y]) = (self.low, self.high);
        let (mut begin, mut end) = (0.0_f64, 1.0_f64);
        for (from, way, low, high) in [(ax, bx - ax, low_x, high_x), (ay, by - ay, low_y, high_y)] {
            if way == 0.0 {
                if from < low || from > high {
                    return false;
                }
            } else {
                let (one, other) = ((low - from) / way, (high - from) / way);
                begin = begin.max(one.min(other));
                end = end.min(one.max(other));
            }
        }
        begin <= end
    }
}

/// How far a place is from a straight line.
pub(super) fn distance([x, y]: Place, [ax, ay]: Place, [bx, by]: Place) -> f64 {
    let (along, up) = (bx - ax, by - ay);
    let square = along * along + up * up;
    let share = if square > 0.0 {
        (((x - ax) * along + (y - ay) * up) / square).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (x - ax - along * share).hypot(y - ay - up * share)
}

/// The room of a text on the paper.
fn room(text: &DrawnText) -> Box2 {
    let ([x, y], along, high) = (text.text.at, text.text.width, text.text.height);
    if text.is_upright {
        Box2::between([x, y], [x - high, y + along])
    } else {
        Box2::between([x, y], [x + along, y + high])
    }
}

fn place(thing: Option<u32>) -> Option<usize> {
    usize::try_from(thing?).ok()
}

/// The things from this one outwards: a value, its chain, its view.
pub(super) fn outwards(things: &[DrawnThing], thing: usize) -> impl Iterator<Item = usize> {
    let next = |at: &usize| place(things.get(*at)?.within);
    std::iter::successors(Some(thing), next).take(DEEPEST)
}

impl Index {
    pub fn new(sheet: &DrawnSheet) -> Self {
        let mut own = vec![Own::default(); sheet.things.len()];
        let mut add = |thing: Option<u32>, add: &dyn Fn(&mut Own)| {
            if let Some(own) = place(thing).and_then(|at| own.get_mut(at)) {
                add(own);
            }
        };
        for (at, line) in sheet.lines.iter().enumerate() {
            add(line.thing, &|own| own.lines.push(at));
        }
        for (at, text) in sheet.texts.iter().enumerate() {
            add(text.thing, &|own| own.texts.push(at));
        }
        for (at, fill) in sheet.fills.iter().enumerate() {
            add(fill.thing, &|own| own.fills.push(at));
        }
        Self { own }
    }

    fn lines<'a>(
        &'a self,
        sheet: &'a DrawnSheet,
        thing: usize,
    ) -> impl Iterator<Item = [Place; 2]> + 'a {
        let own = self.own.get(thing).into_iter().flat_map(|own| &own.lines);
        let lines = own.filter_map(|at| sheet.lines.get(*at));
        let pairs = lines.flat_map(|line| line.points.windows(2));
        pairs.filter_map(|pair| <[Place; 2]>::try_from(pair).ok())
    }

    fn rooms<'a>(&'a self, sheet: &'a DrawnSheet, thing: usize) -> impl Iterator<Item = Box2> + 'a {
        let own = self.own.get(thing).into_iter().flat_map(|own| &own.texts);
        own.filter_map(|at| sheet.texts.get(*at)).map(room)
    }

    /// The smallest thing whose lines, fillings or texts are no farther than `reach` from the place.
    pub fn hit(&self, sheet: &DrawnSheet, at: Place, reach: f64) -> Option<usize> {
        self.smallest(sheet, at, reach, |thing| {
            let mut lines = self.lines(sheet, thing);
            lines.any(|[from, to]| distance(at, from, to) <= reach)
                || self
                    .rooms(sheet, thing)
                    .any(|room| room.wider(reach).has(at))
                || self.is_filled(sheet, thing, at)
        })
    }

    /// The smallest thing that has the place inside: its lines stand around it, or it is a view.
    pub fn around(&self, sheet: &DrawnSheet, at: Place) -> Option<usize> {
        let is_view = |thing: usize| {
            let key = sheet.things.get(thing).map(|thing| &thing.key);
            key.is_some_and(|key| sheet.views.iter().any(|view| view.key == *key))
        };
        self.smallest(sheet, at, 0.0, |thing| {
            is_view(thing) || self.encloses(sheet, thing, at)
        })
    }

    fn smallest(
        &self,
        sheet: &DrawnSheet,
        at: Place,
        reach: f64,
        fits: impl Fn(usize) -> bool,
    ) -> Option<usize> {
        let things = sheet.things.iter().enumerate();
        let near =
            things.filter(|(_, thing)| !thing.is_hidden && Box2::of(thing).wider(reach).has(at));
        let mut near: Vec<(usize, f64)> = near
            .map(|(index, thing)| (index, Box2::of(thing).size()))
            .collect();
        near.sort_by(|(_, one), (_, other)| one.total_cmp(other));
        let mut near = near.into_iter().map(|(index, _)| index);
        near.find(|index| fits(*index))
    }

    fn is_filled(&self, sheet: &DrawnSheet, thing: usize, at: Place) -> bool {
        let own = self.own.get(thing).into_iter().flat_map(|own| &own.fills);
        let mut fills = own.filter_map(|at| sheet.fills.get(*at));
        fills.any(|fill| {
            let next = fill.points.iter().cycle().skip(1);
            let mut sides = fill.points.iter().zip(next).map(|(from, to)| {
                let ([ax, ay], [bx, by], [x, y]) = (*from, *to, at);
                (bx - ax) * (y - ay) - (by - ay) * (x - ax)
            });
            let is_left = sides.clone().all(|side| side >= 0.0);
            is_left || sides.all(|side| side <= 0.0)
        })
    }

    /// Whether lines of the thing are met to the left, to the right, below and above.
    fn encloses(&self, sheet: &DrawnSheet, thing: usize, [x, y]: Place) -> bool {
        let mut met = [false; 4];
        let [left, right, below, above] = &mut met;
        for [[ax, ay], [bx, by]] in self.lines(sheet, thing) {
            if (ay > y) != (by > y) {
                let at = ax + (y - ay) / (by - ay) * (bx - ax);
                *left |= at <= x;
                *right |= at >= x;
            }
            if (ax > x) != (bx > x) {
                let at = ay + (x - ax) / (bx - ax) * (by - ay);
                *below |= at <= y;
                *above |= at >= y;
            }
        }
        met == [true; 4]
    }

    /// What a frame takes: what lies wholly inside, and if it `touches` also what it cuts. What belongs to something
    /// that is taken as well goes along with that. A view is only taken whole, or every frame would take one.
    pub fn framed(&self, sheet: &DrawnSheet, frame: Box2, touches: bool) -> Vec<usize> {
        let is_view = |thing: &DrawnThing| sheet.views.iter().any(|view| view.key == thing.key);
        let is_cut = |index: usize| {
            let mut lines = self.lines(sheet, index);
            let mut rooms = self.rooms(sheet, index);
            lines.any(|[from, to]| frame.meets(from, to))
                || rooms.any(|room| frame.has(room.low) || room.meets(frame.low, frame.high))
        };
        let things = sheet.things.iter().enumerate();
        let taken: Vec<bool> = things
            .map(|(index, thing)| {
                let is_inside = frame.contains(Box2::of(thing));
                !thing.is_hidden && (is_inside || touches && !is_view(thing) && is_cut(index))
            })
            .collect();
        let is_taken = |index: usize| taken.get(index).copied().unwrap_or_default();
        let all = (0..sheet.things.len()).filter(|index| is_taken(*index));
        all.filter(|index| !outwards(&sheet.things, *index).skip(1).any(is_taken))
            .collect()
    }
}

/// Where something that is moved catches: its edges at edges of its like, its middle at their middles. The answer is
/// how much further it has to go, and the place of the line that shows it.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(super) struct Caught {
    pub right: Option<(f64, f64)>,
    pub up: Option<(f64, f64)>,
}

/// What stands between the first and the second stroke of a key: `chain` of `front/chain/below`.
fn kind(key: &str) -> &str {
    key.split('/').nth(1).unwrap_or_default()
}

pub(super) fn catch(
    sheet: &DrawnSheet,
    own: usize,
    at: Box2,
    taken: &[bool],
    reach: f64,
) -> Caught {
    let Some(thing) = sheet.things.get(own) else {
        return Caught::default();
    };
    let others = sheet.things.iter().zip(taken).filter(|(other, is_taken)| {
        !**is_taken && !other.is_hidden && kind(&other.key) == kind(&thing.key)
    });
    let mut caught = Caught::default();
    let least = |best: &mut Option<(f64, f64)>, from: f64, to: f64| {
        let way = to - from;
        if way.abs() <= reach && best.is_none_or(|(least, _)| way.abs() < least.abs()) {
            *best = Some((way, to));
        }
    };
    for (other, _) in others {
        let ([ax, ay], [bx, by]) = (at.low, at.high);
        let ([cx, cy], [dx, dy]) = (other.low, other.high);
        for (best, [low, high], [there, far]) in [
            (&mut caught.right, [ax, bx], [cx, dx]),
            (&mut caught.up, [ay, by], [cy, dy]),
        ] {
            for from in [low, high] {
                for to in [there, far] {
                    least(best, from, to);
                }
            }
            least(best, low.midpoint(high), there.midpoint(far));
        }
    }
    caught
}
