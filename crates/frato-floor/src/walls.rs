//! The walls under the floor and on it, and its girders: which joists they carry, how far apart, and where
//! joists meet that are made of pieces.

use std::collections::BTreeSet;
use std::fmt;

use frato_geom::DVec2;

use crate::area::{Area, Bound, EPS, Place, Range, is_straight, overlap, without};
use crate::beside::{Room, put_beside, reaches, spliced};
use crate::division::Cells;
use crate::error::{FloorError, Result};
use crate::joists::{Layout, SHORTEST, Timber};
use crate::output::{Role, Spliced};
use crate::plan::{Floor, JoistRules, MAX_PARTS, PieceJoint, Support};

/// What joists lie on, as the keys of the parts name it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Of {
    Wall(u32),
    Girder(u32),
}

impl Of {
    pub fn number(self) -> u32 {
        match self {
            Self::Wall(id) | Self::Girder(id) => id,
        }
    }
}

impl fmt::Display for Of {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Wall(id) => write!(f, "w{id}"),
            Self::Girder(id) => write!(f, "g{id}"),
        }
    }
}

/// A wall in the plan of the floor, or a girder that carries joists like one.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Wall {
    pub id: Of,
    from: DVec2,
    to: DVec2,
    along: DVec2,
    /// Half of the depth of its studs.
    pub half: f64,
    left: f64,
    right: f64,
    pub is_on_top: bool,
}

impl Support {
    /// A floor can end at the inner face. Allow the same millimetre at
    /// either end and on either side, but not a whole half-width beyond an end.
    pub fn meets_floor(&self, corners: &[DVec2], beside: bool) -> bool {
        let length = self.from.distance(self.to);
        if self.width <= 0.0 || length <= 1.0 {
            return false;
        }
        let along = (self.to - self.from) / length;
        let (middle, width) = if beside {
            (
                self.from + along.perp() * ((self.left - self.right) / 2.0),
                self.left + self.right,
            )
        } else {
            (self.from, self.width)
        };
        crate::floor_over(corners, middle, along, width + 2.0)
            .iter()
            .any(|[lo, hi]| *lo < length + 1.0 && *hi > -1.0)
    }
}

pub(crate) fn walls(floor: &Floor, place: &Place) -> Vec<Wall> {
    let walls = floor.walls.iter().map(|wall| {
        let (from, to) = (place.plan(wall.from), place.plan(wall.to));
        Wall {
            left: wall.left,
            right: wall.right,
            is_on_top: wall.on_top,
            ..Wall::new(Of::Wall(wall.id), from, to, wall.width / 2.0)
        }
    });
    walls.collect()
}

fn ordered(a: f64, b: f64) -> Range {
    [a.min(b), a.max(b)]
}

impl Wall {
    /// One that is as thick as its studs and carries the floor.
    pub fn new(id: Of, from: DVec2, to: DVec2, half: f64) -> Self {
        Self {
            id,
            from,
            to,
            along: (to - from).normalize_or(DVec2::X),
            half,
            left: half,
            right: half,
            is_on_top: false,
        }
    }

    pub fn runs_along(&self) -> bool {
        let way = self.to - self.from;
        is_straight(way.x, way.y)
    }

    pub fn runs_across(&self) -> bool {
        let way = self.to - self.from;
        is_straight(way.y, way.x)
    }

    pub fn x(&self) -> Range {
        ordered(self.from.x, self.to.x)
    }

    pub fn y(&self) -> Range {
        ordered(self.from.y, self.to.y)
    }

    /// The studs of a wall that runs with the joists.
    pub fn studs_across(&self) -> Range {
        let middle = (self.from.x + self.to.x) / 2.0;
        [middle - self.half, middle + self.half]
    }

    /// The corners of the whole wall, anticlockwise.
    pub fn body(&self) -> [DVec2; 4] {
        let out = self.along.perp();
        let (left, right) = (out * self.left, -out * self.right);
        [
            self.from + right,
            self.to + right,
            self.to + left,
            self.from + left,
        ]
    }

    /// Whether a point is no further from its studs than this.
    pub fn is_near(&self, point: DVec2, by: f64) -> bool {
        let from = point - self.from;
        let length = self.from.distance(self.to);
        let (along, aside) = (from.dot(self.along), from.perp_dot(self.along));
        (-by..=length + by).contains(&along) && aside.abs() <= self.half + by
    }

    /// How far a line along the joists runs over it, for each millimetre square to it.
    pub fn slant(&self) -> f64 {
        if self.runs_along() {
            1.0
        } else {
            1.0 / self.along.x.abs()
        }
    }

