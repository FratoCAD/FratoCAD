//! Junctions between walls of one storey: corners and tees, found from the base lines.
//!
//! At a corner of the usual kind (the bodies lie away from each other, like the corner of a room)
//! the wall that runs through owns the corner of every layer. Each layer has its partner in the other wall:
//! framing and framing, and on both sides of it the layers of the same kind in their order ([`matched`]).
//! Measured from the base line point P of the corner, a layer ends
//!
//! | corner | in the wall that runs through | in the wall that butts |
//! |---|---|---|
//! | of a room | at the far side of its partner | at the near side of its partner |
//! | where the bodies overlap | at the near side of its partner | at the far side of its partner |
//!
//! Layers without a partner count as one with what lies at the same place in the other wall, be it nothing.
//! So no two layers overlap, and every layer goes round the corner without a gap.
//!
//! At any other angle than a square one these ends stand askew, and flat corners are halved: see
//! `oblique.rs`.
//!
//! An end in the body of another wall, or at either face of it, is a tee: it goes up to the face on
//! the side it comes from, whichever side the base line of the other wall is on.

use std::collections::BTreeSet;

use frato_geom::{DVec2, DVec3};

use crate::detail::{Backing, CornerRules, Runs, Situation, TeeRules};
use crate::drawn::{Drawn, Line, faces};
use crate::error::{Result, WallError};
use crate::fitting::Met;
use crate::level::{at_junction, is_one_level};
use crate::model::{LayerRole, Wall, WallId, WallSet};
use crate::oblique::{Arm, Slant, is_halved};
use crate::output::{Doubt, Junction, JunctionKind};
use crate::place::{EPS, WallGeo};

/// Cosine of the angle below which two arms count as folded back, and a wall runs along another one instead of
/// ending at its side: 20 degrees.
const STRAIGHT: f64 = 0.94;
/// Cosine of the turn below which one wall goes on where another ends, in its line or with a slight bend: 5 degrees.
const GOES_ON: f64 = 0.9962;
/// Walls that go on in each other are in one line if their square ends leave less than this open between them, or lie
/// less than this in each other, at the face (mm): no saw cuts to so little.
const ONE_LINE: f64 = 0.5;
/// Ends that lie less than this in each other only touch (mm), as for the check of the model.
const TOUCH: f64 = 0.05;
const SIDE: f64 = 1e-9;
/// Cosine of the angle between two walls that still meet at a right angle.
const SQUARE: f64 = 1e-3;
/// Walls that leave one point and end this close to each other's line (mm) lie on one another.
const LINE_OFF: f64 = 1.0;

/// What of two walls meets at a corner: from where to where it lies in the one and in the other. It is a layer and its
/// partner, or what lies between two such pairs.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Block {
    pub own: (f64, f64),
    pub other: (f64, f64),
}

/// The build-up of a wall in numbers.
#[derive(Debug, Clone)]
pub(crate) struct Zones {
    /// Index of the framing layer; the number of layers if there is none.
    pub framing: usize,
    pub roles: Vec<LayerRole>,
    /// Depth at which each layer starts, from the base line.
    pub starts: Vec<f64>,
    pub thickness: Vec<f64>,
    pub total: f64,
}

impl Zones {
    pub(crate) fn new(wall: &Wall) -> Self {
        let framing = wall
            .layers
            .iter()
            .position(|layer| layer.role == LayerRole::Framing)
            .unwrap_or(wall.layers.len());
        let mut starts = Vec::with_capacity(wall.layers.len());
        let mut depth = 0.0;
        for layer in &wall.layers {
            starts.push(depth);
            depth += layer.thickness;
        }
        Self {
            framing,
            roles: wall.layers.iter().map(|layer| layer.role).collect(),
            starts,
            thickness: wall.layers.iter().map(|layer| layer.thickness).collect(),
            total: depth,
        }
    }

    /// Depth range of a layer.
    pub(crate) fn range(&self, layer: usize) -> (f64, f64) {
        let start = self.starts.get(layer).copied().unwrap_or(0.0);
        (
            start,
            start + self.thickness.get(layer).copied().unwrap_or(0.0),
        )
    }
}

/// The layers of two walls that belong together, in their order from the inside to the outside: the framings, and from
/// there to both sides as many of the same kind as can be paired without crossing. Of several ways the pairs lie as
/// near to the framings as they can.
pub(crate) fn matched(a: &Zones, b: &Zones) -> Vec<(usize, usize)> {
    let is_framed = |zones: &Zones| zones.framing < zones.roles.len();
    if !(is_framed(a) && is_framed(b)) {
        return alike(&a.roles, &b.roles);
    }
    let parts = |zones: &Zones| {
        let (inner, rest) = zones
            .roles
            .split_at_checked(zones.framing)
            .unwrap_or_default();
        let inner: Vec<LayerRole> = inner.iter().rev().copied().collect();
        (inner, rest.iter().skip(1).copied().collect::<Vec<_>>())
    };
    let ((inner_a, outer_a), (inner_b, outer_b)) = (parts(a), parts(b));
    let inner = alike(&inner_a, &inner_b).into_iter().rev();
    let inner = inner.map(|(i, j)| (a.framing - 1 - i, b.framing - 1 - j));
    let outer = alike(&outer_a, &outer_b).into_iter();
    let outer = outer.map(|(i, j)| (a.framing + 1 + i, b.framing + 1 + j));
    inner.chain([(a.framing, b.framing)]).chain(outer).collect()
}

