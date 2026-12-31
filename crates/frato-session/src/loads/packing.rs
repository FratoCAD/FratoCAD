//! How elements stand and lie on a lorry: plain arithmetic, without a drawing. The rules are those of
//! `docs/specs/loads.md`, simple enough to follow by reading them.
//!
//! X runs from the headboard to the rear, Y from the middle of the platform to the right in the direction of travel,
//! and Z up from the road.

use std::cmp::Ordering;

use serde::{Deserialize, Serialize};

/// How wide a vehicle and its load may be on the road, in mm.
pub(crate) const WIDEST: f64 = 2550.0;
/// How high both may be.
pub(crate) const HIGHEST: f64 = 4000.0;
/// So far something that lies may stick out over each side of the platform.
const OVER_SIDE: f64 = 50.0;
/// So much longer or wider than the layer below it a layer may be: half of it at each end.
const OVER_LAYER: f64 = 300.0;
/// What is measured from a solid is right to this.
const EPS: f64 = 0.5;

/// A kind of lorry, or a trailer.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct Vehicle {
    pub name: String,
    /// The platform.
    pub length: f64,
    pub width: f64,
    /// How high its top is over the road.
    pub height: f64,
    /// In kg.
    pub payload: f64,
}

impl Vehicle {
    /// How wide a load that lies on it may be.
    pub fn widest_lying(&self) -> f64 {
        WIDEST.min(self.width + 2.0 * OVER_SIDE)
    }

    /// How much room there is on each side of the frame.
    pub fn beside(&self, frame: f64) -> f64 {
        (WIDEST.min(self.width) - frame) / 2.0
    }

    pub fn room_above(&self) -> f64 {
        HIGHEST - self.height
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub(crate) struct Rules {
    /// The height of the battens between two layers.
    pub battens: f64,
    /// How wide the A-frame in the middle is at its foot.
    pub frame: f64,
    /// One side may be heavier than the other by this, in kg.
    pub difference: f64,
}

/// An element as it is carried.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Item {
    /// Along the platform; then the height of what stands or the width of what lies; then the thickness.
    pub size: [f64; 3],
    pub weight: f64,
    /// Where its centre of gravity is, from its end at the headboard.
    pub centre: f64,
    pub lies: bool,
    /// Elements with the same number belong to one storey, or all to the roof.
    pub storey: usize,
}

impl Item {
    fn area(&self) -> f64 {
        // Near sizes count as one, so that among them the order of putting up decides.
        (self.size[0] * self.size[1] / 2e6).round()
    }
}

/// What is on one lorry. The elements of a side are in the order in which they come off, those that lie from the
/// uppermost down. What lies is all on the first side.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Load {
    /// Its place among the kinds of vehicles.
    pub vehicle: usize,
    pub lies: bool,
    pub sides: [Vec<usize>; 2],
}

/// Where one element is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Spot {
    pub item: usize,
    /// 0 left, 1 right.
    pub side: usize,
    /// The row from the outside or the layer from the top, from 0: what comes off first.
    pub row: usize,
    /// The corner at the headboard, on the left and below.
    pub at: [f64; 3],
    /// Along X, Y and Z.
    pub size: [f64; 3],
}

/// Something that does not fit: what it is and what would be allowed.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Flaw {
    pub kind: Trouble,
    /// The element that is to blame alone.
    pub item: Option<usize>,
    pub is: f64,
    pub most: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Trouble {
    Length,
    Width,
    Height,
    Weight,
    /// Longer or wider than the layer under it.
    Overhang,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Stowed {
    pub spots: Vec<Spot>,
    pub flaws: Vec<Flaw>,
    /// With the platform.
    pub height: f64,
    pub weight: f64,
    /// Left and right.
    pub sides: [f64; 2],
    /// The centre of gravity from the headboard.
    pub centre: Option<f64>,
}

/// Elements beside each other along the platform.
struct Row<'a> {
    items: Vec<(usize, &'a Item)>,
}

impl Row<'_> {
    fn length(&self) -> f64 {
        self.items.iter().map(|(_, item)| item.size[0]).sum()
    }

    fn most(&self, way: usize) -> f64 {
        let sizes = self.items.iter().filter_map(|(_, item)| item.size.get(way));
        sizes.copied().fold(0.0, f64::max)
    }
}

