//! The edge of a floor between two storeys: which walls cover it with their outer layers, and what is in their way.
//! Specification: `docs/specs/floor.md`, section 7.

use std::collections::{BTreeMap, BTreeSet};

use frato_command::{Language, Message, number};
use frato_geom::DVec2;
use frato_wall::{Layer, LayerRole, Notch, Skirt, Wall, WallId};

use crate::floor_plan::FloorPlan;
use crate::floor_plan::Surface;
use crate::floors::floors_of;
use crate::gables::studs;
use crate::one_level::{AT_SIDE, BEFORE_EDGE, is_one_level};
use crate::recipe::Plans;
use crate::stacking::{crossings, meets};
use crate::wall_outline::inside;
use crate::wall_plan::{direction, distance, inward};
use crate::walls::{walls_mut, walls_of};

/// So much may lie between a wall and the floor: strips, shims, a thin layer.
const GAP: f64 = 50.0;
/// So far beside the studs a floor that ends with them does not reach.
const BESIDE: f64 = 5.0;
/// What is shorter along a wall is in nobody's way, in mm.
const SHORT: f64 = 10.0;
/// A floor that stands out further than this is a balcony or a part of the house.
const JUTS_OUT: f64 = 500.0;
/// Lines that turn by less than this run side by side (sine of the angle).
const STRAIGHT: f64 = 0.02;
/// Walls that meet at a smaller angle than this make no corner (sine of the angle).
const CORNER: f64 = 0.1;
/// Ends that are no further from a wall than this meet it, in mm.
const MEETS: f64 = 5.0;

/// Why the edge of a floor stays open under a wall.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Why {
    Sloping,
    /// The floor stands out before the studs.
    StandsOut,
    /// The wall has nothing outside of its studs.
    Bare,
}

/// A part of the edge that stays open.
#[derive(Debug, Clone, Copy)]
struct Open {
    why: Why,
    side: Option<Side>,
    /// From where to where along the wall; none if it is as long as that.
    along: Option<Stretch>,
}

/// What the outer layers of a wall find at a floor on which it stands.
#[derive(Debug, Default)]
struct Found {
    /// So far down they can go, 0 if not at all.
    depth: f64,
    /// What they leave out there.
    notches: Vec<Notch>,
    open: Vec<Open>,
}

/// A side of a floor, how far it lies before the studs of a wall, and where it is along that wall.
#[derive(Debug, Clone, Copy)]
struct Side {
    number: u32,
    before: f64,
    along: Stretch,
}

/// Something in the strip of the outer layers, up to a height above the origin.
#[derive(Debug, Clone, Copy)]
struct Taken {
    along: Stretch,
    top: f64,
}

/// From where to where along a wall, in mm from its start.
type Stretch = (f64, f64);

/// The stretches of a line that lie in a ring, in mm from its start.
fn stretches(ring: &[DVec2], from: DVec2, to: DVec2) -> Vec<Stretch> {
    let way = to - from;
    let mut places = crossings(ring, from, to);
    places.extend([0.0, 1.0]);
    places.sort_by(f64::total_cmp);
    let pairs = places.iter().zip(places.iter().skip(1));
    let within = pairs.filter(|(a, b)| a < b && inside(ring, from + way * ((*a + *b) / 2.0)));
    let length = way.length();
    within.map(|(a, b)| (a * length, b * length)).collect()
}

/// Puts stretches together that touch or overlap.
fn joined(mut all: Vec<Stretch>) -> Vec<Stretch> {
    all.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut out: Vec<Stretch> = Vec::with_capacity(all.len());
    for (from, to) in all {
        match out.last_mut() {
            Some(last) if from <= last.1 + SHORT => last.1 = last.1.max(to),
            _ => out.push((from, to)),
        }
    }
    out
}

/// What is left of a stretch beside the others.
fn left_of(whole: Stretch, others: &[Stretch]) -> Vec<Stretch> {
    let mut out = Vec::new();
    let mut from = whole.0;
    for own in joined(others.to_vec()) {
        out.push((from, own.0.min(whole.1)));
        from = from.max(own.1);
    }
    out.push((from, whole.1));
    out.retain(|(from, to)| to - from > SHORT);
    out
}

/// How far from each end of a wall the layers of the walls that it meets there can reach. At a corner that goes into
/// the house its own layers end so much earlier.
fn at_corners(plans: &Plans, wall: &Wall) -> [f64; 2] {
    let along = direction(wall);
    [wall.start, wall.end].map(|end| {
        let others = walls_of(plans).filter(|other| other.id != wall.id);
        let near = others.filter(|other| distance(end, other) <= MEETS);
        let depths = near.filter_map(|other| {
            let turn = direction(other).perp_dot(along).abs();
            (turn > CORNER).then(|| (other.thickness() + wall.thickness()) / turn)
        });
        depths.fold(0.0, f64::max) + SHORT
    })
}