    /// Whether it runs with a line rather than across it, and for a while no further from that than `by`.
    pub fn is_beside(&self, from: DVec2, to: DVec2, by: f64) -> bool {
        let along = (to - from).normalize_or_zero();
        let ends = [self.from, self.to].map(|end| (end - from).dot(along));
        let low = ordered(ends[0], ends[1])[0].max(0.0);
        let high = ordered(ends[0], ends[1])[1].min(from.distance(to));
        let aside = |at: f64| {
            let part = (at - ends[0]) / (ends[1] - ends[0]);
            (self.from.lerp(self.to, part) - from).perp_dot(along).abs()
        };
        self.along.dot(along).abs() > std::f64::consts::FRAC_1_SQRT_2
            && high - low >= by
            && aside(low).min(aside(high)) <= self.half + by
    }

    /// The corners of its studs, anticlockwise.
    pub fn studs(&self) -> [DVec2; 4] {
        Self {
            left: self.half,
            right: self.half,
            ..*self
        }
        .body()
    }

    /// Whether some of its studs lie in the line of a joist here, however far along that.
    pub fn is_in_line(&self, joist: Range) -> bool {
        let xs = self.studs().map(|corner| corner.x);
        let low = xs.into_iter().fold(f64::MAX, f64::min);
        overlap([low, xs.into_iter().fold(f64::MIN, f64::max)], joist)
    }

    /// How far its middle goes along the joists for each millimetre across them.
    pub fn slope(&self) -> f64 {
        self.along.y / self.along.x
    }

    /// From where to where it carries a line across the joists, as far as it is under the one at `x` and `y`.
    pub fn under(&self, x: f64, y: f64) -> Option<Range> {
        if self.is_on_top {
            return None;
        }
        if self.runs_along() {
            let [low, high] = self.y();
            return (low - EPS..=high + EPS)
                .contains(&y)
                .then(|| self.studs_across());
        }
        let at = self.from.y + (x - self.from.x) * self.slope();
        let half = self.half / self.along.x.abs();
        ((at - y).abs() <= half + EPS).then(|| self.x())
    }

    /// Where its middle passes under a timber as wide as `width` whose middle lies at `x`, and how far
    /// its studs reach from there along the timber.
    pub fn crossing(&self, x: f64, width: f64) -> Option<(f64, f64)> {
        if self.is_on_top || self.runs_along() {
            return None;
        }
        let [low, high] = self.x();
        ((low - width)..=(high + width)).contains(&x).then(|| {
            let slope = self.along.y / self.along.x;
            (
                self.from.y + (x - self.from.x) * slope,
                self.half / self.along.x.abs(),
            )
        })
    }
}

/// Where two pieces of a joist meet, over a wall.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Meeting {
    pub at: f64,
    /// So far each piece runs past that.
    pub reach: f64,
    /// How far the middle of the wall goes along the joists for each millimetre across them.
    pub slope: f64,
    /// The furthest that a piece gets from `at`, also when both stand aside over an askew wall.
    pub most: f64,
    /// Over an askew wall no piece stands beside the one before it: no joint of the sheets that crosses the wall would
    /// lie on both.
    pub is_askew: bool,
}

/// A joist between girders and ends of elements, in its pieces.
pub(crate) struct Run {
    pub pieces: Vec<Timber>,
    /// One less than there are pieces.
    pub meetings: Vec<Meeting>,
    /// The number of the whole joist: those that a girder parts belong together.
    pub joist: usize,
}

/// How many joists have a piece that is longer than they may be, as it is sawn.
fn too_long(rules: &JoistRules, runs: &[Run], splices: &[Spliced]) -> usize {
    let ends: BTreeSet<usize> = splices.iter().map(|own| own.first).collect();
    let mut first = 0;
    let mut long = BTreeSet::new();
    for run in runs {
        for (at, piece) in run.pieces.iter().enumerate() {
            let [low, high] = if run.meetings.is_empty() || rules.joint == PieceJoint::Butt {
                piece.y()
            } else {
                reaches(piece)
            };
            // A piece that is spliced gets longer by its half of the lap.
            let place = first + at;
            let both = [place.checked_sub(1), Some(place)].into_iter().flatten();
            let laps = both.filter(|end| ends.contains(end)).count();
            let more = laps as f64 * rules.lap_length() / 2.0;
            if !piece.is_across && high - low + more > rules.longest + EPS {
                long.insert(run.joist);
            }
        }
        first += run.pieces.len();
    }
    long.len()
}

