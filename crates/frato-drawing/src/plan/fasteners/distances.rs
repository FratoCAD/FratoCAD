//! How far the fasteners lie from each other and from the ends of the timbers. All values come from the
//! places where their axes meet the wood.

use std::collections::BTreeMap;

use frato_geom::{DVec2, DVec3};

use super::{FastenersMeasured, SeenFastener, Told, is_lengthwise, joint_key};
use crate::canvas::Canvas;
use crate::hidden::Viewer;
use crate::plan::block::{Block, Stretch, dimension_line, figure, segments};
use crate::plan::picture::{Placed, goes_against};
use crate::sheet::{Language, LineKind, NoRoom};
use crate::things::{Beside, Moves, Named, ThingKind, part_key};

/// Two places closer than this are one, in mm.
const SAME: f64 = 0.5;
/// Two directions are the same or square to each other within this.
const STRAIGHT: f64 = 1e-6;
/// What is seen of a timber ends at its end or at one of its corners if it is so close to it, in mm.
const RULE: f64 = 1.0;
/// A shorter piece of an edge can be there by rounding alone.
const SLIVER: f64 = 1.0;
/// From the timber to the dimension line, on the paper.
const OFFSETS: [f64; 6] = [4.0, 8.0, 12.0, 16.0, 20.0, 24.0];

/// A dimension line along a timber or across it, in the picture.
pub(crate) struct Row {
    key: String,
    part: u64,
    along: DVec2,
    /// Where something lies along it, with the piece of the key for that, in order.
    places: Vec<(f64, String)>,
    /// What it stands beside, square to it.
    sides: (f64, f64),
}

impl Row {
    /// Whether both say the same. Timbers side by side that the same fasteners join need it once.
    fn is_same(&self, other: &Self) -> bool {
        let near = |a: f64, b: f64| (a - b).abs() < SAME;
        // Of two bolts one behind the other each timber can have another one.
        let joint = |name: &str| name.split_once('.').map(|(joint, _)| joint.to_owned());
        let mut both = self.places.iter().zip(&other.places);
        self.along.distance(other.along) < STRAIGHT
            && self.places.len() == other.places.len()
            && both.all(|(a, b)| near(a.0, b.0) && joint(&a.1) == joint(&b.1))
    }
}

/// The edges of the timbers that a view shows, by the number of the part among all.
#[derive(Default)]
pub(crate) struct Edges(BTreeMap<usize, Vec<[DVec2; 2]>>);

impl Edges {
    pub(crate) fn add(&mut self, part: usize, from: DVec2, to: DVec2) {
        if from.distance(to) > SLIVER {
            self.0.entry(part).or_default().push([from, to]);
        }
    }

    /// From where to where one sees something of a part.
    fn reach(&self, part: usize, along: DVec2) -> (f64, f64) {
        let ends = self.0.get(&part).into_iter().flatten().flatten();
        ends.map(|at| at.dot(along))
            .fold((f64::MAX, f64::MIN), |(low, high), at| {
                (low.min(at), high.max(at))
            })
    }
}

/// A timber whose axis lies in the picture.
struct Lying<'a> {
    id: u64,
    placed: &'a Placed,
    along: DVec2,
    /// How far it reaches along it and across it, and how much of the length is seen.
    ends: (f64, f64),
    sides: (f64, f64),
    seen: (f64, f64),
}

fn in_world(viewer: &Viewer, way: DVec2) -> DVec3 {
    viewer.right * way.x + viewer.up * way.y
}

impl<'a> Lying<'a> {
    fn of(index: usize, placed: &'a Placed, viewer: &Viewer, edges: &Edges) -> Option<Self> {
        let id = placed.part.id;
        if id == 0 || placed.is_panel() {
            return None;
        }
        let [from, to] = placed.axis()?;
        let whole = to - from;
        if whole.dot(viewer.toward).abs() > STRAIGHT * whole.length() {
            return None;
        }
        let along = (viewer.flat(to) - viewer.flat(from)).try_normalize()?;
        // To the right, or else up.
        let is_back = along.x < -STRAIGHT || along.x.abs() <= STRAIGHT && along.y < 0.0;
        let along = if is_back { -along } else { along };
        Some(Self {
            id,
            placed,
            along,
            ends: placed.span(in_world(viewer, along)),
            sides: placed.span(in_world(viewer, along.perp())),
            seen: edges.reach(index, along),
        })
    }