/// Fills one row after the other as far as `room` goes for it, given the row before.
fn rows<'a>(
    items: impl Iterator<Item = (usize, &'a Item)>,
    room: impl Fn(Option<&Row<'a>>) -> f64,
) -> Vec<Row<'a>> {
    let mut rows: Vec<Row<'a>> = Vec::new();
    let mut left = 0.0;
    for (at, item) in items {
        match rows.last_mut() {
            Some(row) if item.size[0] <= left + EPS => row.items.push((at, item)),
            before => {
                left = room(before.as_deref());
                let items = vec![(at, item)];
                rows.push(Row { items });
            }
        }
        left -= item.size[0];
    }
    rows
}

/// Works out where everything is, and what does not fit.
pub(crate) fn stow(
    vehicle: &Vehicle,
    rules: Rules,
    lies: bool,
    sides: &[Vec<usize>; 2],
    items: &[Item],
) -> Stowed {
    let mut done = Stowed {
        height: vehicle.height,
        ..Stowed::default()
    };
    let known = |side: &[usize]| -> Vec<(usize, &Item)> {
        let own = side.iter().filter_map(|at| Some((*at, items.get(*at)?)));
        own.collect()
    };
    if lies {
        let [side, other] = sides;
        let all = known(side).into_iter().chain(known(other)).rev();
        lay(vehicle, rules, all, &mut done);
    } else {
        for (at, side) in sides.iter().enumerate() {
            stand(vehicle, rules, at, known(side).into_iter(), &mut done);
        }
    }
    let mut moment = 0.0;
    for spot in &done.spots {
        let Some(item) = items.get(spot.item) else {
            continue;
        };
        done.weight += item.weight;
        if let Some(side) = done.sides.get_mut(spot.side) {
            *side += item.weight;
        }
        moment += item.weight * (spot.at[0] + item.centre);
        if item.size[0] > vehicle.length + EPS {
            done.flaws.push(Flaw {
                kind: Trouble::Length,
                item: Some(spot.item),
                is: item.size[0],
                most: vehicle.length,
            });
        }
    }
    done.centre = (done.weight > 0.0).then(|| moment / done.weight);
    if done.weight > vehicle.payload + EPS {
        done.flaws.push(Flaw {
            kind: Trouble::Weight,
            item: None,
            is: done.weight,
            most: vehicle.payload,
        });
    }
    done
}

/// One side of the frame: rows from the outside inwards, each in the middle of the platform.
fn stand<'a>(
    vehicle: &Vehicle,
    rules: Rules,
    side: usize,
    items: impl Iterator<Item = (usize, &'a Item)>,
    done: &mut Stowed,
) {
    let rows = rows(items, |_| vehicle.length);
    let deep: f64 = rows.iter().map(|row| row.most(2)).sum();
    let room = vehicle.beside(rules.frame);
    if deep > room + EPS {
        done.flaws.push(Flaw {
            kind: Trouble::Width,
            item: None,
            is: deep,
            most: room,
        });
    }
    // The outer face of the row, from the middle of the platform.
    let mut outside = rules.frame / 2.0 + deep;
    for (at, row) in rows.iter().enumerate() {
        let inside = outside - row.most(2);
        let mut x = (vehicle.length - row.length()) / 2.0;
        for (item, own) in &row.items {
            let [long, high, thick] = own.size;
            // Everything leans against what is further inside.
            let y = if side == 0 { -inside - thick } else { inside };
            done.spots.push(Spot {
                item: *item,
                side,
                row: at,
                at: [x, y, vehicle.height],
                size: [long, thick, high],
            });
            x += long;
            done.height = done.height.max(vehicle.height + high);
            if high > vehicle.room_above() + EPS {
                done.flaws.push(Flaw {
                    kind: Trouble::Height,
                    item: Some(*item),
                    is: high,
                    most: vehicle.room_above(),
                });
            }
        }
        outside = inside;
    }
}

