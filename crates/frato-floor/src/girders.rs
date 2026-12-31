//! Girders ("Unterzüge"): beams that carry the joists between the walls, which lie on them or hang in them, and
//! the posts under them.

use frato_geom::{DVec2, GeomError};

use crate::area::{Area, Bound, EPS, Place, Range, nexts, overlap, spans, without};
use crate::error::{FloorError, Note, Result};
use crate::joists::{Hole, Timber};
use crate::output::{Member, Role};
use crate::plan::{Floor, Girder, GirderPlace, MIN_GIRDER, Section};
use crate::walls::{Of, Wall, joints};

/// A girder that joists hang in may be drawn askew by so much (sine of the angle). It is laid square to them.
const ASKEW: f64 = 0.05;
/// A post is no shorter than this.
const SHORTEST_POST: f64 = 100.0;
/// An end this near to a wall lies on it.
const TOUCHES: f64 = 1.0;
/// What the flange of a hanger takes beside a joist, with a little air.
const FLANGE: f64 = 43.0;
/// Most joints of one stretch that move out of the way of a joist.
const MOST_MOVED: usize = 200;

/// What the girders of a floor give.
#[derive(Default)]
pub(crate) struct Girders {
    /// Those that joists lie on, as walls that carry the floor.
    pub walls: Vec<Wall>,
    /// Those that joists hang in, among the timbers of the floor.
    pub flush: Vec<Timber>,
    /// Beams under the joists, and posts.
    pub members: Vec<Member>,
    /// What the layers below the joists leave free.
    pub bodies: Vec<Wall>,
    pub notes: Vec<Note>,
}

/// A girder in the plan of the floor. It runs to the right, or upwards.
struct Line<'a> {
    girder: &'a Girder,
    from: DVec2,
    along: DVec2,
    length: f64,
    half: f64,
    /// How far its underside lies below that of the joists.
    drop: f64,
}

impl<'a> Line<'a> {
    fn new(floor: &Floor, place: &Place, girder: &'a Girder) -> Result<Self> {
        let (mut from, mut to) = (place.plan(girder.from), place.plan(girder.to));
        let is_flush = girder.place == GirderPlace::Flush;
        let way = to - from;
        if way.x < -EPS || way.x < EPS && way.y < 0.0 {
            std::mem::swap(&mut from, &mut to);
        }
        if is_flush {
            let way = (to - from).normalize_or(DVec2::Y);
            if way.y.abs() > ASKEW {
                return Err(FloorError::GirderTurned(girder.id));
            }
            let middle = f64::midpoint(from.y, to.y);
            (from.y, to.y) = (middle, middle);
        }
        let joist = floor.rules.joist.height;
        let height = girder.section.height;
        if is_flush && height < joist - EPS {
            return Err(FloorError::GirderLow(girder.id));
        }
        Ok(Self {
            girder,
            from,
            along: (to - from).normalize_or(DVec2::X),
            length: from.distance(to),
            half: girder.section.width / 2.0,
            drop: if is_flush { height - joist } else { height },
        })
    }

    fn at(&self, u: f64) -> DVec2 {
        self.from + self.along * u
    }

    fn corners(&self, [from, to]: Range) -> [DVec2; 4] {
        let out = self.along.perp() * self.half;
        let (from, to) = (self.at(from), self.at(to));
        [from - out, to - out, to + out, from + out]
    }

    /// From where to where along the girder something lies in the strip that it fills.
    fn shadow(&self, corners: &[DVec2]) -> Option<Range> {
        let seen = |corner: &DVec2| {
            let from = *corner - self.from;
            DVec2::new(from.dot(self.along), self.along.perp_dot(from))
        };
        let mut shape: Vec<DVec2> = corners.iter().map(seen).collect();
        for side in [-1.0, 1.0] {
            shape = up_to(&shape, side, self.half - EPS);
        }
        let ends = shape.iter().map(|corner| corner.x);
        let (low, high) = ends.fold((f64::MAX, f64::MIN), |(low, high), at| {
            (low.min(at), high.max(at))
        });
        (low <= high).then_some([low, high])
    }