    /// Whether both have the same outline, as equal timbers one behind the other.
    fn is_behind(&self, other: &Self) -> bool {
        let near = |a: (f64, f64), b: (f64, f64)| (a.0 - b.0).abs().max((a.1 - b.1).abs()) < SAME;
        self.along.distance(other.along) < STRAIGHT
            && near(self.ends, other.ends)
            && near(self.sides, other.sides)
    }

    /// Where a rule can be put at both ends: the end itself if it is seen. Else what is seen ends at a corner of the timber,
    /// such as the shoulder of a tenon, or nothing is known.
    fn stops(&self, seen: (f64, f64), viewer: &Viewer) -> [Option<f64>; 2] {
        let way = in_world(viewer, self.along);
        [(self.ends.0, seen.0), (self.ends.1, seen.1)].map(|(end, seen)| {
            if self.placed.is_bound(way, end) {
                None
            } else if (end - seen).abs() < RULE {
                Some(end)
            } else {
                self.placed.corner_near(way, seen, RULE)
            }
        })
    }

    /// Its edges, as far as the view has them.
    fn rims(&self, viewer: &Viewer) -> [Option<f64>; 2] {
        let way = in_world(viewer, self.along.perp());
        let (low, high) = self.sides;
        [low, high].map(|at| (!self.placed.is_bound(way, at)).then_some(at))
    }
}

impl SeenFastener {
    /// Where its axis meets the surface of a timber: on the side from which one looks at it, and seen from beside where it goes
    /// in. That is the place to mark.
    fn mark(&self, part: u64, viewer: &Viewer) -> Option<DVec2> {
        let own = &self.own;
        let wood = own.wood.iter().find(|wood| wood.part == part)?;
        let [head, tip] = own.ends;
        let length = head.distance(tip);
        let way = (tip - head).try_normalize()?;
        let is_through = wood.to <= length + SAME;
        let is_from_behind = way.dot(viewer.toward) > 1e-3;
        let at = if is_from_behind && is_through {
            wood.to
        } else {
            wood.from
        };
        Some(viewer.flat(head + way * at))
    }
}