fn body(wall: &Wall) -> [DVec2; 4] {
    let across = inward(wall) * wall.thickness();
    [wall.start, wall.end, wall.end + across, wall.start + across]
}

/// The body of a wall as it is built: one that ends at the side of another wall goes up to the face of that one, however far
/// its line goes on.
fn built(plans: &Plans, wall: &Wall) -> Vec<DVec2> {
    let into = inward(wall);
    let ends = [(wall.start, direction(wall)), (wall.end, -direction(wall))];
    let [start, end] = ends.map(|(end, away)| {
        let hosts = walls_of(plans)
            .filter(|host| host.id != wall.id && is_one_level(host, wall, end, AT_SIDE));
        let cuts = hosts.filter_map(|host| {
            let (along, out) = (direction(host), inward(host));
            let (place, depth) = ((end - host.start).dot(along), (end - host.start).dot(out));
            let is_tee = along.perp_dot(away).abs() > CORNER
                && (MEETS..=host.length() - MEETS).contains(&place)
                && (-MEETS..=host.thickness() + MEETS).contains(&depth);
            let face = if away.dot(out) > 0.0 {
                host.thickness()
            } else {
                0.0
            };
            let cut = |across: f64| (face - depth - across * into.dot(out)) / away.dot(out);
            is_tee.then(|| [cut(0.0), cut(wall.thickness())])
        });
        let most = |a: [f64; 2], b: [f64; 2]| if b[0] + b[1] > a[0] + a[1] { b } else { a };
        let [near, far] = cuts.reduce(most).unwrap_or_default();
        [
            end + away * near,
            end + into * wall.thickness() + away * far,
        ]
    });
    vec![start[0], end[0], end[1], start[1]]
}

/// Whether the wall has no layer outside of its studs.
fn is_bare(wall: &Wall) -> bool {
    let is_framing = |layer: &Layer| layer.role == LayerRole::Framing;
    let framing = wall.layers.iter().position(is_framing);
    framing.is_none_or(|framing| framing + 1 == wall.layers.len())
}

/// The sides of the floor that run along the wall.
fn sides_of(floor: &FloorPlan, wall: &Wall) -> Vec<Side> {
    let (along, out) = (direction(wall), inward(wall));
    let face = wall.start + out * studs(wall).1;
    let nexts = floor.corners.iter().cycle().skip(1);
    let sides = floor.corners.iter().zip(nexts).zip(&floor.sides);
    let beside = sides.filter_map(|((from, to), number)| {
        let place = |point: &DVec2| (*point - face).dot(along);
        let (a, b) = (place(from), place(to));
        let shared = (a.min(b).max(0.0), a.max(b).min(wall.length()));
        let turn = (*to - *from).normalize_or_zero().perp_dot(along).abs();
        let before = (from.midpoint(*to) - face).dot(out);
        let is_beside = turn < STRAIGHT && shared.1 - shared.0 > SHORT && before.abs() <= JUTS_OUT;
        is_beside.then_some(Side {
            number: *number,
            before,
            along: shared,
        })
    });
    beside.collect()
}

/// Where a ring lies in the strip before the studs of a wall between two depths, along the wall. The places reach
/// beyond its ends by `more`.
fn in_strip(wall: &Wall, ring: &[DVec2], (near, far): (f64, f64), more: [f64; 2]) -> Vec<Stretch> {
    let (along, out) = (direction(wall), inward(wall));
    let corners = ring.iter().map(|corner| (*corner - wall.start).dot(out));
    // The stretches change evenly between two corners of the ring.
    let corners = corners.flat_map(|depth| [depth - 0.01, depth + 0.01]);
    let mut depths: Vec<f64> = corners
        .filter(|depth| near < *depth && *depth < far)
        .collect();
    depths.extend([near, far]);
    depths.sort_by(f64::total_cmp);
    let at = |depth: &f64| {
        let into = out * *depth;
        let (from, to) = (wall.start - along * more[0], wall.end + along * more[1]);
        let all = stretches(ring, from + into, to + into).into_iter();
        let all = all.map(|(a, b)| (a - more[0], b - more[0]));
        all.collect::<Vec<Stretch>>()
    };
    let rows: Vec<Vec<Stretch>> = depths.iter().map(at).collect();
    let mut all: Vec<Stretch> = rows.iter().flatten().copied().collect();
    for (one, next) in rows.iter().zip(rows.iter().skip(1)) {
        if one.len() == next.len() {
            let pairs = one.iter().zip(next);
            all.extend(pairs.map(|(a, b)| (a.0.min(b.0), a.1.max(b.1))));
        }
    }
    joined(all)
}