    /// The stretches that there is a beam for: it ends at the edge of the floor if it lies in it, and at the walls
    /// that it would run into. One that crosses a gap in the floor is not built there.
    fn stretches(
        &self,
        area: &Area,
        outline: &[DVec2],
        walls: &[Range],
        notes: &mut Vec<Note>,
    ) -> Vec<Range> {
        let whole = vec![[0.0, self.length]];
        if self.girder.place == GirderPlace::Under {
            let width = self.girder.section.width;
            let floor = floor_over(outline, self.from, self.along, width);
            let gaps = floor.iter().zip(floor.iter().skip(1));
            let gaps = gaps.map(|([_, from], [to, _])| [*from, *to]);
            let parted = gaps.fold(whole.clone(), |parted, gap| without(&parted, gap));
            let parted = self.beside(parted, walls);
            // A floor that was drawn with a girder has to stay one, whatever became of the girder.
            if !parted.is_empty() {
                return parted;
            }
            notes.push(Note::NoGirderBearing(self.girder.id));
        }
        let mut stretches = whole;
        if self.girder.place == GirderPlace::Flush {
            let turned = area.corners.iter().map(|c| DVec2::new(c.y, c.x)).collect();
            let strip = [self.from.y - self.half, self.from.y + self.half];
            let floor = spans(&[turned], strip).into_iter().map(|span| {
                let [low, high] = span.range();
                [low - self.from.x, high - self.from.x]
            });
            let within = floor.map(|[low, high]| [low.max(0.0), high.min(self.length)]);
            stretches = within.collect();
        }
        self.beside(stretches, walls)
    }

    /// What of these does not run into a wall and is long enough.
    fn beside(&self, mut stretches: Vec<Range>, walls: &[Range]) -> Vec<Range> {
        if self.drop > EPS {
            for wall in walls {
                stretches = without(&stretches, *wall);
            }
        }
        stretches.retain(|[from, to]| to - from >= MIN_GIRDER);
        stretches
    }

    /// As a wall under the floor.
    fn body(&self, [from, to]: Range, half: f64) -> Wall {
        let id = Of::Girder(self.girder.id);
        Wall::new(id, self.at(from), self.at(to), half)
    }

    fn beam(&self, [from, to]: Range, key: String, place: &Place) -> Outcome<Member> {
        let corner = self.at(from) - self.along.perp() * self.half;
        Ok(Member {
            key,
            role: Role::Girder,
            frame: place.frame_along(corner, -self.drop, self.along)?,
            length: to - from,
            section: self.girder.section,
            cuts: Vec::new(),
            layer: None,
            element: None,
        })
    }

    fn timber(&self, [from, to]: Range, key: String) -> Timber {
        let x = [self.from.x + from, self.from.x + to];
        let middle = f64::midpoint(x[0], x[1]);
        Timber {
            key,
            role: Role::Girder,
            x,
            low: Bound::at(self.from.y - self.half),
            high: Bound::at(self.from.y + self.half),
            middle,
            joint: middle,
            is_across: true,
            opening: None,
            drop: self.drop,
        }
    }
}

type Outcome<T> = std::result::Result<T, GeomError>;

/// Where a floor with these corners lies over any of the width of a line through a point, from low to high as seen from
/// the point.
pub fn floor_over(corners: &[DVec2], from: DVec2, along: DVec2, width: f64) -> Vec<[f64; 2]> {
    let corners = corners.iter().map(|corner| {
        let away = *corner - from;
        DVec2::new(away.dot(along), along.perp_dot(away))
    });
    let corners: Vec<DVec2> = corners.collect();
    let half = width / 2.0 - EPS;
    let mut stops: Vec<f64> = corners.iter().map(|corner| corner.y).collect();
    stops.retain(|y| y.abs() < half);
    stops.extend([-half, half]);
    stops.sort_by(f64::total_cmp);
    let mut pieces: Vec<Range> = Vec::new();
    // No corner lies between two stops, so the floor there is a row of pieces with straight ends.
    for (from, to) in stops.iter().zip(stops.iter().skip(1)) {
        if to - from < 1e-6 {
            continue;
        }
        let crossing = nexts(&corners).filter_map(|(a, b)| {
            let (a, b) = if a.y <= b.y { (a, b) } else { (b, a) };
            let at = |y: f64| a.x + (b.x - a.x) * (y - a.y) / (b.y - a.y);
            (a.y <= *from && b.y >= *to).then(|| [at(*from), at(*to)])
        });
        let mut crossing: Vec<Range> = crossing.collect();
        crossing.sort_by(|a, b| (a[0] + a[1]).total_cmp(&(b[0] + b[1])));
        let (pairs, _) = crossing.as_chunks::<2>();
        let pairs = pairs.iter();
        pieces.extend(pairs.map(|[low, high]| [low[0].min(low[1]), high[0].max(high[1])]));
    }
    pieces.sort_by(|a, b| a[0].total_cmp(&b[0]));
    let mut ranges: Vec<Range> = Vec::new();
    for [low, high] in pieces {
        match ranges.last_mut() {
            Some(last) if low <= last[1] + EPS => last[1] = last[1].max(high),
            _ => ranges.push([low, high]),
        }
    }
    ranges
}

