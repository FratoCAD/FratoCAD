//! Where the rafters go: the places along the eaves, and what a line across a surface runs into.

use frato_geom::DVec2;
use frato_wall::RaftersAtJoint;

use crate::division::Joint;
use crate::error::{Hand, Result, RoofError};
use crate::framing::Row;
use crate::roof::{Line, LineKind, Roof, Surface, inside};
use crate::rules::{FramingRules, MAX_MEMBERS, Spacing, StartEdge};

/// Two ends this near are the same corner of the roof, in millimetres.
pub(crate) const SAME: f64 = 0.1;
/// Beside a corner the lines are looked at this far to both sides.
const ASIDE: f64 = 0.05;

/// A straight line across a surface, from one line of the roof to another.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Chord {
    pub from: f64,
    pub to: f64,
    /// The lines at its ends, by index.
    pub first: usize,
    pub last: usize,
}

/// The direction of the eaves of a surface, with the house on the left.
pub(crate) fn eaves_direction(surface: &Surface) -> DVec2 {
    -surface.uphill.perp()
}

pub(crate) fn lines_of(roof: &Roof, surface: usize) -> impl Iterator<Item = (usize, &Line)> {
    roof.lines
        .iter()
        .enumerate()
        .filter(move |(_, line)| line.surface == surface || line.other == Some(surface))
}

/// The parts of the line `across . p = at` inside a surface, measured along `along`. The borders are
/// looked up at `look` and their places worked out for `at`.
pub(crate) fn chords_beside(
    roof: &Roof,
    surface: usize,
    (across, along): (DVec2, DVec2),
    at: f64,
    look: f64,
) -> Vec<Chord> {
    let mut crossings: Vec<(f64, f64, usize)> = Vec::new();
    for (index, line) in lines_of(roof, surface) {
        let (start, end) = (line.start.truncate(), line.end.truncate());
        let (a, b) = (across.dot(start), across.dot(end));
        if (a > look) != (b > look) {
            let place = |at: f64| {
                let share = (at - a) / (b - a);
                along.dot(start) + (along.dot(end) - along.dot(start)) * share
            };
            crossings.push((place(look), place(at), index));
        }
    }
    crossings.sort_by(|a, b| a.0.total_cmp(&b.0));
    let chord = |pair: &[(f64, f64, usize)]| match pair {
        [(_, from, first), (_, to, last)] => Some(Chord {
            from: *from,
            to: *to,
            first: *first,
            last: *last,
        }),
        _ => None,
    };
    crossings.chunks(2).filter_map(chord).collect()
}

/// The same where the line may run through a corner of the surface: of both borders that meet there,
/// the one that matters more to a rafter counts.
pub(crate) fn chords(roof: &Roof, surface: usize, axes: (DVec2, DVec2), at: f64) -> Vec<Chord> {
    let below = chords_beside(roof, surface, axes, at, at - ASIDE);
    let above = chords_beside(roof, surface, axes, at, at + ASIDE);
    let rank = |line: usize| match roof.lines.get(line).map(|line| line.kind) {
        Some(LineKind::Eaves | LineKind::Ridge | LineKind::TopEdge) => 3,
        Some(LineKind::Break) => 2,
        Some(LineKind::Verge) | None => 0,
        Some(_) => 1,
    };
    let near = |a: f64, b: f64| (a - b).abs() < 1.0;
    let alike = below.len() == above.len()
        && below
            .iter()
            .zip(&above)
            .all(|(a, b)| near(a.from, b.from) && near(a.to, b.to));
    let total = |chords: &[Chord]| chords.iter().map(|c| c.to - c.from).sum::<f64>();
    if alike {
        below
            .into_iter()
            .zip(above)
            .map(|(a, b)| {
                let low = if rank(a.first) >= rank(b.first) { a } else { b };
                let high = if rank(a.last) >= rank(b.last) { a } else { b };
                Chord {
                    from: low.from,
                    first: low.first,
                    to: high.to,
                    last: high.last,
                }
            })
            .collect()
    } else if total(&below) > total(&above) {
        below
    } else {
        above
    }
}

/// Surfaces whose rafters stand opposite or above each other, and the places of the rafters along
/// `dir`, in that order.
pub(crate) struct Spread {
    pub surfaces: Vec<usize>,
    /// The same surfaces by the sides of the ridge: those above each other in one.
    pub halves: Vec<Vec<usize>>,
    pub dir: DVec2,
    /// From where to where the surfaces reach.
    pub ends: (f64, f64),
    pub places: Vec<Stand>,
}