/// What a wall finds at a floor; none if it does not stand on it, or if there is no open edge at the wall: inside of
/// the house, or where the floor of a lower wing goes on beside it.
fn at_floor(plans: &Plans, floor: &FloorPlan, wall: &Wall) -> Option<Found> {
    let is_on = wall.base > floor.height_at(Surface::Bottom, wall.start)
        && wall.base <= floor.height_at(Surface::Top, wall.start) + GAP;
    if !is_on || !meets(floor, wall) {
        return None;
    }
    let (out, face, length) = (inward(wall), studs(wall).1, wall.length());
    let ends = at_corners(plans, wall);
    let near = face + BESIDE;
    let strip = (near, (wall.thickness() - 1.0).max(near));
    let under = in_strip(wall, &floor.corners, strip, ends);
    // At a corner that goes into the house a part of the floor and of the walls lies beyond the end of the layers.
    let goes_in = [SHORT, length - SHORT].map(|place| {
        under
            .iter()
            .any(|(from, to)| (*from..=*to).contains(&place))
    });
    let low = if goes_in[0] { ends[0] } else { f64::MIN };
    let high = if goes_in[1] {
        length - ends[1]
    } else {
        f64::MAX
    };
    let counts = |own: &Stretch| own.1 > low && own.0 < high;
    let middle = (low.max(0.0), high.min(length));
    let middle = if middle.1 - middle.0 > SHORT {
        middle
    } else {
        (0.0, length)
    };
    let is_whole = |all: &[Stretch]| left_of(middle, all).is_empty();

    let (foot, head) = (
        floor.height_at(Surface::Bottom, wall.start) + 1.0,
        wall.base - 1.0,
    );
    let floors = floors_of(plans).filter(|other| {
        other.number != floor.number
            && other.height_at(Surface::Bottom, wall.start) < head
            && other.height_at(Surface::Top, wall.start) > foot
    });
    let walls = walls_of(plans).filter(|other| {
        // The lower walls and the neighbours on this same plane do not project through the edge.
        let follows = floor.slope.is_some()
            && (other.cross.top.is_some()
                && other.line.first().is_some_and(|p| {
                    (other.base + p.y - floor.height_at(Surface::Bottom, other.start)).abs() < 1.0
                })
                || (other.base - floor.height_at(Surface::Top, other.start)).abs() < 1.0);
        other.id != wall.id && !follows && other.base < head && other.base + other.highest() > foot
    });
    let floors = floors.map(|other| {
        (
            other.corners.clone(),
            other.height_at(Surface::Top, wall.start),
        )
    });
    let walls = walls.map(|other| (built(plans, other), other.base + other.highest()));
    let others = floors.chain(walls).flat_map(|(ring, top)| {
        let all = in_strip(wall, &ring, strip, ends).into_iter();
        all.map(move |along| Taken { along, top })
    });
    let others: Vec<Taken> = others.filter(|own| counts(&own.along)).collect();

    let sides = sides_of(floor, wall);
    let own_whole = is_whole(&in_strip(wall, &floor.corners, (near, near), ends));
    let mut found = Found::default();
    // Where the floor stands out before the studs, and nothing stands before that.
    for side in sides.iter().filter(|side| side.before > BESIDE) {
        let before = out * (face + side.before - BESIDE);
        let middle = wall.start + direction(wall) * ((side.along.0 + side.along.1) / 2.0);
        let beside = walls_of(plans)
            .filter(|other| other.id != wall.id && is_one_level(other, wall, middle, BEFORE_EDGE));
        let beside = beside.flat_map(|other| {
            let shift = |own: Stretch| (own.0 - ends[0], own.1 - ends[0]);
            let more = direction(wall);
            let (from, to) = (wall.start - more * ends[0], wall.end + more * ends[1]);
            let all = stretches(&body(other), from + before, to + before).into_iter();
            all.map(shift).collect::<Vec<Stretch>>()
        });
        let hidden: Vec<Stretch> = beside.chain(others.iter().map(|own| own.along)).collect();
        let shown = left_of(side.along, &hidden).into_iter().filter(counts);
        found.open.extend(shown.map(|along| Open {
            why: if is_bare(wall) {
                Why::Bare
            } else {
                Why::StandsOut
            },
            side: Some(*side),
            along: (!is_whole(&[along])).then_some(along),
        }));
    }
    if own_whole {
        return (!found.open.is_empty()).then_some(found);
    }
    let own = under.into_iter().filter(counts).map(|along| Taken {
        along,
        top: floor.height_at(Surface::Top, wall.start),
    });
    let taken: Vec<Taken> = own.chain(others).collect();
    let above = |level: f64| -> Vec<Stretch> {
        let higher = taken.iter().filter(|own| own.top > level + 1.0);
        higher.map(|own| own.along).collect()
    };
    // Where all of it is taken they end on the lowest of that.
    let mut levels: Vec<f64> = taken.iter().map(|own| own.top).collect();
    levels.push(floor.height_at(Surface::Bottom, wall.start));
    levels.sort_by(f64::total_cmp);
    let mut levels = levels.into_iter().filter(|level| *level < head);
    let level = levels.find(|level| {
        *level >= floor.height_at(Surface::Bottom, wall.start) && !is_whole(&above(*level))
    })?;
    if is_bare(wall) || floor.slope.is_some() {
        let nearest = |a: &&Side, b: &&Side| a.before.abs().total_cmp(&b.before.abs());
        return Some(Found {
            open: vec![Open {
                why: if is_bare(wall) {
                    Why::Bare
                } else {
                    Why::Sloping
                },
                side: sides.iter().min_by(nearest).copied(),
                along: None,
            }],
            ..Found::default()
        });
    }
    found.depth = wall.base - level;
    let higher = taken.iter().filter(|own| own.top > level + 1.0);
    found.notches.extend(higher.map(|own| Notch {
        from: own.along.0,
        to: own.along.1,
        top: own.top.min(wall.base) - wall.base,
    }));
    Some(found)
}

