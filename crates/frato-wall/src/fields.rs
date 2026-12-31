//! What timbers that somebody drew into an opening leave free of it. A post makes two fields: each takes a window of its
//! own, and the layers of the wall close the post between them. Specification: `docs/specs/details.md`, section 4.

use std::cmp::Reverse;
use std::collections::BTreeMap;

use frato_geom::DVec2;

use crate::build::above_foot;
use crate::builder::Op;
use crate::detail::OpeningRules;
use crate::drawn::Fit;
use crate::edge::extent;
use crate::fitting::{Levels, opening_spot, with_levels};
use crate::junction::Zones;
use crate::model::{Opening, OpeningId, Reach, Wall, WallSet};
use crate::place::EPS;

/// Nothing is put into a field that is narrower or lower.
const LEAST: f64 = 200.0;
/// What ends this near to an edge goes up to it, and what is free is at least that wide.
const AT_EDGE: f64 = 1.0;
/// What reaches no further than this into a field is in the gap around a window.
const IN_GAP: f64 = 40.0;
pub(crate) const MOST: usize = 16;

/// What holds one side of a field: a timber of the detail, by its number and that of its copy, or the edge of the opening.
pub type Bound = Option<(u32, usize)>;

/// A free part of an opening, in the coordinates of its wall.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Field {
    /// From the start of the wall to the edge nearer to it.
    pub position: f64,
    /// Above the foot of the wall.
    pub sill: f64,
    pub width: f64,
    pub height: f64,
    /// What it lies between: on the left and on the right as seen from the room, below and above.
    pub between: [Bound; 4],
    /// Where these sides are in the opening, from its edge nearer to the start of the wall and from its lower one.
    pub at: [f64; 4],
    /// Whether it begins at the lower edge of the opening, or on a threshold that lies there.
    pub is_low: bool,
}

impl Field {
    /// How many timbers, and how many other sides, it has in common with another one. The number of a timber says nothing in
    /// `another_detail`: there one is the same if it is at the same place, and is worth no more than an edge of the opening.
    fn common(&self, other: &Self, another_detail: bool) -> (usize, usize) {
        let ats = self.at.iter().zip(&other.at);
        let sides = self.between.iter().zip(&other.between).zip(ats);
        let same = sides.filter(|((one, other), (at, there))| match (one, other) {
            (Some(_), Some(_)) if another_detail => (*at - *there).abs() < AT_EDGE,
            _ => one == other,
        });
        let (timbers, edges): (Vec<_>, Vec<_>) =
            same.partition(|((one, _), _)| one.is_some() && !another_detail);
        (timbers.len(), edges.len())
    }
}

/// What is free of an opening.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Fields {
    /// Along the wall and then upwards; the whole opening if nothing stands in it.
    pub all: Vec<Field>,
    /// What is free too, but too narrow or too low for a window. It stays open in every layer.
    pub narrow: Vec<Field>,
    /// The names of the timbers beside and between them.
    pub between: Vec<String>,
    /// A timber that ends in the middle of a field.
    pub in_way: Option<String>,
    /// What timbers that touch leave between them: nothing.
    closed: Vec<Field>,
    /// Which detail the timbers are from.
    detail: u64,
    /// What was drawn into the layers.
    pub(crate) patches: Vec<Patch>,
}

impl Fields {
    /// Whether two fields, one from before a change and one from after it, have all sides in common.
    fn is_same(&self, now: &Self, one: &Field, other: &Field) -> bool {
        let (timbers, edges) = one.common(other, self.detail != now.detail);
        timbers + edges == one.between.len()
    }

    /// Whether one is too small `now` that was not among those before.
    pub fn is_narrower(&self, now: &Self) -> bool {
        let is_known = |field| self.narrow.iter().any(|own| self.is_same(now, own, field));
        !now.narrow.iter().all(is_known)
    }

    /// Where these fields are after a change, by their numbers here and there. A field is the same one as long as the same
    /// timbers and edges are around it. One of which a timber is gone goes on in the new field that has most in common
    /// with it, those that are `wanted` first. The others, and those that are too small now, have no place any more.
    pub fn followed(&self, now: &Self, wanted: impl Fn(u32) -> bool) -> BTreeMap<u32, u32> {
        let has = |fields: &Self, own: &Field| {
            let all = fields.all.iter().chain(&fields.narrow);
            let mut all = all.chain(&fields.closed);
            all.any(|field| self.is_same(now, field, own))
        };
        let mut pairs = Vec::new();
        for (from, old) in (0..).zip(&self.all) {
            for (to, new) in (0..).zip(&now.all) {
                if self.is_same(now, old, new) || !has(now, old) && !has(self, new) {
                    let common = old.common(new, self.detail != now.detail);
                    let first = Reverse((wanted(from), common));
                    pairs.push((first, from, to));
                }
            }
        }
        pairs.sort_unstable();
        let mut places = BTreeMap::new();
        for (_, from, to) in pairs {
            if !places.contains_key(&from) && places.values().all(|taken| *taken != to) {
                places.insert(from, to);
            }
        }
        places
    }
}