/// A place along the eaves where rafters stand.
pub(crate) struct Stand {
    pub at: f64,
    pub row: Row,
    /// The halves on which none stands there, as a joint of theirs alone has its own.
    lacking: Vec<usize>,
    /// Rafters with the same number stand opposite each other.
    pub number: usize,
}

impl Stand {
    fn everywhere((at, row): (f64, Row)) -> Self {
        Self {
            at,
            row,
            lacking: Vec::new(),
            number: 0,
        }
    }
}

impl Spread {
    /// The half that a surface belongs to.
    fn half(&self, surface: usize) -> Option<usize> {
        self.halves.iter().position(|own| own.contains(&surface))
    }

    /// Where rafters go on a surface.
    pub fn places_on(&self, surface: usize) -> impl Iterator<Item = &Stand> {
        let half = self.half(surface);
        let places = self.places.iter();
        places.filter(move |place| half.is_none_or(|half| !place.lacking.contains(&half)))
    }

    /// Whether one of its surfaces rises from a side.
    pub fn has_side(&self, roof: &Roof, side: usize) -> bool {
        let mut own = self.surfaces.iter().filter_map(|s| roof.surfaces.get(*s));
        own.any(|surface| surface.sides.contains(&side))
    }
}

/// Where a rafter has to stand: a place, and the direction along the eaves for which that holds.
pub(crate) type Kept = (DVec2, DVec2);

/// Why a rafter stands at a place of its own.
#[derive(Clone, Copy)]
enum Fixed {
    /// At the verge of this side.
    Verge(usize),
    /// At the end of a hipped ridge, or beside a wall.
    Other,
    /// Over the header behind a dormer.
    Header,
}

pub(crate) fn spreads(
    roof: &Roof,
    rules: &FramingRules,
    joints: &[Joint],
    kept: Option<Kept>,
) -> Result<Vec<Spread>> {
    let mut out = Vec::new();
    let mut total = 0.0;
    for surfaces in groups(roof) {
        let Some(first) = surfaces.first().and_then(|s| roof.surfaces.get(*s)) else {
            continue;
        };
        let dir = eaves_direction(first);
        let corners = surfaces
            .iter()
            .filter_map(|s| roof.surfaces.get(*s))
            .flat_map(|surface| &surface.polygon);
        let (low, high) = corners.fold((f64::MAX, f64::MIN), |(low, high), corner| {
            let u = dir.dot(corner.truncate());
            (low.min(u), high.max(u))
        });
        let (Spacing::Even { largest: distance } | Spacing::Fixed { distance, .. }) = rules.spacing;
        total += (high - low) / distance * surfaces.len() as f64;
        if total > MAX_MEMBERS as f64 {
            return Err(RoofError::TooManyMembers(MAX_MEMBERS));
        }
        let places = places(roof, rules, (&surfaces, dir), (low, high), kept);
        let mut spread = Spread {
            halves: halves(roof, &surfaces),
            surfaces,
            dir,
            ends: (low, high),
            places: places.into_iter().map(Stand::everywhere).collect(),
        };
        let own = joints.iter();
        let own = own.filter(|joint| spread.has_side(roof, joint.side));
        for joint in own.collect::<Vec<_>>() {
            let is_own = |half: &&Vec<usize>| {
                let mut own = half.iter().filter_map(|index| roof.surfaces.get(*index));
                !joint.alone || own.any(|surface| surface.sides.contains(&joint.side))
            };
            let halves = spread.halves.iter().enumerate();
            let halves = halves.filter(|(_, half)| is_own(half));
            let halves: Vec<usize> = halves.map(|(index, _)| index).collect();
            let count = spread.halves.len();
            let at = dir.dot(joint.at);
            at_joint(&mut spread.places, at, joint, rules, (&halves, count));
        }
        let places = &mut spread.places;
        places.sort_by(|a, b| a.at.total_cmp(&b.at));
        let mut before: Option<(f64, usize)> = None;
        for place in places {
            place.number = match before {
                Some((at, number)) if place.at - at < SAME => number,
                Some((_, number)) => number + 1,
                None => 0,
            };
            before = Some((place.at, place.number));
        }
        out.push(spread);
    }
    Ok(out)
}