/// The longest row of pairs of the same kind in two lists, neither of them out of its order; the first ones that make
/// it.
fn alike<T: PartialEq>(a: &[T], b: &[T]) -> Vec<(usize, usize)> {
    // How many pairs there can be from two places on.
    let mut most = vec![vec![0_usize; b.len() + 1]; a.len() + 1];
    let at = |most: &[Vec<usize>], i: usize, j: usize| {
        let row = most.get(i).and_then(|row| row.get(j));
        row.copied().unwrap_or_default()
    };
    for (i, one) in a.iter().enumerate().rev() {
        for (j, other) in b.iter().enumerate().rev() {
            let paired = at(&most, i + 1, j + 1) + usize::from(one == other);
            let best = paired.max(at(&most, i + 1, j)).max(at(&most, i, j + 1));
            if let Some(slot) = most.get_mut(i).and_then(|row| row.get_mut(j)) {
                *slot = best;
            }
        }
    }
    let (mut i, mut j) = (0, 0);
    let mut pairs = Vec::new();
    while let (Some(one), Some(other)) = (a.get(i), b.get(j)) {
        if one == other {
            pairs.push((i, j));
            (i, j) = (i + 1, j + 1);
        } else if at(&most, i + 1, j) >= at(&most, i, j + 1) {
            i += 1;
        } else {
            j += 1;
        }
    }
    pairs
}

// Match from the two bearing courses out. A missing coat of plaster
// on one side must not move the masonry into the other wall's plaster.
fn course_pairs(a: &Wall, b: &Wall) -> Option<Vec<(usize, usize)>> {
    if !a.solid_core() || !b.solid_core() {
        return None;
    }
    let (i, j) = (a.bearing()?, b.bearing()?);
    let layers = |wall: &Wall, core: usize| {
        let name = |layer: &crate::Layer| {
            let material =
                (layer.role == LayerRole::Solid).then(|| layer.material.trim().to_lowercase());
            (layer.role, material)
        };
        let inside: Vec<_> = wall.layers.iter().take(core).rev().map(name).collect();
        let outside: Vec<_> = wall.layers.iter().skip(core + 1).map(name).collect();
        (inside, outside)
    };
    let ((ai, ao), (bi, bo)) = (layers(a, i), layers(b, j));
    let inside = alike(&ai, &bi)
        .into_iter()
        .rev()
        .map(|(x, y)| (i - 1 - x, j - 1 - y));
    let outside = alike(&ao, &bo)
        .into_iter()
        .map(|(x, y)| (i + 1 + x, j + 1 + y));
    Some(inside.chain([(i, j)]).chain(outside).collect())
}

/// For every layer of a wall the block in which it lies at a corner with another one. `pairs` are the layers of both that
/// belong together, ascending.
fn blocks(own: &Zones, other: &Zones, pairs: &[(usize, usize)]) -> Vec<Block> {
    let layers = 0..own.thickness.len();
    let of_layer = layers.map(|layer| {
        if let Some((_, partner)) = pairs.iter().find(|pair| pair.0 == layer) {
            return Block {
                own: own.range(layer),
                other: other.range(*partner),
            };
        }
        let before = pairs.iter().rev().find(|pair| pair.0 < layer);
        let after = pairs.iter().find(|pair| pair.0 > layer);
        let from = before.map_or((0.0, 0.0), |(a, b)| (own.range(*a).1, other.range(*b).1));
        let to = after.map_or((own.total, other.total), |(a, b)| {
            (own.range(*a).0, other.range(*b).0)
        });
        Block {
            own: (from.0, to.0),
            other: (from.1, to.1),
        }
    });
    of_layer.collect()
}

/// A place on the wall that another wall's framing layer butts against.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Footprint {
    pub other: WallId,
    pub lo: f64,
    pub hi: f64,
    /// The other wall stands at the far face, not at the base line.
    pub outside: bool,
    pub rules: TeeRules,
}

/// What junctions do to one wall.
#[derive(Debug, Clone, Default)]
pub(crate) struct Ends {
    /// Per layer: how far the start end projects beyond the base line point; negative shortens.
    pub start: Vec<Slant>,
    pub end: Vec<Slant>,
    /// The corner of a room that this wall runs through or shares, at its start and at its end.
    pub corners: [Option<CornerRules>; 2],
    /// Whether the sheets that end at a corner at its start and at its end want a stud behind their edge.
    pub nailed: [bool; 2],
    /// How far the framing of the other wall reaches past a corner at its start and at its end, where the framing of
    /// this one begins and where it ends.
    pub others: [Option<Slant>; 2],
    /// Its start and its end at square corners of rooms, whether it runs through or not.
    pub met: [Option<Met>; 2],
    /// Walls at whose corner with this one a drawn detail cannot be, as it is not square.
    pub not_square: Vec<WallId>,
    pub tees: Vec<Footprint>,
}

fn plan(v: DVec3) -> DVec2 {
    DVec2::new(v.x, v.y)
}

/// How far a layer at depth `t` of the first wall projects beyond the corner point `P` along its
/// arm until it reaches the face of the second wall at depth `s`. `a` are the unit vectors of the
/// arms leading away from `P`, `b` those of the bodies.
pub(crate) fn projection(a1: DVec2, b1: DVec2, t: f64, a2: DVec2, b2: DVec2, s: f64) -> f64 {
    let rhs = b2 * s - b1 * t;
    let det = a1.perp_dot(a2);
    if det.abs() < 1e-9 {
        return 0.0;
    }
    -rhs.perp_dot(a2) / det
}

/// One end of a wall: its place in the list, and whether it is the start.
type End = (usize, bool);

/// How two walls that end at one point belong together.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Meeting {
    /// They run back on each other.
    Folded,
    /// One goes on where the other ends, on the same side of the line and as thick as it, or not.
    Line {
        alike: bool,
    },
    /// The same with a bend, too slight for a corner of its own kind, but wide enough to cut: both end in the plane that
    /// halves it.
    Bend {
        alike: bool,
        room: bool,
    },
    Corner {
        room: bool,
    },
    /// Neither: one stands beside the other or against its side.
    Apart,
}