/// The part of a shape whose second coordinate, times `side`, is at most `most`.
fn up_to(shape: &[DVec2], side: f64, most: f64) -> Vec<DVec2> {
    let nexts = shape.iter().cycle().skip(1);
    let steps = shape.iter().zip(nexts).flat_map(|(from, to)| {
        let (a, b) = (most - from.y * side, most - to.y * side);
        let crossing = (a > 0.0) != (b > 0.0);
        let crossing = crossing.then(|| from.lerp(*to, a / (a - b)));
        [(a > 0.0).then_some(*from), crossing]
    });
    steps.flatten().collect()
}

/// Whether a place along a girder lies over a wall or touches it.
fn is_over([low, high]: &Range, at: f64) -> bool {
    (low - TOUCHES..=high + TOUCHES).contains(&at)
}

/// What carries a stretch of a girder, by the places along it.
struct Bearing {
    /// The middles of its posts.
    posts: Vec<f64>,
    /// Those and the middles of the walls under it, without its ends.
    inside: Vec<f64>,
    /// So many of its ends lie on nothing.
    open: usize,
}

/// Posts stand at the ends that no wall carries, and between two bearings evenly, no further apart than their
/// spacing. `walls` are those under the girder, and at the `moved` places a post stands in any case.
fn bearing(line: &Line, [from, to]: Range, walls: &[Range], moved: &[f64]) -> Bearing {
    let start = walls.iter().any(|wall| is_over(wall, from));
    let end = walls.iter().any(|wall| is_over(wall, to));
    let is_inside = |at: &f64| *at > from + TOUCHES && *at < to - TOUCHES;
    let crossing = walls
        .iter()
        .filter(|wall| !is_over(wall, from) && !is_over(wall, to))
        .map(|[low, high]| f64::midpoint(*low, *high))
        .filter(is_inside);
    let mut inside: Vec<f64> = crossing.collect();
    let Some(rule) = line.girder.posts else {
        let open = usize::from(!start) + usize::from(!end);
        inside.sort_by(f64::total_cmp);
        return Bearing {
            posts: Vec::new(),
            inside,
            open,
        };
    };
    let half = rule.section.width / 2.0;
    let mut posts = Vec::new();
    if to - from < 2.0 * rule.section.width && !start && !end {
        posts.push(f64::midpoint(from, to));
    } else {
        let first = if start { from } else { from + half };
        let last = if end { to } else { to - half };
        posts.extend((!start).then_some(first));
        posts.extend((!end).then_some(last));
        posts.extend(moved);
        let mut fixed = inside.clone();
        fixed.extend([first, last]);
        fixed.extend(moved);
        fixed.sort_by(f64::total_cmp);
        for (one, other) in fixed.iter().zip(fixed.iter().skip(1)) {
            let count = ((other - one) / rule.spacing - 1e-9).ceil().max(1.0);
            let between = (1..count as u32).map(|n| one + (other - one) * f64::from(n) / count);
            posts.extend(between);
        }
    }
    posts.sort_by(f64::total_cmp);
    inside.extend(posts.iter().copied().filter(is_inside));
    inside.sort_by(f64::total_cmp);
    Bearing {
        posts,
        inside,
        open: 0,
    }
}