/// The dimension lines that a view gets for its fasteners. `told` gets to know which of them have one.
pub(crate) fn rows<'a>(
    seen: &[SeenFastener],
    timbers: impl Iterator<Item = (usize, &'a Placed)>,
    edges: &Edges,
    viewer: &Viewer,
    measured: FastenersMeasured,
    told: &mut Told,
) -> Vec<Row> {
    if measured == FastenersMeasured::No {
        return Vec::new();
    }
    let mut by_part: BTreeMap<u64, BTreeMap<u64, Vec<&SeenFastener>>> = BTreeMap::new();
    let shafts = seen.iter().filter(|own| own.is_there() || own.is_covered());
    for own in shafts.filter(|own| !own.own.shape.is_sheet()) {
        for part in &own.own.joins {
            let joints = by_part.entry(*part).or_default();
            joints.entry(own.own.joint).or_default().push(own);
        }
    }
    let lying = timbers.filter(|(_, placed)| by_part.contains_key(&placed.part.id));
    let lying = lying.filter_map(|(index, placed)| Lying::of(index, placed, viewer, edges));
    let lying: Vec<Lying<'_>> = lying.collect();
    let names = |is_against| {
        if is_against {
            [("high", '+'), ("low", '-')]
        } else {
            [("low", '-'), ("high", '+')]
        }
    };
    let mut rows: Vec<Row> = Vec::new();
    let mut add = |row: Row| {
        if row.places.len() > 1 && !rows.iter().any(|own| own.is_same(&row)) {
            rows.push(row);
        }
    };
    for timber in &lying {
        let Some(joints) = by_part.get(&timber.id) else {
            continue;
        };
        let mut stops = timber.stops(timber.seen, viewer);
        if stops.contains(&None) {
            // Of two equal ones the front one shows where both end.
            let behind = lying.iter().filter(|own| own.is_behind(timber));
            let seen = behind.fold(timber.seen, |(low, high), own| {
                (low.min(own.seen.0), high.max(own.seen.1))
            });
            if seen.0 > seen.1 {
                continue;
            }
            stops = timber.stops(seen, viewer);
        }
        let rims = timber.rims(viewer);
        // Keys go by the timber itself, so that they stay when one looks at it from the other side.
        let frame = &timber.placed.part.frame;
        let is_against = goes_against(frame, in_world(viewer, timber.along));
        let is_across_against = goes_against(frame, in_world(viewer, timber.along.perp()));
        let mut halves: [Vec<(f64, String)>; 2] = [Vec::new(), Vec::new()];
        for (joint, all) in joints {
            let marks = all.iter().filter_map(|own| {
                let at = own.mark(timber.id, viewer)?;
                Some((*own, at))
            });
            let marks: Vec<(&SeenFastener, DVec2)> = marks.collect();
            let length = in_world(viewer, timber.along);
            let square = marks
                .iter()
                .filter(|(own, _)| !is_lengthwise(&own.own, length));
            let square: Vec<&(&SeenFastener, DVec2)> = square.collect();
            let places = square
                .iter()
                .map(|(own, at)| (at.dot(timber.along), own.is_there(), own.own.line));
            let mut places = in_order(places.collect(), measured);
            let is_high = match stops {
                [Some(low), Some(high)] => {
                    let ends = places.first().zip(places.last());
                    ends.is_some_and(|(first, last)| {
                        let more = first.0 + last.0 - low - high;
                        // In the middle it is measured from the start of the timber.
                        more > SAME || more.abs() <= SAME && is_against
                    })
                }
                [None, high] => high.is_some(),
                [_, None] => false,
            };
            if stops != [None, None] {
                for (_, name) in &mut places {
                    *name = format!("{}.{name}", joint_key(*joint));
                }
                let [below, above] = &mut halves;
                let half = if is_high { above } else { below };
                half.extend(places);
                let own = square.iter().filter(|(own, _)| own.is_there());
                told.ends
                    .extend(own.map(|(own, _)| (timber.id, own.number)));
            }
            let is_end_on = |own: &SeenFastener| own.ends[0].distance(own.ends[1]) < 1.0;
            let end_on: Vec<&(&SeenFastener, DVec2)> =
                marks.iter().filter(|(own, _)| is_end_on(own)).collect();
            let across = timber.along.perp();
            let places = end_on
                .iter()
                .map(|(own, at)| (at.dot(across), own.is_there(), own.own.line));
            let mut places = in_order(places.collect(), measured);
            if places.is_empty() || rims == [None, None] {
                continue;
            }
            let there = end_on.iter().filter(|(own, _)| own.is_there());
            let mut beside = (f64::MAX, f64::MIN);
            for (own, at) in there {
                told.edges.insert((timber.id, own.number));
                let at = at.dot(-timber.along);
                beside = (beside.0.min(at), beside.1.max(at));
            }
            for (_, name) in &mut places {
                *name = format!("{}.{name}", joint_key(*joint));
            }
            for (rim, (name, _)) in rims.into_iter().zip(names(is_across_against)) {
                places.extend(rim.map(|rim| (rim, name.to_owned())));
            }
            add(Row {
                key: format!("distances/{}/{}", part_key(timber.id), joint_key(*joint)),
                part: timber.id,
                along: across,
                places: tidy(places),
                sides: beside,
            });
        }
        let named = halves.into_iter().zip(stops).zip(names(is_against));
        for ((mut places, stop), (name, end)) in named {
            if places.is_empty() {
                continue;
            }
            places.extend(stop.map(|stop| (stop, name.to_owned())));
            add(Row {
                key: format!("distances/{}{end}", part_key(timber.id)),
                part: timber.id,
                along: timber.along,
                places: tidy(places),
                sides: timber.sides,
            });
        }
    }
    rows
}

/// Places in order, each once, with their numbers: all that are seen, or the first and the last of them. A number follows from
/// the first line of the joint that lies there, also if it is covered, and never from how many there are before it.
fn in_order(mut places: Vec<(f64, bool, u32)>, measured: FastenersMeasured) -> Vec<(f64, String)> {
    places.sort_by(|a, b| a.0.total_cmp(&b.0));
    places.dedup_by(|a, b| {
        let is_same = (a.0 - b.0).abs() < SAME;
        if is_same {
            (b.1, b.2) = (a.1 || b.1, a.2.min(b.2));
        }
        is_same
    });
    let seen = places.into_iter().filter(|(_, is_seen, _)| *is_seen);
    let seen: Vec<(f64, String)> = seen
        .map(|(at, _, line)| (at, (u64::from(line) + 1).to_string()))
        .collect();
    let last = seen.len().saturating_sub(1);
    let is_wanted = |at: usize| measured == FastenersMeasured::All || at == 0 || at == last;
    let seen = seen.into_iter().enumerate();
    let seen = seen.filter(|(at, _)| is_wanted(*at));
    seen.map(|(_, place)| place).collect()
}