/// Puts the rafters of a joint between two elements in, instead of those that are in their way: on these of so many
/// halves.
fn at_joint(
    places: &mut Vec<Stand>,
    at: f64,
    joint: &Joint,
    rules: &FramingRules,
    (halves, count): (&[usize], usize),
) {
    let width = rules.rafter.width;
    let own = match joint.rafters {
        RaftersAtJoint::Own => vec![
            (at - width / 2.0, Some(Hand::Left)),
            (at + width / 2.0, Some(Hand::Right)),
        ],
        RaftersAtJoint::Shared => vec![(at, None)],
        RaftersAtJoint::Between => Vec::new(),
    };
    for place in &mut *places {
        let mut own = own.iter();
        if own.any(|(other, _)| (other - place.at).abs() < width - ASIDE) {
            place.lacking.extend(halves);
        }
    }
    places.retain(|place| !(0..count).all(|half| place.lacking.contains(&half)));
    let lacking: Vec<usize> = (0..count).filter(|half| !halves.contains(half)).collect();
    places.extend(own.into_iter().map(|(at, hand)| Stand {
        at,
        row: Row::Joint(joint.name, hand),
        lacking: lacking.clone(),
        number: 0,
    }));
}

/// These surfaces apart by the sides that they rise from: those above each other stay together.
pub(crate) fn halves(roof: &Roof, surfaces: &[usize]) -> Vec<Vec<usize>> {
    let sides = |index: usize| roof.surfaces.get(index).map_or(&[][..], |own| &own.sides);
    let mut halves: Vec<Vec<usize>> = Vec::new();
    for surface in surfaces {
        let own = sides(*surface);
        let mut joined = vec![*surface];
        // It may be the link between some that were apart so far.
        halves.retain(|half| {
            let mut all = half.iter().flat_map(|index| sides(*index));
            let is_apart = !all.any(|side| own.contains(side));
            if !is_apart {
                joined.extend(half);
            }
            is_apart
        });
        joined.sort_unstable();
        halves.push(joined);
    }
    halves.sort_unstable();
    halves
}

/// Surfaces of one side, and those on both sides of a level ridge, belong together.
pub(crate) fn groups(roof: &Roof) -> Vec<Vec<usize>> {
    let count = roof.surfaces.len();
    let mut group: Vec<usize> = (0..count).collect();
    let mut join = |a: usize, b: usize| {
        let names = (group.get(a).copied(), group.get(b).copied());
        if let (Some(a), Some(b)) = names {
            for name in &mut group {
                if *name == a.max(b) {
                    *name = a.min(b);
                }
            }
        }
    };
    for (i, a) in roof.surfaces.iter().enumerate() {
        for (j, b) in roof.surfaces.iter().enumerate().skip(i + 1) {
            if a.sides.iter().any(|side| b.sides.contains(side)) {
                join(i, j);
            }
        }
    }
    for line in &roof.lines {
        if let Some(other) = line.other
            && is_level_ridge(roof, line)
        {
            join(line.surface, other);
        }
    }
    let mut out: Vec<Vec<usize>> = vec![Vec::new(); count];
    for (surface, name) in group.iter().enumerate() {
        if let Some(members) = out.get_mut(*name) {
            members.push(surface);
        }
    }
    out.retain(|members| !members.is_empty());
    out
}

/// A ridge between two surfaces that fall in exactly opposite directions.
pub(crate) fn is_level_ridge(roof: &Roof, line: &Line) -> bool {
    let uphill = |index: usize| roof.surfaces.get(index).map(|surface| surface.uphill);
    line.kind == LineKind::Ridge
        && line
            .other
            .and_then(|other| Some(uphill(line.surface)?.dot(uphill(other)?)))
            .is_some_and(|cosine| cosine < -1.0 + 1e-9)
}

/// Verges and walls that run straight up the slope of `surface`, as (place along `dir`, on which side
/// of it the surface lies).
pub(crate) fn straight_edges(roof: &Roof, surface: usize, dir: DVec2) -> Vec<(f64, f64, &Line)> {
    let Some(polygon) = roof.surfaces.get(surface).map(|s| &s.polygon) else {
        return Vec::new();
    };
    lines_of(roof, surface)
        .filter(|(_, line)| matches!(line.kind, LineKind::Verge | LineKind::Wall))
        .filter_map(|(_, line)| {
            let (start, end) = (line.start.truncate(), line.end.truncate());
            let straight = dir.dot(end - start).abs() < SAME;
            let beside = inside(polygon, (start + end) / 2.0 + dir * ASIDE);
            straight.then_some((dir.dot(start), if beside { 1.0 } else { -1.0 }, line))
        })
        .collect()
}