/// Lets the outer layers of new walls cover the edge of the floor on which they stand, unless somebody said that they
/// are not to.
pub(crate) fn cover(plans: &mut Plans, new: &BTreeSet<WallId>) {
    let at_edge = |wall: &&Wall| {
        let mut floors = floors_of(plans);
        new.contains(&wall.id)
            && !wall.skirt.declined
            && !is_bare(wall)
            && floors.any(|floor| at_floor(plans, floor, wall).is_some())
    };
    let own = walls_of(plans).filter(at_edge).map(|wall| wall.id);
    let own: BTreeSet<WallId> = own.collect();
    for wall in walls_mut(plans).filter(|wall| own.contains(&wall.id)) {
        wall.skirt.over_floor = true;
    }
}

/// Lets the layers outside the studs reach below the foot of their wall as its rule says: over the edge of the
/// floor on which it stands, down to the underside of the joists, where the wall below ends.
pub(crate) fn hang_skirts(plans: &mut Plans) {
    let asked = walls_of(plans).filter(|wall| wall.skirt.over_floor || wall.skirt.below != 0.0);
    let reaches = asked.map(|wall| {
        let Skirt {
            over_floor, below, ..
        } = wall.skirt;
        if !over_floor {
            return (wall.id, (below, Vec::new()));
        }
        let floors = floors_of(plans).filter_map(|floor| at_floor(plans, floor, wall));
        let floors: Vec<Found> = floors.filter(|found| found.depth > 0.0).collect();
        let depth = floors.iter().map(|found| found.depth).reduce(f64::max);
        let notches = floors.into_iter().flat_map(|found| found.notches);
        let reach = depth.map_or(0.0, |depth| depth + below);
        (wall.id, (reach, notches.collect()))
    });
    let mut reaches: BTreeMap<WallId, (f64, Vec<Notch>)> = reaches.collect();
    for wall in walls_mut(plans) {
        let own = reaches.remove(&wall.id);
        wall.notches.clear();
        if let Some((reach, notches)) = own {
            wall.outer_layers().for_each(|layer| layer.bottom = -reach);
            wall.notches = notches;
        }
    }
}

/// Floor, reason, side and wall, and which one along that wall.
type Gap = (u32, Why, Option<u32>, u32, usize);

/// The edges that stay open under the walls that are `meant`.
fn gaps(plans: &Plans, meant: impl Fn(&Wall) -> bool) -> BTreeMap<Gap, Open> {
    let mut gaps = BTreeMap::new();
    for wall in walls_of(plans).filter(|wall| !wall.skirt.declined && meant(wall)) {
        for floor in floors_of(plans) {
            let found = at_floor(plans, floor, wall).unwrap_or_default();
            for (count, own) in found.open.into_iter().enumerate() {
                let side = own.side.map(|side| side.number);
                gaps.insert((floor.number, own.why, side, wall.id.0, count), own);
            }
        }
    }
    gaps
}