/// Lets the joists end at the girders they hang in and where elements end, makes those that are too long, or all of
/// them if the rules want that, of pieces that meet over the middle of a wall, and measures how far apart is what
/// carries them.
pub(crate) fn joints_over_walls(
    rules: &JoistRules,
    area: &Area,
    walls: &[Wall],
    cells: &Cells,
    layout: &mut Layout,
) -> Result<()> {
    let timbers = std::mem::take(&mut layout.timbers);
    let flush = timbers.iter().filter(|timber| timber.role == Role::Girder);
    let flush: Vec<(Range, Range)> = flush.map(|girder| (girder.x, girder.y())).collect();
    let mut runs: Vec<Run> = Vec::with_capacity(timbers.len());
    let mut count = 0;
    for (joist, timber) in timbers.into_iter().enumerate() {
        if timber.is_across {
            count += 1;
            runs.push(Run {
                pieces: vec![timber],
                meetings: Vec::new(),
                joist,
            });
            continue;
        }
        let girders = flush.iter().filter(|(x, _)| overlap(*x, timber.x));
        let girders: Vec<Range> = girders.map(|(_, y)| *y).collect();
        let mut number = 0;
        let fields = between(&timber, &girders);
        let is_apart = fields.len() > 1 || !girders.is_empty();
        let fields = fields.into_iter().flat_map(|field| cells.rows_of(field));
        let fields: Vec<Timber> = fields.collect();
        let is_apart = is_apart || fields.len() > 1;
        for field in fields {
            let [low, high] = field.y();
            if high - low < rules.shortest.max(SHORTEST) - EPS && is_apart {
                layout.short += 1;
                continue;
            }
            let (meetings, clear) = joints_in(rules, walls, &field, &girders);
            layout.span = clear.into_iter().chain(layout.span).reduce(f64::max);
            let mut pieces = Vec::with_capacity(meetings.len() + 1);
            let mut from = field.low;
            let ends = meetings.iter().map(|own| Bound::at(own.at));
            for to in ends.chain([field.high]) {
                pieces.push(Timber {
                    key: match number {
                        0 => timber.key.clone(),
                        _ => format!("{}+{number}", timber.key),
                    },
                    low: from,
                    high: to,
                    ..timber.clone()
                });
                from = Bound::at(to.square);
                number += 1;
            }
            count += pieces.len();
            runs.push(Run {
                pieces,
                meetings,
                joist,
            });
        }
        if count > MAX_PARTS {
            return Err(FloorError::TooManyParts);
        }
    }
    match rules.joint {
        PieceJoint::Butt => {}
        PieceJoint::Beside => {
            let room = Room {
                area,
                walls,
                cells,
                holes: &layout.holes,
                width: rules.joist.width,
                strip: 2.0 * rules.blocking.width.unwrap_or(rules.joist.width),
            };
            (layout.butted, layout.breaks) = put_beside(&room, &mut runs);
        }
        PieceJoint::Splice => {
            (layout.butted, layout.splices) = spliced(&runs, &layout.holes, rules.lap_length());
        }
    }
    layout.long = too_long(rules, &runs, &layout.splices);
    layout.timbers = runs.into_iter().flat_map(|run| run.pieces).collect();
    Ok(())
}

/// What is left of a timber between the girders that it hangs in.
fn between(timber: &Timber, girders: &[Range]) -> Vec<Timber> {
    let mut timber = timber.clone();
    let width = timber.x[1] - timber.x[0];
    // One may lie where only the point of a slanting end reaches.
    for [from, to] in girders {
        let [low, high] = timber.y();
        if *from > high - EPS && *from < timber.high.tip(f64::min, f64::max) - EPS {
            timber.high = timber.high.up_to(*from, width, f64::min);
        }
        if *to < low + EPS && *to > timber.low.tip(f64::max, f64::min) + EPS {
            timber.low = timber.low.up_to(*to, width, f64::max);
        }
    }
    let mut left = vec![timber.y()];
    for girder in girders {
        left = without(&left, *girder);
    }
    let bound = |at: f64, own: Bound| if at == own.square { own } else { Bound::at(at) };
    let fields = left.into_iter().map(|[low, high]| Timber {
        low: bound(low, timber.low),
        high: bound(high, timber.high),
        ..timber.clone()
    });
    fields.collect()
}

