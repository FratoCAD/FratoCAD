//! Puts the parts of drawn details into the framing of a wall. What they are is in `drawn.rs`.

use frato_geom::DVec2;

use crate::build::{edge_of, foot_of};
use crate::builder::{Builder, MIN_PIECE, Op, cut_out};
use crate::drawn::{Drawn, DrawnPart, Fit, Line, Lines, Spot, faces, heights, reach};
use crate::edge::{Edge, Foot, Soffit};
use crate::error::{Result, WallError};
use crate::fields::Patch;
use crate::frame::{MIN_CRIPPLE, Uprights};
use crate::junction::{self, Ends, Zones};
use crate::model::{OpeningId, Side, Wall, WallId, WallSet};
use crate::output::{DrawnNote, MemberRole};
use crate::place::{EPS, WallGeo};

/// Most parts and copies of them at one place.
const MAX_FITS: usize = 500;
/// Most pairs of parts in each other's way that are named at one place.
const MAX_OVERLAPS: usize = 10;
/// How far a part may go past the plates before it does not fit any more.
const LITTLE: f64 = 1.0;
/// So much of a wall beside its corner says how high it is there.
const AT_END: f64 = 100.0;

/// What is over and under each other in the framing of a wall.
#[derive(Clone, Copy)]
pub(crate) struct Levels<'a> {
    pub foot: &'a Foot,
    /// The upper side of the bottom plate.
    pub base: &'a Foot,
    pub soffit: &'a Soffit,
    pub edge: &'a Edge,
}

/// The end of a wall at a square corner of a room.
#[derive(Debug, Clone)]
pub(crate) struct Met {
    pub other: WallId,
    /// The other wall runs through and this one ends at it.
    pub is_guest: bool,
    /// The faces of the other wall along this one, from the corner.
    pub along: Vec<(Line, f64)>,
    pub drawn: Option<Drawn>,
}

impl Met {
    /// The parts of a drawn detail that belong to this wall.
    pub fn parts(&self) -> impl Iterator<Item = &DrawnPart> {
        let parts = self.drawn.iter().flat_map(|drawn| &drawn.parts);
        parts.filter(|part| part.of_other == self.is_guest)
    }

    /// How far they reach into this wall from the corner.
    pub fn reach(&self) -> f64 {
        reach(self.along.clone(), self.parts()).1
    }
}

/// The lines along an opening of this width, from its left edge.
fn along_opening(width: f64) -> Vec<(Line, f64)> {
    vec![
        (Line::Left, 0.0),
        (Line::Right, width),
        (Line::Middle, width / 2.0),
    ]
}

/// Whether the left edge of an opening, as seen from the room, is the one nearer the end of the wall.
fn is_turned(wall: &Wall) -> bool {
    wall.side == Side::Right
}

/// From where to where a drawn detail takes up the wall at an opening.
pub(crate) fn taken(wall: &Wall, op: &Op, drawn: &Drawn) -> (f64, f64) {
    let width = op.x1 - op.x0;
    let (low, high) = reach(along_opening(width), &drawn.parts);
    let (low, high) = (low.min(0.0), high.max(width));
    if is_turned(wall) {
        (op.x1 - high, op.x1 - low)
    } else {
        (op.x0 + low, op.x0 + high)
    }
}

pub(crate) fn at_opening(wall: &Wall, geo: &WallGeo, op: &Op, levels: Levels) -> Spot {
    let over = (op.x0, op.x1);
    let is_turned = is_turned(wall);
    let own = Some((op.zb, op.zt));
    Spot {
        wall: wall.id,
        geo: *geo,
        origin: if is_turned { op.x1 } else { op.x0 },
        is_turned,
        lines: Lines {
            along: along_opening(op.x1 - op.x0),
            across: faces(&Zones::new(wall), wall.framing.stud_depth),
            up: heights(levels, over, own),
        },
    }
}

pub(crate) fn at_corner(
    wall: &Wall,
    geo: &WallGeo,
    at_start: bool,
    met: &Met,
    levels: Levels,
) -> Spot {
    let (origin, over) = if at_start {
        (0.0, (0.0, AT_END.min(geo.length)))
    } else {
        (geo.length, ((geo.length - AT_END).max(0.0), geo.length))
    };
    Spot {
        wall: wall.id,
        geo: *geo,
        origin,
        is_turned: !at_start,
        lines: Lines {
            along: met.along.clone(),
            across: faces(&Zones::new(wall), wall.framing.stud_depth),
            up: heights(levels, over, None),
        },
    }
}