/// The same edges remain visible in model.check after saving and reopening.
pub(crate) fn sloping_edges(plans: &Plans, meant: impl Fn(u32) -> bool) -> Vec<Message> {
    let mut notes = Vec::new();
    for floor in floors_of(plans).filter(|f| f.slope.is_some()) {
        let mut open = Vec::new();
        for wall in
            walls_of(plans).filter(|w| w.cross.foot.is_some() && !w.skirt.declined && meant(w.id.0))
        {
            let Some(found) = at_floor(plans, floor, wall) else {
                continue;
            };
            for gap in found.open.into_iter().filter(|gap| gap.why == Why::Sloping) {
                open.push((
                    (
                        floor.number,
                        gap.why,
                        gap.side.map(|s| s.number),
                        wall.id.0,
                        0,
                    ),
                    gap,
                ));
            }
        }
        if !open.is_empty() {
            notes.push(note(floor, Why::Sloping, &open));
        }
    }
    notes
}

/// Where the outer layers of walls that should cover the edge of a floor, or of new walls, cannot do so since this
/// change. One note for each floor and reason.
pub(crate) fn remarks(before: &Plans, after: &Plans) -> Vec<Message> {
    let old: BTreeSet<WallId> = walls_of(before).map(|wall| wall.id).collect();
    let is_meant = |wall: &Wall| wall.skirt.over_floor;
    let now = gaps(after, |wall| is_meant(wall) || !old.contains(&wall.id));
    if now.is_empty() {
        return Vec::new();
    }
    let was = gaps(before, is_meant);
    let mut notes: BTreeMap<(u32, Why), Vec<(Gap, Open)>> = BTreeMap::new();
    for (gap, open) in now.into_iter().filter(|(gap, _)| !was.contains_key(gap)) {
        notes.entry((gap.0, gap.1)).or_default().push((gap, open));
    }
    let said = notes.into_iter().filter_map(|((floor, why), gaps)| {
        let floor = floors_of(after).find(|own| own.number == floor)?;
        Some(note(floor, why, &gaps))
    });
    said.collect()
}

fn note(floor: &FloorPlan, why: Why, gaps: &[(Gap, Open)]) -> Message {
    let walls = |language: Language| {
        let mut walls: Vec<String> = Vec::new();
        for ((_, _, _, wall, _), open) in gaps {
            let mut text = match language {
                Language::English => format!("wall {wall}"),
                Language::German => format!("Wand {wall}"),
            };
            if let Some((from, to)) = open.along {
                let [from, to] = [from, to].map(|place| number(place, 0, language));
                text += &match language {
                    Language::English => format!(" from {from} to {to} from its start"),
                    Language::German => format!(" von {from} bis {to} ab ihrem Anfang"),
                };
            }
            if !walls.contains(&text) {
                walls.push(text);
            }
        }
        walls.join(", ")
    };
    let (walls_en, walls_de) = (walls(Language::English), walls(Language::German));
    let place = |language: Language, word: &str| {
        let mut sides: Vec<String> = Vec::new();
        for side in gaps.iter().filter_map(|(_, open)| open.side) {
            let mut text = format!("{word} {}", side.number);
            if why == Why::StandsOut {
                text += &format!(" ({} mm)", number(side.before, 0, language));
            }
            if !sides.contains(&text) {
                sides.push(text);
            }
        }
        let title = floor.title(language);
        if sides.is_empty() {
            title
        } else {
            format!("{title}, {}", sides.join(", "))
        }
    };
    let en = place(Language::English, "side");
    let de = place(Language::German, "Seite");
    match why {
        Why::Sloping => Message::new(
            format!(
                "{en}: the sloping floor edge stays open under {walls_en}. The facade will cover it when the floor is level again."
            ),
            format!(
                "{de}: Der schiefe Deckenrand bleibt offen unter {walls_de}. Die Fassade deckt ihn wieder ab, wenn die Decke waagerecht liegt."
            ),
        ),
        Why::StandsOut => Message::new(
            format!(
                "{en}: the edge of the floor stays open. It stands out before the studs, so the outer layers end on the floor: {walls_en}."
            ),
            format!(
                "{de}: Der Deckenrand bleibt offen. Er steht vor dem Ständerwerk vor, deshalb enden die äußeren Schichten auf der Decke: {walls_de}."
            ),
        ),
        Why::Bare => Message::new(
            format!(
                "{en}: the edge of the floor stays open. There is no layer outside of the studs: {walls_en}."
            ),
            format!(
                "{de}: Der Deckenrand bleibt offen. Außen am Ständerwerk ist keine Schicht: {walls_de}."
            ),
        ),
    }
}