/// The places where a hipped ridge ends or hips meet: a rafter belongs there.
fn hipped_ends(roof: &Roof, surfaces: &[usize], dir: DVec2) -> Vec<f64> {
    let is_hip = |line: &&Line| matches!(line.kind, LineKind::Hip | LineKind::RidgeHip);
    let mut out = Vec::new();
    for line in roof.lines.iter().filter(|line| is_level_ridge(roof, line)) {
        if !surfaces.contains(&line.surface) {
            continue;
        }
        for end in [line.start, line.end] {
            let hip_there = roof
                .lines
                .iter()
                .filter(is_hip)
                .any(|hip| hip.start.distance(end) < SAME || hip.end.distance(end) < SAME);
            if hip_there {
                out.push(dir.dot(end.truncate()));
            }
        }
    }
    for surface in surfaces {
        let tops: Vec<_> = lines_of(roof, *surface)
            .map(|(_, line)| line)
            .filter(is_hip)
            .map(|line| line.end)
            .collect();
        for (index, top) in tops.iter().enumerate() {
            if tops
                .iter()
                .skip(index + 1)
                .any(|other| other.distance(*top) < SAME)
            {
                out.push(dir.dot(top.truncate()));
            }
        }
    }
    out
}

fn places(
    roof: &Roof,
    rules: &FramingRules,
    (surfaces, dir): (&[usize], DVec2),
    (low, high): (f64, f64),
    kept: Option<Kept>,
) -> Vec<(f64, Row)> {
    let width = rules.rafter.width;
    let mut fixed: Vec<(f64, Fixed)> = Vec::new();
    // A projection may fall just short of the limit after a move or turn. Include the
    // last hundredth of a millimetre, allowing for round-off at that boundary too.
    let fits = |gap: f64, room: f64| gap >= room - 0.01 - 1e-8;
    let mut take = |place: f64, room: f64, why: Fixed| {
        if fixed
            .iter()
            .all(|(other, _)| fits((other - place).abs(), room))
        {
            fixed.push((place, why));
        }
    };
    for surface in surfaces {
        for (place, side, line) in straight_edges(roof, *surface, dir) {
            let why = line.plumb_side.map_or(Fixed::Other, Fixed::Verge);
            take(place + side * width / 2.0, width, why);
        }
    }
    let kept = kept.filter(|(_, along)| along.perp_dot(dir).abs() < 1e-6);
    let kept = kept.map(|(place, _)| dir.dot(place));
    if let Some(place) = kept.filter(|place| (low..=high).contains(place)) {
        take(place, width, Fixed::Header);
    }
    let mut places: Vec<(f64, Row)> = Vec::new();
    match rules.spacing {
        Spacing::Even { largest } => {
            for place in hipped_ends(roof, surfaces, dir) {
                take(place, 2.0 * width, Fixed::Other);
            }
            fixed.sort_by(|a, b| a.0.total_cmp(&b.0));
            // Equal gaps between the fixed places, and from the outer ones to the corners.
            let mut between = |after: u32, from: f64, to: f64| {
                let gap = to - from;
                if gap > width {
                    let count = (gap / largest - 1e-9).ceil().max(1.0);
                    let step = gap / count;
                    let place = |k| (from + step * f64::from(k), Row::Between(after, k));
                    places.extend((1..count as u32).map(place));
                }
            };
            let stops: Vec<f64> = std::iter::once(low)
                .chain(fixed.iter().map(|(place, _)| *place))
                .chain([high])
                .collect();
            for (after, (from, to)) in (0..).zip(stops.iter().zip(stops.iter().skip(1))) {
                between(after, *from, *to);
            }
        }
        Spacing::Fixed { distance, from } => {
            let at_start = |corner: f64| {
                let mut places = fixed.iter().map(|(place, _)| *place);
                let near = places.find(|place| (place - corner).abs() < width);
                near.unwrap_or(corner)
            };
            let (start, step) = match from {
                StartEdge::Left => (at_start(low), distance),
                StartEdge::Right => (at_start(high), -distance),
            };
            let count = ((high - low) / distance).ceil().max(0.0) as u32;
            // As the ones between two verges are counted under even spacing.
            let place = |k| (start + step * f64::from(k), Row::Between(1, k));
            places.extend((1..=count).map(place));
            places.retain(|(place, _)| *place > low && *place < high);
        }
    }
    places.retain(|(place, _)| {
        let room = match rules.spacing {
            Spacing::Even { .. } => width,
            Spacing::Fixed { .. } => 2.0 * width,
        };
        fixed
            .iter()
            .all(|(other, _)| fits((other - place).abs(), room))
    });
    fixed.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut others = 0..;
    places.extend(fixed.into_iter().map(|(place, why)| {
        let row = match why {
            Fixed::Verge(side) => Row::Verge(side),
            Fixed::Other => Row::Fixed(others.next().unwrap_or_default()),
            Fixed::Header => Row::Header,
        };
        (place, row)
    }));
    places.sort_by(|a, b| a.0.total_cmp(&b.0));
    places
}