/// The lines along a joint between two elements.
fn along_joint() -> Vec<(Line, f64)> {
    vec![(Line::Joint, 0.0)]
}

/// How much of a wall a drawn joint takes up on each side.
pub(crate) fn half_of_joint(drawn: &Drawn) -> f64 {
    let (low, high) = reach(along_joint(), &drawn.parts);
    high.max(-low)
}

/// The place of a joint; `over` says where along the wall its height is that of the joint.
pub(crate) fn at_joint(
    wall: &Wall,
    geo: &WallGeo,
    at: f64,
    over: (f64, f64),
    levels: Levels,
) -> Spot {
    Spot {
        wall: wall.id,
        geo: *geo,
        origin: at,
        is_turned: is_turned(wall),
        lines: Lines {
            along: along_joint(),
            across: faces(&Zones::new(wall), wall.framing.stud_depth),
            up: heights(levels, over, None),
        },
    }
}

/// The parts of a joint, each with the height that the wall has over its whole length: one that lies across the joint
/// is under both elements. `levels` are those of the wall, not of one element.
pub(crate) fn fit_joint<'a>(
    wall: &Wall,
    geo: &WallGeo,
    at: f64,
    drawn: &'a Drawn,
    levels: Levels,
) -> Result<Vec<Fit<'a>>> {
    let along = Lines {
        along: along_joint(),
        ..Lines::default()
    };
    let (start, end) = (levels.edge.start(), levels.edge.end());
    let mut all = Vec::with_capacity(drawn.parts.len());
    for part in &drawn.parts {
        let (low, high) = part.stretch(&along).unwrap_or_default();
        let (from, to) = if is_turned(wall) {
            (at - high, at - low)
        } else {
            (at + low, at + high)
        };
        let mut over = (from.max(start), to.min(end));
        if over.1 - over.0 <= EPS {
            over = ((at - AT_END).max(start), (at + AT_END).min(end));
        }
        let spot = at_joint(wall, geo, at, over, levels);
        all.extend(spot.fit(std::iter::once(part), None)?);
    }
    Ok(all)
}

/// The framing of a wall as it is worked out for the wall as one part.
pub(crate) fn with_levels<R>(
    wall: &Wall,
    geo: &WallGeo,
    make: impl FnOnce(Levels) -> R,
) -> Option<R> {
    let framing = Zones::new(wall).framing;
    let layer = wall.layers.get(framing)?;
    let edge = edge_of(wall, framing, layer.top, (0.0, geo.length))?;
    let edge = if wall.gable_apart {
        edge.capped(wall.height)
    } else {
        edge
    };
    let edge = edge.for_frame(wall.framing.stud_width);
    let (plates, head) = (wall.foot_rules(), wall.head_rules());
    let foot = foot_of(wall, layer.bottom);
    let base = foot.raised(f64::from(plates.pieces) * plates.thickness);
    let soffit = Soffit::new(&edge, head.pieces, head.thickness);
    Some(make(Levels {
        foot: &foot,
        base: &base,
        soffit: &soffit,
        edge: &edge,
    }))
}

/// What somebody drew into the layers for the corners of a wall and for its joints at these places.
pub(crate) fn patches_beside(
    wall: &Wall,
    geo: &WallGeo,
    ends: &Ends,
    joints: impl Iterator<Item = f64>,
) -> Result<Vec<Patch>> {
    let all = with_levels(wall, geo, |levels| {
        let mut all = Vec::new();
        for (at_start, met) in [true, false].into_iter().zip(&ends.met) {
            if let Some(met) = met {
                let spot = at_corner(wall, geo, at_start, met, levels);
                all.extend(spot.fit(met.parts(), None)?);
            }
        }
        for (at, drawn) in joints.zip(std::iter::repeat(wall.drawn_joint())) {
            if let Some(drawn) = drawn {
                all.extend(fit_joint(wall, geo, at, drawn, levels)?);
            }
        }
        Ok(Patch::of(wall, &all, levels))
    });
    all.unwrap_or_else(|| Ok(Vec::new()))
}

/// The place of an opening for what somebody draws there; none if the wall has no framing.
pub fn opening_spot(set: &WallSet, id: OpeningId) -> Option<Spot> {
    let opening = set.openings.iter().find(|own| own.id == id)?;
    let wall = set.walls.iter().find(|wall| wall.id == opening.wall)?;
    let geo = WallGeo::new(wall).ok()?;
    let op = Op::new(wall, opening);
    with_levels(wall, &geo, |levels| at_opening(wall, &geo, &op, levels))
}