/// Layers from below, each in the middle of the platform and none much larger than the one it lies on.
fn lay<'a>(
    vehicle: &Vehicle,
    rules: Rules,
    from_below: impl Iterator<Item = (usize, &'a Item)>,
    done: &mut Stowed,
) {
    let on = |below: &Row<'_>| (below.length() + OVER_LAYER).min(vehicle.length);
    let layers = rows(from_below, |below| below.map_or(vehicle.length, on));
    let mut up = vehicle.height;
    let mut below: Option<&Row<'_>> = None;
    // From where to where each of the layer below reaches, and how wide it is.
    let mut under: Vec<[f64; 3]> = Vec::new();
    for (at, layer) in layers.iter().enumerate() {
        up += if at == 0 { 0.0 } else { rules.battens };
        let mut x = (vehicle.length - layer.length()) / 2.0;
        let mut own_layer = Vec::new();
        for (item, own) in &layer.items {
            let [long, wide, thick] = own.size;
            // One that is under its end only does not carry it.
            let carries = |[from, to, _]: &&[f64; 3]| to.min(x + long) - from.max(x) > OVER_LAYER;
            let carrying = under.iter().filter(carries).map(|own| own[2]);
            let narrowest = carrying.reduce(f64::min);
            own_layer.push([x, x + long, wide]);
            done.spots.push(Spot {
                item: *item,
                side: 0,
                row: layers.len() - 1 - at,
                at: [x, -wide / 2.0, up],
                size: [long, wide, thick],
            });
            x += long;
            let mut say = |kind, is: f64, most: f64| {
                if is > most + EPS {
                    done.flaws.push(Flaw {
                        kind,
                        item: Some(*item),
                        is,
                        most,
                    });
                }
            };
            say(Trouble::Width, wide, vehicle.widest_lying());
            if let Some(below) = below {
                say(Trouble::Overhang, long, below.length() + OVER_LAYER);
                let narrowest = narrowest.unwrap_or_else(|| below.most(1));
                say(Trouble::Overhang, wide, narrowest + OVER_LAYER);
            }
        }
        up += layer.most(2);
        below = Some(layer);
        under = own_layer;
    }
    done.height = up;
    if up > HIGHEST + EPS {
        done.flaws.push(Flaw {
            kind: Trouble::Height,
            item: None,
            is: up - vehicle.height,
            most: vehicle.room_above(),
        });
    }
    // From here on the uppermost comes first.
    done.spots.reverse();
}

/// Which of two that lie belongs further up if they do not fit in the order of putting up: the smaller one, of equal
/// ones the one that is put up earlier.
fn further_up(a: (usize, &Item), b: (usize, &Item)) -> Ordering {
    a.1.area().total_cmp(&b.1.area()).then(a.0.cmp(&b.0))
}

type Order = fn((usize, &Item), (usize, &Item)) -> Ordering;

/// The orders in which what lies may be stacked, the better one first.
const ORDERS: [Order; 2] = [|a, b| a.0.cmp(&b.0), further_up];

/// Where one more belongs among what lies, each with its turn, from the uppermost down: in the order of putting up, or
/// if it cannot lie there, by size.
pub(crate) fn place_lying(
    vehicle: &Vehicle,
    rules: Rules,
    side: &[(usize, Item)],
    (turn, item): (usize, Item),
) -> usize {
    let places = ORDERS.map(|order| {
        let mut own = side.iter();
        let place = own.position(|(other, own)| order((turn, &item), (*other, own)).is_lt());
        place.unwrap_or(side.len())
    });
    let is_sound = |place: &usize| {
        let mut items: Vec<Item> = side.iter().map(|own| own.1).collect();
        items.insert(*place, item);
        let all = [(0..items.len()).collect(), Vec::new()];
        let flaws = stow(vehicle, rules, true, &all, &items).flaws;
        !flaws.iter().any(|flaw| flaw.kind == Trouble::Overhang)
    };
    let [_, by_size] = places;
    places.into_iter().find(is_sound).unwrap_or(by_size)
}