/// Two ends at one point that belong together.
type Pair = (End, End, Meeting);

/// The walls and what is known of them.
struct Plan<'a> {
    set: &'a WallSet,
    geos: &'a [WallGeo],
    zones: Vec<Zones>,
}

/// An end that butts against the side of another wall.
struct Tee {
    guest: End,
    host: usize,
    /// How much shorter the guest gets at its base line; negative if a gap within the tolerance is closed.
    cut: f64,
    /// And how much more of it with every millimetre of depth, if it arrives at an angle.
    per_depth: f64,
    /// Another host beside this one on which the guest stands as well.
    beside: Option<Beside>,
    /// Whether both lines at the faces of the guest meet the side of the host, and not only the line that it lies in.
    is_on: [bool; 2],
    /// One of them lies beyond an end of the base line of the host, where its neighbour begins.
    is_past: bool,
    /// It comes from beyond the far face of the host.
    outside: bool,
    /// Where its framing layer stands on the host, if both have one.
    footprint: Option<(f64, f64)>,
    doubt: Option<Doubt>,
}

impl Tee {
    /// Where a layer of the guest between these depths ends.
    fn slant(&self, from: f64, to: f64) -> Slant {
        let own = |t: f64| self.cut + t * self.per_depth;
        let Some(beside) = self.beside else {
            return Slant {
                near: -own(from),
                far: -own(to),
            };
        };
        let other = |t: f64| beside.cut + t * beside.per_depth;
        if beside.is_inner {
            return Slant {
                near: -own(from).max(other(from)),
                far: -own(to).max(other(to)),
            };
        }
        // Over an outer corner the end of the layer stays straight and touches its tip.
        let (near, far) = (own(from).min(other(from)), own(to).min(other(to)));
        let tip = (beside.cut - self.cut) / (self.per_depth - beside.per_depth);
        let more = if tip > from && tip < to {
            (own(tip) - near - (far - near) * (tip - from) / (to - from)).max(0.0)
        } else {
            0.0
        };
        Slant {
            near: -near - more,
            far: -far - more,
        }
    }
}

/// The other one of two hosts whose sides cross where the guest stands on them.
#[derive(Debug, Clone, Copy)]
struct Beside {
    /// How much shorter the guest gets there, as in `Tee`.
    cut: f64,
    per_depth: f64,
    /// They make an inner corner, and the guest ends at the one that it reaches first. Else at the one that it reaches last.
    is_inner: bool,
    /// How much of the thickness of the guest stands on the one that has this beside it.
    share: f64,
}

pub(crate) fn find(set: &WallSet, geos: &[WallGeo]) -> Result<(Vec<Ends>, Vec<Junction>)> {
    let walls = &set.walls;
    let plan = Plan {
        set,
        geos,
        zones: walls.iter().map(Zones::new).collect(),
    };
    let mut ends: Vec<Ends> = walls
        .iter()
        .map(|wall| Ends {
            start: vec![Slant::default(); wall.layers.len()],
            end: vec![Slant::default(); wall.layers.len()],
            ..Ends::default()
        })
        .collect();
    let mut junctions = Vec::new();
    // Ends that may butt against another wall. Two that go on in one line only do at a wall that runs
    // through between them.
    let mut free: Vec<(End, bool, Option<Doubt>)> = Vec::new();
    let all: Vec<End> = (0..walls.len())
        .flat_map(|wall| [(wall, true), (wall, false)])
        .collect();
    let mut seen: BTreeSet<End> = BTreeSet::new();
    for &end in &all {
        if seen.contains(&end) {
            continue;
        }
        let here = point_of(set, end.0, end.1);
        let is_here = |other: &&End| {
            other.0 != end.0
                && !seen.contains(other)
                && plan.on_one_level(end.0, other.0, here)
                && point_of(set, other.0, other.1).distance(here) <= set.junction_tolerance
        };
        let mut together = vec![end];
        together.extend(all.iter().filter(is_here));
        seen.extend(&together);
        let (pair, doubt) = plan.pair(&together)?;
        let mut goes_on = false;
        match pair {
            Some((first, second, Meeting::Corner { room })) => {
                plan.corner(&mut ends, &mut junctions, (first, second), room, false);
            }
            Some((first, second, Meeting::Bend { room, .. })) => {
                goes_on = plan.is_parted(&ends, first, second);
                if !goes_on {
                    plan.corner(&mut ends, &mut junctions, (first, second), room, true);
                }
            }
            Some((first, second, Meeting::Line { .. })) => {
                goes_on = plan.is_parted(&ends, first, second);
                plan.trim(&mut ends, first, second);
            }
            _ => {}
        }
        for end in together {
            let is_paired = pair.is_some_and(|(first, second, _)| end == first || end == second);
            match pair {
                Some(_) if is_paired && goes_on => free.push((end, true, None)),
                _ if is_paired => {}
                _ => free.push((end, false, doubt)),
            }
        }
    }
    let mut tees: Vec<Tee> = Vec::new();
    for (end, between, doubt) in free {
        let hosts = (0..walls.len()).filter(|&host| host != end.0);
        let mut hits: Vec<Tee> = hosts
            .filter_map(|host| plan.hit(&ends, end, host, between, doubt, 0.0))
            .collect();
        // Where it stands on one host as a whole it does not end at the line of another one beyond the end of that.
        if hits.iter().any(|tee| tee.is_on == [true; 2]) {
            hits.retain(|tee| tee.is_on != [false; 2]);
        }
        // Beside the end of a host its neighbour may stand in the way of the other face alone.
        let deep = plan.zones.get(end.0).map_or(0.0, |zones| zones.total);
        let beside = plan.beside(&hits).into_iter();
        let beside = beside.filter_map(|host| plan.hit(&ends, end, host, between, doubt, deep));
        let usual = hits.len();
        hits.extend(beside);
        // It ends at the face that it reaches first.
        let first = hits.iter().take(usual).map(|tee| tee.cut);
        let first = first.fold(f64::MIN, f64::max);
        let both = plan.both_sides(end, &hits);
        let mut place = 0..;
        hits.retain_mut(|tee| {
            let is_usual = place.next().is_some_and(|place| place < usual);
            let mut others = both.iter().flatten();
            tee.beside = others.find(|(host, _)| *host == tee.host).map(|own| own.1);
            tee.beside.map_or(
                is_usual && tee.cut >= first - set.junction_tolerance,
                |beside| beside.share > set.junction_tolerance,
            )
        });
        tees.append(&mut hits);
    }
    let pairs: BTreeSet<(usize, usize)> = tees.iter().map(|tee| (tee.guest.0, tee.host)).collect();
    for mut tee in tees {
        let (guest, host) = (tee.guest.0, tee.host);
        if pairs.contains(&(host, guest)) {
            // Each ends in the other: as at a corner, one of them runs through.
            if plan.runs_through(guest, host) {
                continue;
            }
            let is_said = plan.is_said(host, guest);
            tee.doubt = (!is_said).then_some(Doubt::EndInEachOther);
        }
        plan.tee(&mut ends, &mut junctions, &tee);
    }
    Ok((ends, junctions))
}