/// What carries a stretch of a girder that joists hang in, and where its pieces meet. A joint over a post that would come
/// behind a joist or the flanges of its hanger moves back with the post, and the posts behind it are spread anew. One over a
/// wall stays.
fn joined(
    line: &Line,
    stretch: Range,
    longest: f64,
    on: (&[Range], &[Range]),
) -> (Bearing, Vec<f64>) {
    let (walls, joists) = on;
    let [from, to] = stretch;
    let mut moved: Vec<f64> = Vec::new();
    loop {
        let bearing = bearing(line, stretch, walls, &moved);
        let places: Vec<(f64, f64)> = bearing.inside.iter().map(|at| (*at, 0.0)).collect();
        let joints = joints(from, to, longest, &places);
        let next = joints.iter().find_map(|at| {
            let is_post = bearing.posts.iter().any(|post| (post - at).abs() < EPS);
            let place = clear_of(joists, *at).filter(|_| is_post)?;
            (place < at - EPS && place > from + MIN_GIRDER).then_some(place)
        });
        match next.filter(|_| moved.len() < MOST_MOVED) {
            Some(place) => moved.push(place),
            None => return (bearing, joints),
        }
    }
}

/// The nearest place at `at` or before it that no joist and no flange beside one covers; if the joists are too near to
/// each other for that, one that no joist covers.
fn clear_of(joists: &[Range], at: f64) -> Option<f64> {
    [FLANGE, 0.0].into_iter().find_map(|room| {
        let mut place = at;
        // Each step leaves a joist behind.
        for _ in 0..=joists.len() {
            let covers = |x: &&Range| x[0] - room + EPS < place && place < x[1] + room - EPS;
            match joists.iter().find(covers) {
                Some(x) if room > 0.0 && at - place > 2.0 * (x[1] - x[0] + room) => return None,
                Some(x) => place = x[0] - room,
                None => return Some(place),
            }
        }
        None
    })
}

/// The girders of a floor. `area` is what the joists may take, `walls` are those of the floor, and `joists` lie along the
/// floor and across it as given, as far as they are known.
pub(crate) fn girders(
    floor: &Floor,
    area: &Area,
    place: &Place,
    holes: &[Hole],
    walls: &[Wall],
    joists: &[Timber],
) -> Result<Girders> {
    let mut out = Girders::default();
    let mut laid: Vec<(Line, Vec<Range>)> = Vec::new();
    let outline: Vec<DVec2> = floor.corners.iter().map(|c| place.plan(*c)).collect();
    for girder in &floor.girders {
        let id = girder.id;
        let line = Line::new(floor, place, girder)?;
        let carrying = walls.iter().filter(|wall| !wall.is_on_top);
        let under: Vec<Range> = carrying
            .filter_map(|wall| line.shadow(&wall.body()))
            .collect();
        let mut stretches = line.stretches(area, &outline, &under, &mut out.notes);
        if girder.place == GirderPlace::Under
            && !joists.is_empty()
            && out.notes.last() != Some(&Note::NoGirderBearing(id))
        {
            let mut kept = stretches.clone();
            kept.retain(|&piece| crate::bearing::carries(&line.body(piece, line.half), joists));
            if kept.is_empty() {
                // Older drawings keep their parts. The command that moves the edge
                // or lays this girder deals with a line that has no bearing.
                out.notes.push(Note::NoGirderBearing(id));
            } else if kept.len() != stretches.len() {
                out.notes.push(Note::ShortGirderBearing(id));
                stretches = kept;
            }
        }
        if stretches.is_empty() {
            return Err(FloorError::GirderNowhere(id));
        }
        for hole in holes {
            let is_flush = girder.place == GirderPlace::Flush;
            let (x, y) = if is_flush {
                (hole.headers, hole.outer)
            } else {
                (hole.x, hole.y)
            };
            let corners = [(x[0], y[0]), (x[1], y[0]), (x[1], y[1]), (x[0], y[1])];
            let corners = corners.map(DVec2::from);
            let shadow = line.shadow(&corners);
            if !shadow.is_some_and(|shadow| stretches.iter().any(|own| overlap(*own, shadow))) {
                continue;
            }
            if is_flush {
                return Err(FloorError::GirderInOpening {
                    girder: id,
                    opening: hole.id,
                });
            }
            out.notes.push(Note::GirderUnderOpening {
                girder: id,
                opening: hole.id,
            });
        }
        for (other, theirs) in &laid {
            // One that lies wholly between the joists is above one that lies under them.
            if other.drop.min(line.drop) <= EPS && other.girder.place != girder.place {
                continue;
            }
            let shadows = theirs
                .iter()
                .filter_map(|stretch| line.shadow(&other.corners(*stretch)));
            if shadows
                .into_iter()
                .any(|shadow| stretches.iter().any(|own| overlap(*own, shadow)))
            {
                return Err(FloorError::GirdersCross {
                    first: other.girder.id,
                    second: id,
                });
            }
        }
        let is_flush = girder.place == GirderPlace::Flush;
        let own = [line.from.y - line.half, line.from.y + line.half];
        let hung = joists
            .iter()
            .filter(|t| is_flush && !t.is_across && overlap(t.y(), own));
        let hung: Vec<Range> = hung.map(|t| t.x.map(|x| x - line.from.x)).collect();
        lay(floor, place, &line, (&stretches, &under, &hung), &mut out)?;
        laid.push((line, stretches));
    }
    Ok(out)
}