fn tidy(mut places: Vec<(f64, String)>) -> Vec<(f64, String)> {
    places.sort_by(|a, b| a.0.total_cmp(&b.0));
    places.dedup_by(|a, b| (a.0 - b.0).abs() < SAME);
    places
}

/// Draws the dimension lines of a view whose lower left corner is `at`.
pub(crate) fn distances(canvas: &mut Canvas<'_>, block: &Block<'_>, at: DVec2, language: Language) {
    let mut values = Vec::new();
    for row in &block.frame.picture.distances {
        let Some((first, last)) = row.places.first().zip(row.places.last()) else {
            continue;
        };
        let across = row.along.perp();
        let spot = |along: f64, side: f64| block.place(at, row.along * along + across * side);
        let (low, high) = row.sides;
        // Beside the timber, where the line crosses the fewest others.
        let places = OFFSETS.iter().flat_map(|off| [(high, *off), (low, -off)]);
        let line = places.map(|(side, off)| {
            let ends = [first.0, last.0].map(|along| spot(along, side) + across * off);
            (cost(canvas, ends) + off.abs() * 0.4, side, off)
        });
        let Some((_, side, off)) = line.min_by(|a, b| a.0.total_cmp(&b.0)) else {
            continue;
        };
        let moves = if row.along.x.abs() < STRAIGHT {
            Moves::Right
        } else if row.along.y.abs() < STRAIGHT {
            Moves::Up
        } else {
            Moves::Freely
        };
        let mut name = Named::plain(&row.key);
        name.parts.push(row.part);
        let own = canvas.begin(ThingKind::Chain(Beside::Inside), moves, name);
        canvas.belongs_to(spot(first.0, low));
        for (along, _) in &row.places {
            let foot = spot(*along, side) + across * 0.7 * off.signum();
            let tip = spot(*along, side) + across * (off + 0.8 * off.signum());
            canvas.line_from(LineKind::Dimension, vec![foot, tip], &[None]);
        }
        let along: Vec<f64> = row.places.iter().map(|place| place.0).collect();
        let name = |at: f64| {
            let own = row.places.iter().find(|place| (place.0 - at).abs() < 1e-9);
            Named::plain(own.map_or("", |place| &place.1))
        };
        let found = segments(&along, block.frame.writer(language), block.frame.writing);
        let count = found.len();
        for (number, (from, to, full, short)) in (1..).zip(found) {
            let [a, b] = [from, to].map(|along| spot(along, side) + across * off);
            let piece = Stretch {
                from: a,
                to: b,
                goes_on: [number > 1, number < count],
            };
            dimension_line(canvas, a, b);
            let has_room =
                canvas.faces.width(&full, crate::chain::FIGURE, false) + 1.5 <= a.distance(b);
            let between = Named::between(&name(from), &name(to));
            let thing = canvas.add_in(own, ThingKind::Length, Moves::Freely, between);
            canvas.put(thing, spot(from.midpoint(to), low));
            // The sum is a value too.
            if !has_room && full != short {
                canvas.sheet.leave_out(NoRoom::Value(full.clone()));
            }
            values.push((piece, if has_room { full } else { short }, own, thing));
        }
    }
    // All lines first, so that no value ends up under one.
    for (piece, text, chain, thing) in values {
        canvas.draw_as(thing);
        figure(canvas, piece, &text, chain);
    }
    canvas.draw_as(None);
}

/// How much is in the way of a dimension line.
fn cost(canvas: &Canvas<'_>, [a, b]: [DVec2; 2]) -> f64 {
    #[expect(clippy::cast_precision_loss, reason = "a few hundred lines")]
    let mut cost = canvas.crossings(a, b) as f64;
    if canvas.hits_text(a, b) {
        cost += 10.0;
    }
    if canvas.is_over_row(a, b) {
        cost += 30.0;
    }
    if canvas.runs_along(a, b) {
        cost += 50.0;
    }
    let is_straight = (a - b).abs().min_element() < 1e-6;
    // Its values stand over it.
    let room = DVec2::new(3.0, 3.2);
    if is_straight && canvas.is_crossed(a.min(b) - DVec2::X * room.x, a.max(b) + DVec2::Y * room.y)
    {
        cost += 4.0;
    }
    cost
}