/// True if an end of the guest is in the body of the host or at a face of it, so that it may be a tee
/// there. Walls that lie side by side are none.
pub fn ends_in(guest: &Wall, host: &Wall, tolerance: f64) -> bool {
    [guest.start, guest.end].into_iter().any(|end| {
        is_one_level(guest, host, end, at_junction(tolerance))
            && reaches(guest, end, host, tolerance)
    })
}

/// The same for one end, at whatever height the walls stand.
pub(crate) fn reaches(guest: &Wall, end: DVec2, host: &Wall, tolerance: f64) -> bool {
    let (Ok(from), Ok(to)) = (WallGeo::new(guest), WallGeo::new(host)) else {
        return false;
    };
    let (d, body) = (plan(to.d), plan(to.b));
    // A body that begins beside the end of the host may still stand against it.
    let beside = guest.thickness() + tolerance;
    let is_between = |value: f64, end: f64, more: f64| value >= -more && value <= end + more;
    let from_start = end - host.start;
    plan(from.d).dot(d).abs() < STRAIGHT
        && is_between(from_start.dot(d), to.length, beside)
        && is_between(from_start.dot(body), host.thickness(), tolerance)
}

fn wall_id(walls: &[Wall], index: usize) -> WallId {
    walls.get(index).map_or(WallId(0), |wall| wall.id)
}

/// The arm leading away from the end, and the body direction.
fn arm(geo: &WallGeo, at_start: bool) -> (DVec2, DVec2) {
    let d = plan(geo.d);
    (if at_start { d } else { -d }, plan(geo.b))
}