/// The timbers of one girder. `walls` are those in its way or under it, `joists` those that hang in it.
fn lay(
    floor: &Floor,
    place: &Place,
    line: &Line,
    (stretches, walls, joists): (&[Range], &[Range], &[Range]),
    out: &mut Girders,
) -> Result<()> {
    let id = line.girder.id;
    let is_below = line.drop > EPS;
    let (mut open, mut is_long, mut number) = (0, false, 0);
    for (index, stretch) in stretches.iter().enumerate() {
        // It ends at the walls that it would run into, and they do not carry it.
        let under: &[Range] = if is_below { &[] } else { walls };
        let longest = floor.rules.longest;
        let (bearing, joints) = joined(line, *stretch, longest, (under, joists));
        open += bearing.open;
        let [from, to] = *stretch;
        let name = match index {
            0 => format!("g{id}/beam"),
            _ => format!("g{id}/beam.{index}"),
        };
        let mut start = from;
        for (piece, end) in joints.into_iter().chain([to]).enumerate() {
            is_long |= end - start > floor.rules.longest + EPS;
            let key = match piece {
                0 => name.clone(),
                _ => format!("{name}+{piece}"),
            };
            if line.girder.place == GirderPlace::Flush {
                out.flush.push(line.timber([start, end], key));
            } else {
                let beam = line.beam([start, end], key, place);
                out.members.push(beam.map_err(|_| FloorError::Unsolved)?);
            }
            start = end;
        }
        if line.girder.place == GirderPlace::Under {
            out.walls.push(line.body(*stretch, line.half));
        }
        if is_below {
            // A little into the wall, so that no sliver of a layer is left where it only touches that.
            let meets = |at: f64| walls.iter().any(|wall| is_over(wall, at));
            let into = |at: f64| if meets(at) { TOUCHES } else { 0.0 };
            out.bodies
                .push(line.body([from - into(from), to + into(to)], line.half));
        }
        let Some(rule) = line.girder.posts else {
            continue;
        };
        let foot = rule.foot.unwrap_or(floor.foot);
        let length = floor.level - line.drop - foot;
        if length < SHORTEST_POST {
            return Err(FloorError::PostsTooShort(id));
        }
        let Section { width, height } = rule.section;
        for middle in bearing.posts {
            let half = width / 2.0;
            if !is_below || height > line.girder.section.width + EPS {
                out.bodies
                    .push(line.body([middle - half, middle + half], height / 2.0));
            }
            let corner = line.at(middle - half) - line.along.perp() * height / 2.0;
            let frame = place.upright(corner, foot - floor.level, line.along);
            out.members.push(Member {
                key: format!("g{id}/post{number}"),
                role: Role::Post,
                frame: frame.map_err(|_| FloorError::Unsolved)?,
                length,
                section: rule.section,
                cuts: Vec::new(),
                layer: None,
                element: None,
            });
            number += 1;
        }
    }
    if open > 0 {
        out.notes.push(Note::GirderEnds {
            girder: id,
            ends: open,
        });
    }
    if is_long {
        out.notes.push(Note::LongGirder(id));
    }
    Ok(())
}