/// What somebody drew into a layer. Those outside of the framing leave its room free.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Patch {
    pub layer: usize,
    room: Room,
}

impl Patch {
    /// Those of all these parts. One that is cut to a slope is as high as its highest corner.
    pub fn of<'a>(wall: &Wall, fits: &'a [Fit<'a>], levels: Levels) -> Vec<Self> {
        let zones = Zones::new(wall);
        let in_layers = fits.iter().flat_map(|fit| {
            let (from, to) = fit.across();
            let own = (0..wall.layers.len()).filter(|layer| {
                let (ta, tb) = zones.range(*layer);
                from < tb - EPS && to > ta + EPS
            });
            let own: Vec<usize> = own.collect();
            let mut room = Room::of(fit);
            if fit.is_upright() && fit.is_at_plates().1 {
                let shape = levels.soffit.under(room.x, room.z.0);
                room.z.1 = room.z.1.max(extent(&shape, DVec2::Y).1);
            }
            own.into_iter().map(move |layer| Self { layer, room })
        });
        in_layers.collect()
    }

    /// As a layer sees it.
    pub fn hole(&self) -> Op {
        let Room { x, z, .. } = self.room;
        Op {
            id: OpeningId(0),
            x0: x.0,
            x1: x.1,
            zb: z.0,
            zt: z.1,
            rules: OpeningRules::default(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Room {
    x: (f64, f64),
    z: (f64, f64),
    /// What holds it at the start and at the end of the wall, below and above.
    between: [Bound; 4],
    is_low: bool,
}

impl Room {
    fn of(fit: &Fit) -> Self {
        Self {
            x: fit.along(),
            z: (fit.lo.z, fit.hi.z),
            between: [None; 4],
            is_low: false,
        }
    }

    fn meets(&self, other: &Self) -> bool {
        let meet = |a: (f64, f64), b: (f64, f64)| a.0 < b.1 - AT_EDGE && b.0 < a.1 - AT_EDGE;
        meet(self.x, other.x) && meet(self.z, other.z)
    }

    fn field(&self) -> Field {
        Field {
            position: self.x.0,
            sill: self.z.0,
            width: self.x.1 - self.x.0,
            height: self.z.1 - self.z.0,
            between: self.between,
            at: [0.0; 4],
            is_low: self.is_low,
        }
    }

    fn has(&self, least: f64) -> bool {
        self.x.1 - self.x.0 >= least && self.z.1 - self.z.0 >= least
    }

    fn is_large(&self) -> bool {
        self.has(LEAST)
    }

    /// Whether a part does not come nearer to the middle than the gap around a window is wide.
    fn has_at_edge(&self, part: &Self) -> bool {
        let beside = |own: (f64, f64), part: (f64, f64)| {
            part.1 <= own.0 + IN_GAP || part.0 >= own.1 - IN_GAP
        };
        beside(self.x, part.x) || beside(self.z, part.z)
    }
}

/// Divides an opening by what goes from edge to edge of it, and the parts so made by what goes from edge to edge of
/// them.
fn divide(whole: Room, parts: &[(Room, &Fit)]) -> Fields {
    let mut out = Fields::default();
    let mut open = vec![whole];
    while let Some(room) = open.pop() {
        let goes = |own: (f64, f64), part: (f64, f64)| {
            part.0 <= own.0 + AT_EDGE && part.1 >= own.1 - AT_EDGE
        };
        let is_large = room.is_large();
        let waiting = open.iter().filter(|room| room.is_large()).count();
        let is_full = is_large && out.all.len() + waiting + 1 >= MOST;
        let here = || parts.iter().filter(|(part, _)| part.meets(&room));
        let upright = here().find(|(part, _)| goes(room.z, part.z));
        let lying = here().find(|(part, _)| goes(room.x, part.x));
        let bound = |fit: &Fit| Some((fit.part.id, fit.copy));
        let [start, end, below, above] = room.between;
        let (pieces, fit) = match (upright, lying) {
            (Some((part, fit)), _) if !is_full => {
                let before = Room {
                    x: (room.x.0, part.x.0),
                    between: [start, bound(fit), below, above],
                    ..room
                };
                let behind = Room {
                    x: (part.x.1, room.x.1),
                    between: [bound(fit), end, below, above],
                    ..room
                };
                ([before, behind], fit)
            }
            (None, Some((part, fit))) if !is_full => {
                let under = Room {
                    z: (room.z.0, part.z.0),
                    between: [start, end, below, bound(fit)],
                    ..room
                };
                let over = Room {
                    z: (part.z.1, room.z.1),
                    between: [start, end, bound(fit), above],
                    is_low: part.z.0 <= whole.z.0 + AT_EDGE,
                    ..room
                };
                ([under, over], fit)
            }
            _ => {
                if !is_large {
                    out.narrow.push(room.field());
                    continue;
                }
                let mut in_way = here().filter(|(part, _)| !room.has_at_edge(part));
                let in_way = in_way.next().map(|(_, fit)| fit.part.name.clone());
                out.in_way = out.in_way.or(in_way);
                out.all.push(room.field());
                continue;
            }
        };
        if (is_large || room == whole) && !out.between.contains(&fit.part.name) {
            out.between.push(fit.part.name.clone());
        }
        let (left, closed): (Vec<Room>, Vec<Room>) =
            pieces.into_iter().partition(|room| room.has(AT_EDGE));
        open.extend(left);
        out.closed.extend(closed.iter().map(Room::field));
    }
    for fields in [&mut out.all, &mut out.narrow] {
        fields.sort_by(|a, b| {
            let along = a.position.total_cmp(&b.position);
            along.then(a.sill.total_cmp(&b.sill))
        });
    }
    out
}

/// The parts of an opening that the timbers of a drawn detail leave free. None if there is no such opening.
pub fn opening_fields(set: &WallSet, id: OpeningId) -> Option<Fields> {
    let opening = set.openings.iter().find(|own| own.id == id)?;
    let wall = set.walls.iter().find(|wall| wall.id == opening.wall)?;
    let op = Op::new(wall, opening);
    let whole = Room {
        x: (op.x0, op.x1),
        z: (op.zb, op.zt),
        between: [None; 4],
        is_low: true,
    };
    let drawn = wall.drawn_for(opening);
    let spot = drawn.and_then(|drawn| Some((drawn, opening_spot(set, id)?)));
    // What does not fit is refused when the wall is built.
    let fits = spot.as_ref().and_then(|(drawn, spot)| {
        let fits = spot.fit(&drawn.parts, Some(id));
        fits.ok()
    });
    let fits = fits.unwrap_or_default();
    let zones = Zones::new(wall);
    let (ta, tb) = zones.range(zones.framing);
    let framing = fits.iter().filter(|fit| {
        let (from, to) = fit.across();
        from < tb - EPS && to > ta + EPS
    });
    let parts: Vec<(Room, &Fit)> = framing.map(|fit| (Room::of(fit), fit)).collect();
    let mut fields = divide(whole, &parts);
    if fields.between.is_empty() {
        // Also if no window goes into it.
        let whole = std::mem::take(&mut fields.narrow);
        fields.all.extend(whole);
    }
    let is_turned = spot.as_ref().is_some_and(|(_, spot)| spot.is_turned);
    let all = fields.all.iter_mut().chain(&mut fields.narrow);
    for field in all.chain(&mut fields.closed) {
        let (from, low) = (field.position - op.x0, field.sill - op.zb);
        field.at = [from, from + field.width, low, low + field.height];
        if is_turned {
            field.between.swap(0, 1);
            field.at.swap(0, 1);
        }
    }
    if let Some((drawn, spot)) = &spot {
        fields.detail = drawn.id;
        let patches = with_levels(wall, &spot.geo, |levels| Patch::of(wall, &fits, levels));
        fields.patches = patches.unwrap_or_default();
    }
    Some(fields)
}

/// The openings of a layer around one that is divided. `op` is the one between the timbers.
pub(crate) fn openings_in(
    opening: &Opening,
    op: &Op,
    fields: &Fields,
    place: (&Wall, usize),
) -> Vec<Op> {
    let windows = fields.all.iter().enumerate();
    let windows = windows.map(|(at, field)| (field, opening.reach(at, place.1)));
    let narrow = fields.narrow.iter();
    let narrow = narrow.map(|field| (field, Reach::default()));
    let own = windows.chain(narrow).map(|(field, reach)| {
        let is_open = |size: f64, a: f64, b: f64| size - a - b >= AT_EDGE;
        let fits = is_open(field.width, reach.start, reach.end)
            && is_open(field.height, reach.bottom, reach.top);
        let reach = if fits { reach } else { Reach::default() };
        Op {
            x0: field.position + reach.start,
            x1: field.position + field.width - reach.end,
            zb: field.sill + above_foot(place, field.sill, reach.bottom),
            zt: field.sill + field.height - reach.top,
            ..*op
        }
    });
    own.collect()
}