/// Where the pieces of a timber meet, and how long the stretches of it are that nothing carries.
fn joints_in(
    rules: &JoistRules,
    walls: &[Wall],
    timber: &Timber,
    girders: &[Range],
) -> (Vec<Meeting>, Vec<f64>) {
    let [low, high] = timber.y();
    let width = timber.x[1] - timber.x[0];
    let mut carried: Vec<(f64, f64)> = walls
        .iter()
        .filter_map(|wall| wall.crossing(timber.middle, width))
        .filter(|(at, half)| at + half > low + EPS && at - half < high - EPS)
        .collect();
    // The ends that hang in a girder.
    let hung = girders
        .iter()
        .filter(|[from, to]| (from - high).abs() < EPS || (to - low).abs() < EPS);
    carried.extend(hung.map(|[from, to]| (f64::midpoint(*from, *to), (to - from) / 2.0)));
    carried.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut stretches = Vec::new();
    for ((a, half_a), (b, half_b)) in carried.iter().zip(carried.iter().skip(1)) {
        // Where a wall runs under all of it a joist carries nothing.
        let mut free = vec![[a + half_a, b - half_b]];
        for wall in walls.iter().filter(|w| !w.is_on_top && w.runs_along()) {
            if overlap(wall.studs_across(), timber.x) {
                free = without(&free, wall.y());
            }
        }
        let clear = free.iter().map(|[low, high]| high - low);
        stretches.extend(clear.filter(|clear| *clear > 0.0));
    }
    let least = rules.shortest.max(SHORTEST);
    let inside = carried.iter().filter(|(at, half)| {
        let least = least.max(*half + 2.0 * EPS);
        at - low >= least && high - at >= least
    });
    let inside = inside.map(|(at, half)| {
        let on = walls.iter().find(|wall| {
            let own = wall.crossing(timber.middle, width);
            own.is_some_and(|(own, _)| (own - at).abs() < EPS)
        });
        let is_askew = on.is_some_and(|wall| !wall.runs_across());
        let slope = on.filter(|_| is_askew).map_or(0.0, Wall::slope);
        let aside = match rules.joint {
            PieceJoint::Beside => slope.abs() * stack_width(timber),
            PieceJoint::Butt | PieceJoint::Splice => 0.0,
        };
        let reach = match rules.joint {
            // Both pieces lie on the whole wall.
            PieceJoint::Beside if !is_askew => (rules.overlap / 2.0).max(*half),
            PieceJoint::Butt | PieceJoint::Beside => 0.0,
            PieceJoint::Splice => rules.lap_length() / 2.0,
        };
        Meeting {
            at: *at,
            reach,
            slope,
            most: reach + aside,
            is_askew,
        }
    });
    // What runs past a joint has to end before the end of the joist.
    let mut inside: Vec<Meeting> = inside
        .filter(|own| {
            own.most == 0.0 || (own.at - own.most > low + EPS && own.at + own.most < high - EPS)
        })
        .collect();
    // A line of several walls is one place, and pieces in one line do not reach each other.
    inside.dedup_by(|next, last| next.at - last.at < least.max(next.most + last.most));
    if !rules.split {
        let places: Vec<(f64, f64)> = inside.iter().map(|own| (own.at, own.most)).collect();
        let joints = joints(low, high, rules.longest, &places);
        inside.retain(|own| joints.contains(&own.at));
    }
    (inside, stretches)
}

/// How wide a joist is with the other one of a double one.
pub(crate) fn stack_width(timber: &Timber) -> f64 {
    let width = timber.x[1] - timber.x[0];
    let aside = f64::midpoint(timber.x[0], timber.x[1]) - timber.middle;
    if aside.abs() > EPS {
        2.0 * width
    } else {
        width
    }
}

/// The fewest of the `places`, ascending, that leave no piece longer than `longest`. Each has how far the pieces run
/// past it. Where there is none near enough the next one has to do.
pub(crate) fn joints(low: f64, high: f64, longest: f64, places: &[(f64, f64)]) -> Vec<f64> {
    let mut joints = Vec::new();
    // The last joint, and where the piece after it begins.
    let (mut last, mut from) = (low, low);
    while high - from > longest + EPS {
        let ahead = places.iter().copied().filter(|(at, _)| *at > last + EPS);
        let near = ahead
            .clone()
            .take_while(|(at, reach)| at + reach - from <= longest + EPS);
        let Some((next, reach)) = near.last().or_else(|| ahead.clone().next()) else {
            break;
        };
        joints.push(next);
        (last, from) = (next, next - reach);
    }
    joints
}