/// The load with one more element, if it fits.
fn with(load: &Load, at: usize, vehicle: &Vehicle, rules: Rules, items: &[Item]) -> Option<Load> {
    let item = items.get(at).filter(|item| item.lies == load.lies)?;
    let fits = |load: &Load| {
        let stowed = stow(vehicle, rules, load.lies, &load.sides, items);
        // In one storey a strip that is left over may lie on what is put up before it, but no roof lies on a floor.
        let blocks = |under: usize| {
            let storey = |at: usize| items.get(at).map(|own| own.storey);
            under != at && storey(under) != storey(at)
        };
        stowed.flaws.is_empty() && !covered(&stowed, |own| own).into_iter().any(blocks)
    };
    if item.lies {
        return ORDERS.into_iter().find_map(|order| {
            let mut more = load.clone();
            let [side, _] = &mut more.sides;
            side.push(at);
            side.sort_by(|a, b| match (items.get(*a), items.get(*b)) {
                (Some(own), Some(other)) => order((*a, own), (*b, other)),
                _ => Ordering::Equal,
            });
            fits(&more).then_some(more)
        });
    }
    let weight = |side: &Vec<usize>| -> f64 {
        let own = side.iter().filter_map(|at| items.get(*at));
        own.map(|item| item.weight).sum()
    };
    let [left, right] = &load.sides;
    // The lighter side; of equal ones the left.
    let first = usize::from(weight(right) < weight(left));
    [first, 1 - first].into_iter().find_map(|side| {
        let mut more = load.clone();
        more.sides.get_mut(side)?.push(at);
        fits(&more).then_some(more)
    })
}

/// Puts the elements on lorries in the order in which they are given, which is that of putting them up. The first of
/// the vehicles is the usual one; another is taken only for what does not fit on it. What fits on none is alone.
pub(crate) fn propose(items: &[Item], vehicles: &[Vehicle], rules: Rules) -> Vec<Load> {
    let mut loads: Vec<Load> = Vec::new();
    let mut open: Option<usize> = None;
    for (at, item) in items.iter().enumerate() {
        let last = open.and_then(|open| loads.get_mut(open));
        if let Some(last) = last
            && let Some(vehicle) = vehicles.get(last.vehicle)
            && let Some(more) = with(last, at, vehicle, rules, items)
        {
            *last = more;
            continue;
        }
        let empty = |vehicle| Load {
            vehicle,
            lies: item.lies,
            ..Load::default()
        };
        let mut alone = vehicles.iter().enumerate();
        let alone = alone.find_map(|(kind, own)| with(&empty(kind), at, own, rules, items));
        if alone.is_some() {
            open = Some(loads.len());
        }
        loads.push(alone.unwrap_or_else(|| Load {
            sides: [vec![at], Vec::new()],
            ..empty(0)
        }));
    }
    for load in &mut loads {
        let vehicle = vehicles.get(load.vehicle).filter(|_| load.lies);
        if let Some(vehicle) = vehicle {
            in_turn(load, vehicle, rules, items);
        }
    }
    loads
}

/// Within a layer everything is free, so what is put up first comes off first, as long as each stays in its layer.
fn in_turn(load: &mut Load, vehicle: &Vehicle, rules: Rules, items: &[Item]) {
    let layers = |sides: &[Vec<usize>; 2]| -> (Vec<(usize, usize)>, usize) {
        let stowed = stow(vehicle, rules, true, sides, items);
        let spots = stowed.spots.iter();
        let mut layers: Vec<_> = spots.map(|own| (own.row, own.item)).collect();
        layers.sort_unstable();
        (layers, stowed.flaws.len())
    };
    let before = layers(&load.sides);
    let sides = [before.0.iter().map(|own| own.1).collect(), Vec::new()];
    if layers(&sides) == before {
        load.sides = sides;
    }
}