/// The place of a joint so far from the start of a wall for what somebody draws there; none if the wall
/// has no framing.
pub fn joint_spot(set: &WallSet, wall: WallId, at: f64) -> Option<Spot> {
    let wall = set.walls.iter().find(|own| own.id == wall)?;
    let geo = WallGeo::new(wall).ok()?;
    let over = ((at - AT_END).max(0.0), (at + AT_END).min(geo.length));
    with_levels(wall, &geo, |levels| at_joint(wall, &geo, at, over, levels))
}

/// The two walls of a corner for what somebody draws there.
#[derive(Debug, Clone)]
pub struct CornerSpots {
    /// Where the base lines meet.
    pub at: DVec2,
    /// The wall that runs through, and the one that ends at it.
    pub runs: Spot,
    pub butts: Spot,
    /// What they are built with there, if somebody drew it.
    pub drawn: Option<Drawn>,
}

/// All corners of rooms at which the framing of two walls meets at a right angle.
pub fn corner_spots(set: &WallSet) -> Result<Vec<CornerSpots>> {
    let geos = set.walls.iter().map(WallGeo::new);
    let geos = geos.collect::<Result<Vec<_>>>()?;
    let (ends, _) = junction::find(set, &geos)?;
    let mut all = Vec::new();
    for ((wall, geo), ends) in set.walls.iter().zip(&geos).zip(&ends) {
        for (at_start, met) in [true, false].into_iter().zip(&ends.met) {
            if let Some(met) = met {
                let spot = |levels: Levels| at_corner(wall, geo, at_start, met, levels);
                let at = if at_start { wall.start } else { wall.end };
                all.extend(with_levels(wall, geo, spot).map(|spot| (spot, met, at)));
            }
        }
    }
    let hosts = all.iter().filter(|(_, met, _)| !met.is_guest);
    let corners = hosts.filter_map(|(runs, met, at)| {
        let mut guests = all.iter().filter(|(_, guest, _)| guest.is_guest);
        let guest = guests.find(|(spot, guest, there)| {
            spot.wall == met.other
                && guest.other == runs.wall
                && there.distance(*at) <= set.junction_tolerance
        });
        Some(CornerSpots {
            at: *at,
            runs: runs.clone(),
            butts: guest?.0.clone(),
            drawn: met.drawn.clone(),
        })
    });
    Ok(corners.collect())
}

/// The parts of a detail at one place, and the faces of the framing they are in.
pub(crate) struct Fits<'a> {
    pub all: Vec<Fit<'a>>,
    pub t: (f64, f64),
}

impl<'a> Fits<'a> {
    /// Refuses what goes into the plates or beyond the wall without having been drawn like that.
    pub fn new(
        all: Vec<Fit<'a>>,
        t: (f64, f64),
        levels: Levels,
        (wall, opening): (WallId, Option<OpeningId>),
    ) -> Result<Self> {
        if all.len() > MAX_FITS {
            return Err(WallError::TooManyParts {
                wall,
                limit: MAX_FITS,
            });
        }
        let fits = Self { all, t };
        let beyond = fits.framing().find(|fit| {
            let over = fit.along();
            let low = if fit.begins_in_plate() {
                levels.foot.lowest(over)
            } else {
                levels.base.lowest(over)
            };
            let high = if fit.ends_in_plate() {
                levels.edge.lowest(over)
            } else {
                levels.soffit.lowest(over)
            };
            let (at_foot, at_head) = fit.is_at_plates();
            fit.lo.z < low - LITTLE && !at_foot || fit.hi.z > high + LITTLE && !at_head
        });
        match beyond {
            Some(fit) => Err(WallError::DrawnDoesNotFit {
                wall,
                opening,
                part: fit.part.name.clone(),
            }),
            None => Ok(fits),
        }
    }

    pub fn is_in_framing(&self, fit: &Fit) -> bool {
        let (from, to) = fit.across();
        from < self.t.1 - EPS && to > self.t.0 + EPS
    }