impl Plan<'_> {
    fn on_one_level(&self, a: usize, b: usize, at: DVec2) -> bool {
        let tolerance = at_junction(self.set.junction_tolerance);
        match (self.set.walls.get(a), self.set.walls.get(b)) {
            (Some(a), Some(b)) => is_one_level(a, b, at, tolerance),
            _ => false,
        }
    }

    /// True if the caller said that the first of two walls runs through where they meet.
    fn is_said(&self, first: usize, second: usize) -> bool {
        let [runs, butts] = [first, second].map(|index| wall_id(&self.set.walls, index));
        let mut rules = self.set.run_through.iter();
        rules.any(|rule| rule.runs_through == runs && rule.butts == butts)
    }

    /// Whether the first of two walls runs through where they meet: as the caller said, or as the rules of
    /// the one say that comes first in the list, or of the other one. Without any it is that first one.
    fn runs_through(&self, first: usize, second: usize) -> bool {
        let (early, late) = (first.min(second), first.max(second));
        if self.is_said(late, early) || self.is_said(early, late) {
            return (first == late) == self.is_said(late, early);
        }
        let corner = |index: usize| self.set.walls.get(index)?.details.corner;
        let runs = corner(early).or(corner(late)).unwrap_or_default().runs;
        let length = |index: usize| self.geos.get(index).map_or(0.0, |geo| geo.length);
        let longer = length(late) - length(early);
        let late_runs = match runs {
            Runs::First => false,
            Runs::Longer => longer > self.set.junction_tolerance,
            Runs::Shorter => longer < -self.set.junction_tolerance,
        };
        (first == late) == late_runs
    }

    /// The rules for the corner that `runs` runs through: what was chosen for this end of the one wall or
    /// the other, or those of the wall that runs through.
    fn corner_rules(&self, runs: End, butts: End) -> CornerRules {
        let own = |(wall, at_start): End| {
            let chosen = self.set.walls.get(wall)?.chosen(at_start)?;
            chosen.details.corner
        };
        let usual = || self.set.walls.get(runs.0).map(Wall::corner_rules);
        let rules = own(runs).or_else(|| own(butts)).or_else(usual);
        rules.unwrap_or_default()
    }

    /// What somebody drew for the corner of two walls, found in the same way.
    fn drawn_corner(&self, runs: End, butts: End) -> Option<&Drawn> {
        let own = |(wall, at_start): End| {
            let chosen = self.set.walls.get(wall)?.chosen(at_start)?;
            chosen.details.corner.map(|_| &chosen.details)
        };
        let usual = || self.set.walls.get(runs.0).map(|wall| &wall.details);
        let details = own(runs).or_else(|| own(butts)).or_else(usual)?;
        let drawn = details.drawn.get(&Situation::Corner)?;
        (!drawn.parts.is_empty()).then_some(drawn)
    }

    /// Remembers how the two walls of a corner stand to each other, for a drawn detail.
    fn meet(&self, ends: &mut [Ends], runs: End, butts: End) {
        let arm_of = |end: End| Some(arm(self.geos.get(end.0)?, end.1).0);
        let (Some(a), Some(z)) = (arm_of(runs), arm_of(butts)) else {
            return;
        };
        let drawn = self.drawn_corner(runs, butts);
        let id = |end: End| wall_id(&self.set.walls, end.0);
        if a.dot(z).abs() > SQUARE {
            if let (Some(entry), Some(_)) = (ends.get_mut(runs.0), drawn) {
                entry.not_square.push(id(butts));
            }
            return;
        }
        for (own, other, is_guest) in [(runs, butts, false), (butts, runs, true)] {
            let depth = self.set.walls.get(other.0);
            let depth = depth.and_then(|wall| wall.framing.stud_depth);
            let faces = self.zones.get(other.0).map(|zones| faces(zones, depth));
            // The other wall lies beyond the corner, as seen along this one.
            let along = faces.unwrap_or_default().into_iter();
            let along: Vec<(Line, f64)> = along.map(|(line, at)| (line, -at)).collect();
            let slot = ends.get_mut(own.0).map(|entry| &mut entry.met);
            if let Some(slot) = slot.and_then(|met| met.get_mut(usize::from(!own.1))) {
                *slot = Some(Met {
                    other: id(other),
                    is_guest,
                    along,
                    drawn: drawn.cloned(),
                });
            }
        }
    }

    /// The same for what stands behind the end of `guest` in the side of another wall, or behind an inner
    /// corner.
    fn tee_rules(&self, guest: End, host: usize, inner_corner: bool) -> TeeRules {
        let chosen = self.set.walls.get(guest.0);
        let chosen = chosen.and_then(|wall| wall.chosen(guest.1));
        let own = chosen.and_then(|own| {
            if inner_corner {
                own.details.inner_corner
            } else {
                own.details.tee
            }
        });
        let usual = || {
            let wall = self.set.walls.get(host)?;
            Some(if inner_corner {
                wall.inner_corner_rules()
            } else {
                wall.tee_rules()
            })
        };
        own.or_else(usual).unwrap_or_default()
    }

    /// Two walls that leave one point the same way and have the same line, the shorter one on the longer
    /// one: the one that came later lies on the other.
    fn lies_on(&self, first: End, second: End) -> Option<WallError> {
        let [g1, g2] = [first, second].map(|end| self.geos.get(end.0));
        let (g1, g2) = (g1?, g2?);
        let (shorter, longer) = if g1.length <= g2.length {
            ((g1, first), (g2, second))
        } else {
            ((g2, second), (g1, first))
        };
        let (along, _) = arm(longer.0, longer.1.1);
        let (away, _) = arm(shorter.0, shorter.1.1);
        let tip = away * shorter.0.length;
        // How far the far end of the shorter wall is from the line of the longer.
        if along.perp_dot(tip).abs() > LINE_OFF {
            return None;
        }
        let ids = [first, second].map(|end| wall_id(&self.set.walls, end.0));
        Some(WallError::LiesOn {
            lower: ids[0].min(ids[1]),
            upper: ids[0].max(ids[1]),
            overlap: shorter.0.length,
            equal: (g1.length - g2.length).abs() <= LINE_OFF,
        })
    }

    fn meeting(&self, first: End, second: End) -> Meeting {
        let (Some(g1), Some(g2), Some(z1), Some(z2)) = (
            self.geos.get(first.0),
            self.geos.get(second.0),
            self.zones.get(first.0),
            self.zones.get(second.0),
        ) else {
            return Meeting::Apart;
        };
        let (a1, b1) = arm(g1, first.1);
        let (a2, b2) = arm(g2, second.1);
        let cos = a1.dot(a2);
        if cos > STRAIGHT {
            return Meeting::Folded;
        }
        if cos < -GOES_ON {
            if b1.dot(b2) <= 0.0 {
                return Meeting::Apart;
            }
            let alike = (z1.total - z2.total).abs() <= self.set.junction_tolerance;
            return if z1.total.min(z2.total) * a1.perp_dot(a2).abs() < ONE_LINE {
                Meeting::Line { alike }
            } else {
                Meeting::Bend {
                    alike,
                    room: b1.dot(a2) < 0.0,
                }
            };
        }
        if b1.dot(a2) < -SIDE && b2.dot(a1) < -SIDE {
            Meeting::Corner { room: true }
        } else if b1.dot(a2) > SIDE && b2.dot(a1) > SIDE {
            Meeting::Corner { room: false }
        } else {
            Meeting::Apart
        }
    }

    /// Which two of the ends at one point belong together: a wall that goes on as it was, or else the
    /// two that come first. The others end at them.
    fn pair(&self, ends: &[End]) -> Result<(Option<Pair>, Option<Doubt>)> {
        let mut found = Vec::new();
        for (index, &first) in ends.iter().enumerate() {
            for &second in ends.iter().skip(index + 1) {
                match self.meeting(first, second) {
                    Meeting::Folded => {
                        if let Some(error) = self.lies_on(first, second) {
                            return Err(error);
                        }
                        return Err(WallError::SharpCorner {
                            first: wall_id(&self.set.walls, first.0),
                            second: wall_id(&self.set.walls, second.0),
                        });
                    }
                    Meeting::Apart => {}
                    meeting => found.push((first, second, meeting)),
                }
            }
        }
        let goes_on = |pair: &&Pair| {
            let (Meeting::Line { alike } | Meeting::Bend { alike, .. }) = pair.2 else {
                return false;
            };
            alike
        };
        let lines = found.iter().filter(goes_on).count();
        let pair = found.iter().find(goes_on).or(found.first()).copied();
        let is_corner =
            |pair: &&Pair| matches!(pair.2, Meeting::Corner { .. } | Meeting::Bend { .. });
        let corners = found.iter().filter(is_corner);
        let has_other = lines > 1 || lines == 0 && corners.count() > 1;
        Ok((pair, has_other.then_some(Doubt::SeveralEnds)))
    }

    /// Whether another wall runs through between two that go on in each other: then both end at its sides. One that only
    /// ends in them does not, however deep; it ends at their sides itself.
    fn is_parted(&self, ends: &[Ends], first: End, second: End) -> bool {
        let tolerance = self.set.junction_tolerance;
        let both = [first, second];
        let comes_out = |host: usize, by: f64| {
            both.into_iter().all(|(wall, _)| {
                let (Some(geo), Some(zones)) = (self.geos.get(wall), self.zones.get(wall)) else {
                    return false;
                };
                let depth = |at_start: bool| {
                    (point_of(self.set, host, at_start) - plan(geo.origin)).dot(plan(geo.b))
                };
                let (one, other) = (depth(true), depth(false));
                one.min(other) < -by && one.max(other) > zones.total + by
            })
        };
        let runs = |host: usize| {
            comes_out(host, tolerance)
                || both.iter().any(|end| self.is_said(host, end.0))
                // Up to the other face it is a question of who runs through, as at a corner.
                || comes_out(host, -tolerance)
                    && both.iter().all(|end| self.runs_through(host, end.0))
        };
        let mut hosts =
            (0..self.set.walls.len()).filter(|&host| both.iter().all(|end| end.0 != host));
        hosts.any(|host| {
            let is_here = |end: End| self.hit(ends, end, host, true, None, 0.0).is_some();
            both.into_iter().any(is_here) && runs(host)
        })
    }

    /// Takes the little off two walls in one line by which their square ends would lie in each other.
    fn trim(&self, ends: &mut [Ends], first: End, second: End) {
        let arm_of = |end: End| {
            let (along, body) = arm(self.geos.get(end.0)?, end.1);
            let zones = self.zones.get(end.0)?;
            Some(Arm { along, body, zones })
        };
        let (Some(one), Some(other)) = (arm_of(first), arm_of(second)) else {
            return;
        };
        let deep = one.zones.total.min(other.zones.total) * one.body.dot(other.along);
        if deep > TOUCH {
            store(ends, first, one.bisected(&other));
            store(ends, second, other.bisected(&one));
        }
    }

    /// The walls that begin or end where one of these hosts does beyond which the guest stands with one of its faces.
    fn beside(&self, hits: &[Tee]) -> BTreeSet<usize> {
        let tolerance = self.set.junction_tolerance;
        let ends_of =
            |wall: usize| [true, false].map(|at_start| point_of(self.set, wall, at_start));
        let known = |wall: usize| {
            hits.iter()
                .any(|tee| tee.host == wall || tee.guest.0 == wall)
        };
        let past = hits.iter().filter(|tee| tee.is_past);
        let past: Vec<DVec2> = past.flat_map(|tee| ends_of(tee.host)).collect();
        let touches = |wall: &usize| {
            let mut own = ends_of(*wall).into_iter();
            own.any(|own| past.iter().any(|end| end.distance(own) <= tolerance))
        };
        let others = (0..self.set.walls.len()).filter(|wall| !known(*wall));
        others.filter(touches).collect()
    }

    /// The two hosts whose sides cross where the guest stands on them, each with what the other one says: its one face meets
    /// the one, its other face the other. They make an inner corner, or an outer one that is only a slight bend.
    fn both_sides(&self, guest: End, hits: &[Tee]) -> Option<[(usize, Beside); 2]> {
        let total = self.zones.get(guest.0)?.total;
        let at = |tee: &Tee, depth: f64| tee.cut + depth * tee.per_depth;
        let along = |tee: &Tee| self.geos.get(tee.host).map(|geo| plan(geo.d));
        let pairs = hits.iter().filter(|one| one.is_on[0]);
        let mut pairs = pairs.flat_map(|one| {
            hits.iter()
                .filter(|tee| tee.is_on[1])
                .map(move |other| (one, other))
        });
        pairs.find_map(|(one, other)| {
            let first = at(one, 0.0) - at(other, 0.0);
            let last = at(other, total) - at(one, total);
            let is_inner = first.min(last) >= -EPS && first.max(last) > EPS;
            let is_outer = first.max(last) <= EPS && first.min(last) < -EPS;
            let is_slight = along(one)?.dot(along(other)?).abs() > GOES_ON;
            if !is_inner && !(is_outer && is_slight) {
                return None;
            }
            let share = total * (first / (first + last)).clamp(0.0, 1.0);
            let says = |tee: &Tee, share: f64| Beside {
                cut: tee.cut,
                per_depth: tee.per_depth,
                is_inner,
                share,
            };
            Some([
                (one.host, says(other, share)),
                (other.host, says(one, total - share)),
            ])
        })
    }

    /// The corner of two walls. `is_bend`: they go on in each other with a slight bend.
    fn corner(
        &self,
        ends: &mut [Ends],
        junctions: &mut Vec<Junction>,
        (first, second): (End, End),
        room_corner: bool,
        is_bend: bool,
    ) {
        let (r, s) = if self.runs_through(first.0, second.0) {
            (first, second)
        } else {
            (second, first)
        };
        let (Some(rg), Some(sg), Some(rz), Some(sz)) = (
            self.geos.get(r.0),
            self.geos.get(s.0),
            self.zones.get(r.0),
            self.zones.get(s.0),
        ) else {
            return;
        };
        let (ra, rb) = arm(rg, r.1);
        let (sa, sb) = arm(sg, s.1);
        let runs = Arm {
            along: ra,
            body: rb,
            zones: rz,
        };
        let butts = Arm {
            along: sa,
            body: sb,
            zones: sz,
        };
        let walls = self.set.walls.get(r.0).zip(self.set.walls.get(s.0));
        let pairs = walls
            .and_then(|(a, b)| course_pairs(a, b))
            .unwrap_or_else(|| matched(rz, sz));
        let is_halved = is_halved(ra, sa, self.is_said(r.0, s.0));
        let turned: Vec<(usize, usize)> = pairs.iter().map(|(a, b)| (*b, *a)).collect();
        let (r_blocks, s_blocks) = (blocks(rz, sz, &pairs), blocks(sz, rz, &turned));
        let near = |block: &Block| block.other.0;
        let far = |block: &Block| block.other.1;
        let (mut r_layers, mut s_layers) = if is_bend {
            (runs.bisected(&butts), butts.bisected(&runs))
        } else if is_halved {
            (
                runs.mitred(&butts, &r_blocks),
                butts.mitred(&runs, &s_blocks),
            )
        } else if room_corner {
            (
                runs.butted(&butts, &r_blocks, far),
                butts.butted(&runs, &s_blocks, near),
            )
        } else {
            (
                runs.butted(&butts, &r_blocks, near),
                butts.butted(&runs, &s_blocks, far),
            )
        };
        // The butt and the mitre own the same block in plan. Substitute only
        // equal continuous courses, leaving unmatched courses at a real face.
        if !is_bend
            && !is_halved
            && let Some((a, b)) = walls.filter(|(a, b)| a.has_solid() && b.has_solid())
        {
            let first = runs.mitred(&butts, &r_blocks);
            let second = butts.mitred(&runs, &s_blocks);
            for (i, j) in pairs {
                let Some((left, right)) = a.layers.get(i).zip(b.layers.get(j)) else {
                    continue;
                };
                if left.role == LayerRole::Solid
                    && right.role == LayerRole::Solid
                    && left
                        .material
                        .trim()
                        .eq_ignore_ascii_case(right.material.trim())
                    && let Some((x, y)) = r_layers.get_mut(i).zip(s_layers.get_mut(j))
                    && let Some((one, two)) = first.get(i).zip(second.get(j))
                {
                    (*x, *y) = (*one, *two);
                }
            }
        }
        store(ends, r, r_layers);
        store(ends, s, s_layers);
        let base = if room_corner {
            self.corner_rules(r, s).base
        } else {
            self.tee_rules(s, r.0, true).base
        };
        for ((wall, at_start), own, other) in [(r, &runs, &butts), (s, &butts, &runs)] {
            let others = ends.get_mut(wall).map(|entry| &mut entry.others);
            if let Some(slot) = others.and_then(|own| own.get_mut(usize::from(!at_start))) {
                *slot = own.framing_of(other);
            }
        }
        // Noggings hold the sheets of the wall that they are in by themselves.
        for ((wall, at_start), wants) in [
            (r, !matches!(base, Backing::None | Backing::Noggings)),
            (s, base != Backing::None),
        ] {
            let nailed = ends.get_mut(wall).map(|entry| &mut entry.nailed);
            if let Some(slot) = nailed.and_then(|own| own.get_mut(usize::from(!at_start))) {
                *slot = wants;
            }
        }
        if room_corner {
            self.meet(ends, r, s);
            let rules = self.corner_rules(r, s);
            let mut set = |(wall, at_start): End, rules: CornerRules| {
                let corners = ends.get_mut(wall).map(|entry| &mut entry.corners);
                if let Some(slot) = corners.and_then(|own| own.get_mut(usize::from(!at_start))) {
                    *slot = Some(rules);
                }
            };
            if is_halved {
                // The last studs of both have their full width at the inner corner: that is the nailing base.
                let base = Backing::None;
                for end in [r, s] {
                    set(end, CornerRules { base, ..rules });
                }
            } else {
                set(r, rules);
            }
        } else if !is_halved {
            let rules = self.tee_rules(s, r.0, true);
            let both_framed = rz.framing < rz.thickness.len() && sz.framing < sz.thickness.len();
            if rules.base != Backing::None && both_framed {
                // Where the lines of its framing meet the far side of this one, from the corner along it.
                let place = |t: f64| {
                    let along = projection(sa, sb, t, ra, rb, rz.range(rz.framing).1);
                    (sb * t - sa * along).dot(ra)
                };
                let (t0, t1) = sz.range(sz.framing);
                let from_start = |along: f64| if r.1 { along } else { rg.length - along };
                let (one, other) = (from_start(place(t0)), from_start(place(t1)));
                if let Some(entry) = ends.get_mut(r.0) {
                    entry.tees.push(Footprint {
                        other: wall_id(&self.set.walls, s.0),
                        lo: one.min(other),
                        hi: one.max(other),
                        outside: true,
                        rules,
                    });
                }
            }
        }
        junctions.push(Junction {
            kind: JunctionKind::Corner,
            runs_through: wall_id(&self.set.walls, r.0),
            butts: wall_id(&self.set.walls, s.0),
            at: point_of(self.set, r.0, r.1),
            room_corner,
            runs_at_start: Some(r.1),
            butts_at_start: s.1,
            is_halved,
            doubt: None,
        });
    }

    /// How an end stands against the side of another wall, if it ends in its body or at a face of it: it
    /// goes up to the face on the side it comes from. `between` asks for a wall that runs on to both
    /// sides of the end. The end may be `before` the host.
    fn hit(
        &self,
        ends: &[Ends],
        guest: End,
        host: usize,
        between: bool,
        doubt: Option<Doubt>,
        before: f64,
    ) -> Option<Tee> {
        let end = point_of(self.set, guest.0, guest.1);
        if !self.on_one_level(guest.0, host, end) {
            return None;
        }
        let tolerance = self.set.junction_tolerance;
        let (ga, gb) = (self.geos.get(guest.0)?, self.geos.get(host)?);
        let (za, zb) = (self.zones.get(guest.0)?, self.zones.get(host)?);
        let (aa, ba) = arm(ga, guest.1);
        let (db, bb) = (plan(gb.d), plan(gb.b));
        if aa.dot(db).abs() >= STRAIGHT {
            return None;
        }
        let from = end - plan(gb.origin);
        let (along, depth) = (from.dot(db), from.dot(bb));
        let is_inside = along > tolerance && along < gb.length - tolerance;
        let near = tolerance + before;
        if depth < -near || depth > zb.total + near || (between && !is_inside) {
            return None;
        }
        let face = if aa.dot(bb) > 0.0 { zb.total } else { 0.0 };
        // Where a line of the guest at depth `t` meets that face: along the guest, and along the host.
        let cut = |t: f64| (face - depth - t * ba.dot(bb)) / aa.dot(bb);
        let place = |t: f64| along + t * ba.dot(db) + cut(t) * aa.dot(db);
        let stands = |(t0, t1): (f64, f64)| {
            let (one, other) = (place(t0), place(t1));
            (one.min(other), one.max(other))
        };
        let beyond = |layers: &[Slant]| layers.iter().map(Slant::most).fold(f64::MIN, f64::max);
        let reach = ends.get(host).map(|ends| {
            let (start, end) = (beyond(&ends.start), beyond(&ends.end));
            (-start, gb.length + end)
        })?;
        let (lo, hi) = stands((0.0, za.total));
        if before <= 0.0 && hi.min(reach.1) - lo.max(reach.0) <= tolerance {
            return None;
        }
        // From where to where that side of the host goes.
        let side = ends.get(host).map(|ends| {
            let at_face = |layers: &[Slant]| {
                let own = if face > 0.0 {
                    layers.last().map(|slant| slant.far)
                } else {
                    layers.first().map(|slant| slant.near)
                };
                own.unwrap_or_default()
            };
            -at_face(&ends.start) - EPS..=gb.length + at_face(&ends.end) + EPS
        })?;
        let faces = [0.0, za.total].map(place);
        let guest_wall = self.set.walls.get(guest.0)?;
        let host_wall = self.set.walls.get(host)?;
        let core = guest_wall.bearing();
        let bears =
            host_wall.solid_core() || !guest_wall.solid_core() && zb.framing < zb.thickness.len();
        Some(Tee {
            guest,
            host,
            cut: cut(0.0),
            per_depth: cut(1.0) - cut(0.0),
            beside: None,
            is_on: faces.map(|along| side.contains(&along)),
            is_past: faces.iter().any(|along| !(0.0..=gb.length).contains(along))
                || !faces.iter().all(|along| side.contains(along)),
            outside: face > 0.0,
            footprint: core.filter(|_| bears).map(|i| stands(za.range(i))),
            doubt,
        })
    }

    /// The guest ends at the face of the host, and the host gets studs behind it.
    fn tee(&self, ends: &mut [Ends], junctions: &mut Vec<Junction>, tee: &Tee) {
        let (a, b) = (tee.guest, tee.host);
        let (Some(guest), Some(entry)) = (self.set.walls.get(a.0), ends.get(a.0)) else {
            return;
        };
        let other_end = if a.1 { &entry.end } else { &entry.start };
        let slant = |layer: usize| {
            let zones = self.zones.get(a.0);
            let (from, to) = zones.map_or((0.0, 0.0), |zones| zones.range(layer));
            let mut end = tee.slant(from, to);
            if guest.bearing() == Some(layer)
                && let Some(host) = self.set.walls.get(b).filter(|wall| wall.solid_core())
                && let Some(core) = host.bearing()
                && let Some(zones) = self.zones.get(b)
            {
                let (near, far) = zones.range(core);
                let through = if tee.outside { zones.total - far } else { near };
                let extra = through * tee.per_depth.hypot(1.0);
                end.near += extra;
                end.far += extra;
            }
            end
        };
        let own: Vec<Slant> = (0..guest.layers.len()).map(slant).collect();
        let shortest = |ends: &[Slant]| ends.iter().map(Slant::least).fold(0.0, f64::min);
        let gap = own.iter().map(Slant::least).fold(f64::MAX, f64::min);
        let rest = guest.length() + gap + shortest(other_end);
        if !guest.solid_core() && rest < 2.0 * guest.framing.stud_width {
            return;
        }
        store(ends, a, own);
        let Some((lo, hi)) = tee.footprint else {
            return;
        };
        let (other, host) = (guest.id, wall_id(&self.set.walls, b));
        if let Some(entry) = ends.get_mut(b) {
            entry.tees.push(Footprint {
                other,
                lo,
                hi,
                outside: tee.outside,
                rules: self.tee_rules(a, b, false),
            });
        }
        let mut openings = self.set.openings.iter();
        let in_way = openings.find(|opening| {
            let (from, to) = (opening.position, opening.position + opening.width);
            opening.wall == host && lo < to - EPS && hi > from + EPS
        });
        junctions.push(Junction {
            kind: JunctionKind::Tee,
            runs_through: host,
            butts: other,
            at: point_of(self.set, a.0, a.1),
            room_corner: true,
            runs_at_start: None,
            butts_at_start: a.1,
            is_halved: false,
            doubt: in_way
                .map(|opening| Doubt::AtOpening(opening.id))
                .or(tee.doubt),
        });
    }
}

fn point_of(set: &WallSet, index: usize, at_start: bool) -> DVec2 {
    set.walls
        .get(index)
        .map(|wall| if at_start { wall.start } else { wall.end })
        .unwrap_or(DVec2::ZERO)
}

fn store(ends: &mut [Ends], (wall, at_start): End, values: Vec<Slant>) {
    if let Some(entry) = ends.get_mut(wall) {
        if at_start {
            entry.start = values;
        } else {
            entry.end = values;
        }
    }
}