/// The elements that cannot come off when it is their turn, because another one that is put up later is on them or
/// before them.
pub(crate) fn covered(stowed: &Stowed, turn: impl Fn(usize) -> usize) -> Vec<usize> {
    let mut covered = Vec::new();
    for own in &stowed.spots {
        let mut before = stowed.spots.iter();
        let is_covered = before.any(|other| {
            let is_before = other.side == own.side && other.row < own.row;
            is_before && turn(other.item) > turn(own.item)
        });
        if is_covered {
            covered.push(own.item);
        }
    }
    covered
}

#[cfg(test)]
mod tests {
    use super::*;

    const RULES: Rules = Rules {
        battens: 80.0,
        frame: 400.0,
        difference: 1000.0,
    };

    fn trailer() -> Vehicle {
        Vehicle {
            name: "Trailer".into(),
            length: 13_600.0,
            width: 2480.0,
            height: 1200.0,
            payload: 24_000.0,
        }
    }

    fn wall(long: f64, high: f64, thick: f64, weight: f64) -> Item {
        Item {
            size: [long, high, thick],
            weight,
            centre: long / 2.0,
            lies: false,
            storey: 0,
        }
    }

    fn slab(size: [f64; 3], weight: f64, storey: usize) -> Item {
        Item {
            size,
            weight,
            centre: size[0] / 2.0,
            lies: true,
            storey,
        }
    }

    fn sides(loads: &[Load]) -> Vec<[Vec<usize>; 2]> {
        loads.iter().map(|load| load.sides.clone()).collect()
    }

    /// A small house by hand. Walls: 0 to the left (800), 1 to the right (500), 2 to the lighter right (1300) in the row
    /// of 1, because 5000 + 8000 <= 13600, 3 to the left (1300) beside 0, 4 to the left because both are equal, in
    /// a second row (13000 + 4000 > 13600), 5 to the right (1450 to 1500). The floors begin a load that lies, the later
    /// one below. The roof is smaller and would lie on them, so it begins another one, two beside each other
    /// (12000 <= 13600).
    #[test]
    fn a_house_is_packed_as_worked_out_by_hand() {
        let mut items = vec![
            wall(8000.0, 2700.0, 200.0, 800.0),
            wall(5000.0, 2700.0, 200.0, 500.0),
            wall(8000.0, 2700.0, 200.0, 800.0),
            wall(5000.0, 2700.0, 200.0, 500.0),
            wall(4000.0, 2600.0, 120.0, 200.0),
            wall(3000.0, 2600.0, 120.0, 150.0),
        ];
        items.extend([slab([9000.0, 2500.0, 300.0], 1500.0, 0); 2]);
        items.extend([slab([6000.0, 2500.0, 250.0], 600.0, 1); 4]);
        let loads = propose(&items, &[trailer()], RULES);
        let wanted = vec![
            [vec![0, 3, 4], vec![1, 2, 5]],
            [vec![6, 7], vec![]],
            [vec![8, 9, 10, 11], vec![]],
        ];
        assert_eq!(sides(&loads), wanted);

        let stowed: Vec<Stowed> = (loads.iter())
            .map(|load| stow(&trailer(), RULES, load.lies, &load.sides, &items))
            .collect();
        assert_eq!(stowed[0].sides, [1500.0, 1450.0]);
        // The rows of 13000 begin at 300, that of 4000 at 4800 and that of 3000 at 5300. The inner row is
        // from 200 to 320 off the middle, the outer one from 320 to 520.
        let at = |load: usize, item: usize| {
            let spot = stowed[load].spots.iter().find(|spot| spot.item == item);
            spot.unwrap().at
        };
        assert_eq!(at(0, 0), [300.0, -520.0, 1200.0]);
        assert_eq!(at(0, 3), [8300.0, -520.0, 1200.0]);
        assert_eq!(at(0, 4), [4800.0, -320.0, 1200.0]);
        assert_eq!(at(0, 2), [5300.0, 320.0, 1200.0]);
        assert_eq!(at(0, 5), [5300.0, 200.0, 1200.0]);
        // 1200 and the highest wall; two layers of 300 or of 250 with 80 between them.
        let heights: Vec<f64> = stowed.iter().map(|own| own.height).collect();
        assert_eq!(heights, [3900.0, 1880.0, 1780.0]);
        assert_eq!(at(1, 7)[2], 1200.0);
        assert_eq!(at(1, 6)[2], 1580.0);
        // Left 800 x 4300 + 500 x 10800 + 200 x 6800, right 500 x 2800 + 800 x 9300 + 150 x 6800, over 2950.
        let moment =
            3_440_000.0 + 5_400_000.0 + 1_360_000.0 + 1_400_000.0 + 7_440_000.0 + 1_020_000.0;
        assert!((stowed[0].centre.unwrap() - moment / 2950.0).abs() < 1e-6);
        assert!((stowed[2].centre.unwrap() - 6800.0).abs() < 1e-6);
        assert!(stowed.iter().all(|own| covered(own, |at| at).is_empty()));
    }