    /// Those that are between the faces of the framing, at least with a piece.
    pub fn framing(&self) -> impl Iterator<Item = &Fit<'a>> {
        self.all.iter().filter(|fit| self.is_in_framing(fit))
    }

    /// Where a sheet joint may lie on a stud.
    pub fn axis(&self, fit: &Fit) -> Option<f64> {
        let (from, to) = fit.across();
        let is_deep = from <= self.t.0 + EPS && to >= self.t.1 - EPS;
        let (low, high) = fit.along();
        (fit.is_full() && is_deep).then_some((low + high) / 2.0)
    }

    /// The stretch of the wall that these take up together with another one.
    pub fn stretch(&self, wanted: impl Fn(&Fit) -> bool, with: (f64, f64)) -> (f64, f64) {
        let own = self.framing().filter(|fit| wanted(fit));
        own.fold(with, |(low, high), fit| {
            (low.min(fit.lo.x), high.max(fit.hi.x))
        })
    }

    /// Two parts that are in each other's way.
    pub fn overlaps(&self, (wall, opening): (WallId, Option<OpeningId>)) -> Vec<DrawnNote> {
        let mut out = Vec::new();
        for (index, one) in self.all.iter().enumerate() {
            for other in self.all.iter().skip(index + 1) {
                if one.meets(other) {
                    out.push(DrawnNote::Overlap {
                        wall,
                        opening,
                        parts: [one.part.name.clone(), other.part.name.clone()],
                    });
                    if out.len() == MAX_OVERLAPS {
                        return out;
                    }
                }
            }
        }
        out
    }
}

/// Adds a part. Studs follow the plates also where these slope.
pub(crate) fn put(
    b: &mut Builder,
    uprights: &Uprights,
    key: String,
    fit: &Fit,
    opening: Option<OpeningId>,
) -> Result<()> {
    let (at_foot, at_head) = fit.is_at_plates();
    if !fit.is_upright() || !(at_foot || at_head || fit.is_on_ground()) {
        return b.add_fit(key, fit, opening);
    }
    let mut own = uprights.at(fit.across());
    if !at_foot {
        own = own.past_the_plate();
    }
    let role = MemberRole::DrawnUpright;
    let stands = if at_head {
        let foot = if at_foot {
            own.lowest(fit.along())
        } else {
            fit.lo.z
        };
        own.stand(b, key, role, fit.along(), (foot, MIN_PIECE), opening)?
    } else {
        own.stand_to(b, (key, role), fit.along(), fit.hi.z, opening)?;
        true
    };
    if stands { b.call_last(fit) } else { Ok(()) }
}

/// A stud of the grid where a drawn detail is: it fills what that leaves free between the plates, above
/// and below the opening too. Returns whether there is timber from the opening up to the plates.
pub(crate) fn fill(
    b: &mut Builder,
    uprights: &Uprights,
    (op, fits): (&Op, &Fits),
    (from, to): (f64, f64),
    number: &str,
) -> Result<bool> {
    let (low, high) = (uprights.lowest((from, to)), uprights.highest((from, to)));
    let mut free = vec![(low, high)];
    let is_beside = |a: f64, z: f64| from < z - EPS && to > a + EPS;
    if is_beside(op.x0, op.x1) {
        free = cut_out(free, op.zb, op.zt);
    }
    for fit in fits.framing().filter(|fit| is_beside(fit.lo.x, fit.hi.x)) {
        free = cut_out(free, fit.lo.z, fit.hi.z);
    }
    let mut is_closed = !free.iter().any(|(_, top)| *top > high - EPS);
    let id = op.id.0;
    for (index, &(bottom, top)) in free.iter().enumerate() {
        if top - bottom < MIN_CRIPPLE - EPS {
            continue;
        }
        if top > high - EPS {
            let key = format!("o{id}/above{number}");
            let role = MemberRole::CrippleAbove;
            let foot = (bottom, MIN_CRIPPLE - EPS);
            is_closed |= uprights.stand(b, key, role, (from, to), foot, Some(op.id))?;
        } else if bottom < low + EPS {
            let what = (format!("o{id}/below{number}"), MemberRole::CrippleBelow);
            uprights.stand_to(b, what, (from, to), top, Some(op.id))?;
        } else {
            let key = format!("o{id}/between{number}-{index}");
            let (lo, hi) = uprights.piece((from, to), (bottom, top));
            b.add(key, MemberRole::CrippleBelow, lo, hi, Some(op.id))?;
        }
    }
    let straddles = |edge: f64| from < edge - EPS && to > edge + EPS;
    Ok(is_closed && !straddles(op.x0) && !straddles(op.x1))
}