    /// So many equal elements go on one lorry, and which limit the next one would break.
    #[test]
    fn a_load_is_full_at_each_limit() {
        // Beside the frame there are (2480 - 400) / 2 = 1040, for two rows of 500 on each side.
        // Up to 4000 there are 2800: 4 x 600 + 3 x 80 = 2640, a fifth makes 3320.
        // The payload of 24000 takes two of 10000, and of 8000 exactly three.
        // Two of 6800 are exactly as long as the platform; 540 are thick enough for one row only.
        let cases = [
            (wall(13_000.0, 2700.0, 500.0, 100.0), 4),
            (slab([13_000.0, 2500.0, 600.0], 100.0, 0), 4),
            (wall(5000.0, 2700.0, 100.0, 10_000.0), 2),
            (wall(5000.0, 2700.0, 100.0, 8000.0), 3),
            (wall(6800.0, 2800.0, 540.0, 100.0), 4),
            (wall(6801.0, 2800.0, 540.0, 100.0), 2),
        ];
        for (item, most) in cases {
            let loads = propose(&vec![item; most + 1], &[trailer()], RULES);
            let counts: Vec<usize> = (loads.iter())
                .map(|load| load.sides.iter().map(Vec::len).sum())
                .collect();
            assert_eq!(counts, [most, 1], "{item:?}");
        }
    }

    /// 500 elements, among them thin ones, of which many go on one lorry, in well under a second, even without optimisation.
    #[test]
    fn five_hundred_elements_are_packed_at_once() {
        let slabs = (0..250).map(|at| slab([3000.0 + at as f64, 1000.0, 20.0], 20.0, 0));
        let walls = (0..250).map(|at| wall(1000.0 + at as f64, 2500.0, 100.0, 50.0));
        let items: Vec<Item> = walls.chain(slabs).collect();
        let start = std::time::Instant::now();
        let loads = propose(&items, &[trailer()], RULES);
        assert!(start.elapsed().as_secs_f64() < 1.0, "{:?}", start.elapsed());
        let mut all: Vec<usize> = sides(&loads).into_iter().flatten().flatten().collect();
        all.sort_unstable();
        assert!(all.into_iter().eq(0..500));
    }

    /// What is too large for every lorry is alone, says why, and the load before it goes on.
    #[test]
    fn what_fits_on_no_lorry_is_alone_and_the_load_stays_open() {
        let small = wall(4000.0, 2700.0, 200.0, 400.0);
        let cases = [
            (wall(13_700.0, 2700.0, 200.0, 900.0), Trouble::Length),
            (wall(4000.0, 2900.0, 200.0, 900.0), Trouble::Height),
            (wall(4000.0, 2700.0, 200.0, 25_000.0), Trouble::Weight),
            (wall(4000.0, 2700.0, 1100.0, 900.0), Trouble::Width),
            (slab([8000.0, 2600.0, 200.0], 900.0, 0), Trouble::Width),
        ];
        for (large, trouble) in cases {
            let items = [small, large, small];
            let loads = propose(&items, &[trailer()], RULES);
            let wanted = vec![[vec![0], vec![2]], [vec![1], vec![]]];
            assert_eq!(sides(&loads), wanted, "{trouble:?}");
            let load = &loads[1];
            let flaws = stow(&trailer(), RULES, load.lies, &load.sides, &items).flaws;
            let kinds: Vec<Trouble> = flaws.iter().map(|flaw| flaw.kind).collect();
            assert_eq!(kinds, [trouble]);
        }
        // The strip is smaller, but beside the floors it is as free as they are, and comes off last.
        let items = [
            slab([5000.0, 2500.0, 260.0], 370.0, 0),
            slab([5000.0, 2500.0, 260.0], 370.0, 0),
            slab([3000.0, 2300.0, 200.0], 80.0, 1),
        ];
        let loads = propose(&items, &[trailer()], RULES);
        assert_eq!(sides(&loads), [[vec![0, 1, 2], vec![]]]);
        // Two layers of two, as 15000 are longer than the platform. In the order of putting up 1875 lies on 1750 and
        // on 2500, so nothing has to go by size: that would put 1750 on top, and what is needed first below it.
        let wide = [1875.0, 1875.0, 2500.0, 1750.0];
        let items = wide.map(|wide| slab([5000.0, wide, 260.0], 400.0, 0));
        let loads = propose(&items, &[trailer()], RULES);
        assert_eq!(sides(&loads), [[vec![0, 1, 2, 3], vec![]]]);
        let stowed = stow(&trailer(), RULES, true, &loads[0].sides, &items);
        let rows: Vec<usize> = stowed.spots.iter().map(|spot| spot.row).collect();
        assert_eq!(rows, [0, 0, 1, 1]);
        // A strip that is put up last does not carry the wide ones, although a wide one lies beside it: 2500 on 600.
        let wide = [2500.0, 2500.0, 2500.0, 600.0];
        let items = wide.map(|wide| slab([5000.0, wide, 260.0], 400.0, 0));
        let loads = propose(&items, &[trailer()], RULES);
        let stowed = stow(&trailer(), RULES, true, &loads[0].sides, &items);
        assert_eq!((loads.len(), stowed.flaws), (1, Vec::new()));
        let strip = stowed.spots.iter().find(|spot| spot.item == 3);
        assert_eq!(strip.unwrap().row, 0);
        // 18.8 and 18.4 m² are as good as equal, so the first one to be put up is on top, although it is larger.
        let near = [2350.0, 2300.0].map(|wide| slab([8000.0, wide, 260.0], 500.0, 0));
        let loads = propose(&near, &[trailer()], RULES);
        assert_eq!(sides(&loads), [[vec![0, 1], vec![]]]);
        let items = [
            slab([5000.0, 2500.0, 260.0], 370.0, 0),
            slab([8000.0, 2500.0, 260.0], 600.0, 0),
        ];
        // 12.5 and 20 m²: the larger one is below, and would be there if it came first, too.
        let loads = propose(
            &[items[1], items[0]],
            &[Vehicle {
                length: 9000.0,
                ..trailer()
            }],
            RULES,
        );
        assert_eq!(sides(&loads), [[vec![1, 0], vec![]]]);
        // Another lorry that takes it is better than a special transport.
        let short = Vehicle {
            length: 7000.0,
            ..trailer()
        };
        let items = [small, wall(8000.0, 2700.0, 200.0, 800.0)];
        let loads = propose(&items, &[short, trailer()], RULES);
        assert_eq!([loads[0].vehicle, loads[1].vehicle], [0, 1]);
    }
}
