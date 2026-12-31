//! Which bars to take and what to saw from each: the textbook problem of one-dimensional cutting stock. Counts only in
//! whole numbers; what the pieces are called and how the plan is written is the matter of `cutting.rs`.
//!
//! The least number of pieces left over comes first, then the least length of bars, then the fewest bars, then the fewest
//! different lengths. A list that is small enough, by its different lengths and not by its pieces, is solved exactly.
//! For the others each stock length alone and the most promising combinations get a plan of their own, and the best is
//! taken. How much is tried is a number of steps and not a time, so the same list gets the same plan everywhere.

use std::collections::BTreeSet;

use crate::effort::{each, spent_on};

/// Up to this many stock lengths every combination of them may be tried, beyond it each alone and all together.
const MOST_COMBINED: usize = 8;
/// So many sets of lengths are planned side by side before the steps are counted again.
const AT_ONCE: usize = 8;
/// The most rests of a list that the exact search keeps a step for, for the memory, and the most different bars it lists.
const MOST_RESTS: usize = 4_000_000;
const MOST_LISTED: usize = 20_000;
/// How bars are divided anew.
struct Anew {
    /// The most steps for a few bars, and the most pieces on them.
    steps: u64,
    pieces: u32,
    rounds: usize,
}
const FEW: Anew = Anew {
    steps: 20_000,
    pieces: 10,
    rounds: 120,
};
/// The same if pieces are left over that found no bar.
const MANY: Anew = Anew {
    steps: 6_000_000,
    pieces: 14,
    rounds: 60,
};
/// The most different pieces that are put on a bar at once.
const DEEPEST: usize = 64;
/// What it takes to find a bar for a piece in a sorted set, in steps.
const PLACED: u64 = 40;
/// A plan that is longer than the shortest by one part in so many is as good, if it has fewer bars.
const AS_SHORT: u64 = 200;

/// Pieces of one length.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Kind {
    /// The length with one saw cut.
    pub need: u64,
    pub count: u32,
}

/// Bars of one length.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stock {
    pub length: u64,
    /// What pieces and saw cuts can take of it, with the cut that the last piece does not need.
    pub room: u64,
    pub available: Option<u32>,
}

/// How many pieces of which kind.
type Pieces = Vec<(usize, u32)>;

/// One bar: the place of its length in the stock, and how many pieces of which kind.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sawn {
    pub stock: usize,
    pub pieces: Pieces,
}

/// Pieces left over, length of all bars, number of bars.
type Cost = (u64, u64, u64);

#[derive(Debug, Clone, Default)]
pub struct Plan {
    pub bars: Vec<Sawn>,
    /// How many of each kind found no bar.
    pub left: Vec<u32>,
    /// No plan is better.
    pub is_best: bool,
}

impl Plan {
    fn cost(&self, stock: &[Stock]) -> Cost {
        let left = self.left.iter().map(|count| u64::from(*count)).sum();
        (left, length_of(&self.bars, stock), self.bars.len() as u64)
    }

    fn lengths(&self) -> usize {
        let used: BTreeSet<usize> = self.bars.iter().map(|bar| bar.stock).collect();
        used.len()
    }
}

fn length_of(bars: &[Sawn], stock: &[Stock]) -> u64 {
    let lengths = bars.iter().filter_map(|bar| stock.get(bar.stock));
    lengths.map(|own| own.length).sum()
}

fn add(a: Cost, b: Cost) -> Cost {
    (a.0 + b.0, a.1 + b.1, a.2 + b.2)
}

fn is_there(stock: &Stock) -> bool {
    stock.available != Some(0)
}

/// The steps that a list by itself asks for, whatever the stock is.
pub fn asked(kinds: &[Kind]) -> u64 {
    parts_of(kinds)
}

/// A kind with n pieces has (n + 1)(n + 2) / 2 parts in all its rests together.
fn parts_of(kinds: &[Kind]) -> u64 {
    kinds.iter().fold(1, |parts: u64, kind| {
        let count = u64::from(kind.count);
        parts.saturating_mul((count + 1) * (count + 2) / 2)
    })
}

/// The plan for these kinds, the longest first. No length stands in the stock twice. Each set of lengths gets at most
/// `alone` steps, which must not depend on the stock: then no plan is worse than that with one of the lengths. What is
/// tried beyond each length alone takes from `open`.
pub fn plan(kinds: &[Kind], stock: &[Stock], alone: u64, open: &mut u64) -> Plan {
    let total: u32 = kinds.iter().map(|kind| kind.count).sum();
    let stock = with_enough(stock, total);
    let shortest = kinds.last().map_or(u64::MAX, |kind| kind.need);
    let useful = (0..stock.len()).filter(|at| {
        let own = stock.get(*at);
        own.is_some_and(|own| is_there(own) && own.room >= shortest)
    });
    let useful: Vec<usize> = useful.collect();
    if useful.is_empty() {
        return Plan {
            left: kinds.iter().map(|kind| kind.count).collect(),
            is_best: true,
            ..Plan::default()
        };
    }
    let one = |set: &Vec<usize>| alone_on(kinds, &stock, set, alone);
    if useful.len() == 1 {
        return one(&useful).0;
    }
    let sets = combinations(&useful);
    let mut spent = 0;
    let whole = exact(kinds, &stock, &useful, *open, &mut spent);
    *open = open.saturating_sub(spent);
    if let Some(best) = whole {
        return with_fewer_lengths(best, kinds, &stock, &sets, open);
    }

    // All lengths together first: what cannot be better than that need not be tried.
    let (first, spent) = one(&useful);
    *open = open.saturating_sub(spent);
    let cost = first.cost(&stock);
    let bound = |set: &&Vec<usize>| {
        cost.0 > 0 || least_length(kinds, &stock, set) <= as_short(cost.1) as f64
    };
    let others = sets.iter().filter(|set| set.len() < useful.len());
    let (single, mut several): (Vec<_>, Vec<_>) =
        others.filter(bound).partition(|set| set.len() == 1);
    let mut plans = vec![first];
    plans.extend(each(&single, &|set| one(set).0));
    // Where a simple plan is short, the careful one is likely to be so too.
    let simple = spent_on(u64::from(total), PLACED);
    if simple.saturating_mul(several.len() as u64) <= *open / 3 {
        let costs = each(&several, &|set| {
            best_fit(kinds, &stock, &by_length(&stock, set)).cost(&stock)
        });
        *open = open.saturating_sub(simple * several.len() as u64);
        let mut ranked: Vec<(Cost, &Vec<usize>)> = costs.into_iter().zip(several).collect();
        ranked.sort_by_key(|(cost, _)| *cost);
        several = ranked.into_iter().map(|(_, set)| set).collect();
    }
    for some in several.chunks(AT_ONCE) {
        if *open == 0 {
            break;
        }
        for (plan, spent) in each(some, &|set| one(set)) {
            *open = open.saturating_sub(spent);
            plans.push(plan);
        }
    }
    let mut best = chosen(plans, &stock);
    if best.left.iter().any(|count| *count > 0) {
        // Timber runs short: what steps are left go into a place for the last pieces.
        let mut spent = 0;
        let set = by_length(&stock, &useful);
        divide_anew(&mut best, kinds, &stock, &set, MANY, *open, &mut spent);
        *open = open.saturating_sub(spent);
    }
    best.is_best = false;
    best
}

/// The plan with one set of lengths and the steps that it took. What is too long for them has no part in it: else a list
/// would be harder for a length among others than for the same length alone.
fn alone_on(kinds: &[Kind], stock: &[Stock], set: &[usize], most: u64) -> (Plan, u64) {
    let rooms = set.iter().filter_map(|at| stock.get(*at));
    let longest = rooms.map(|own| own.room).max().unwrap_or(0);
    let (too_long, kinds) = kinds.split_at(kinds.partition_point(|kind| kind.need > longest));
    let total: u32 = kinds.iter().map(|kind| kind.count).sum();
    let stock = with_enough(stock, total);
    let mut spent = 0;
    let exact = exact(kinds, &stock, set, most, &mut spent);
    let mut plan = exact.unwrap_or_else(|| near(kinds, &stock, set, most, &mut spent));
    let places = plan.bars.iter_mut().flat_map(|bar| &mut bar.pieces);
    places.for_each(|(kind, _)| *kind += too_long.len());
    let left = too_long.iter().map(|kind| kind.count);
    plan.left = left.chain(plan.left).collect();
    (plan, spent)
}

/// As many bars as pieces are as good as any number.
fn with_enough(stock: &[Stock], pieces: u32) -> Vec<Stock> {
    let own = stock.iter().map(|own| Stock {
        available: own.available.filter(|count| *count < pieces),
        ..*own
    });
    own.collect()
}

/// What still counts as short beside this length.
fn as_short(length: u64) -> u64 {
    length + length / AS_SHORT
}

/// Of the plans that are about as short as the shortest the one with the fewest bars.
fn chosen(plans: Vec<Plan>, stock: &[Stock]) -> Plan {
    let least = plans.iter().map(|plan| plan.cost(stock)).min();
    let (left, length, _) = least.unwrap_or_default();
    let short = plans.into_iter().filter(|plan| {
        let cost = plan.cost(stock);
        cost.0 == left && cost.1 <= as_short(length)
    });
    let best = short.min_by_key(|plan| {
        let (_, length, bars) = plan.cost(stock);
        (bars, length, plan.lengths())
    });
    best.unwrap_or_default()
}

/// The best plan, or one of the same cost with fewer different lengths, as far as the steps reach.
fn with_fewer_lengths(
    best: Plan,
    kinds: &[Kind],
    stock: &[Stock],
    sets: &[Vec<usize>],
    open: &mut u64,
) -> Plan {
    let cost = best.cost(stock);
    let can_cost_the_same = |set: &&Vec<usize>| {
        let own: Vec<Stock> = set
            .iter()
            .filter_map(|at| stock.get(*at).copied())
            .collect();
        set.len() < best.lengths() && can_buy(&own, cost.1, cost.2)
    };
    let sets: Vec<&Vec<usize>> = sets.iter().filter(can_cost_the_same).collect();
    for some in sets.chunks(AT_ONCE) {
        let most = *open / some.len().max(1) as u64;
        let plans = each(some, &|set| {
            let mut spent = 0;
            (exact(kinds, stock, set, most, &mut spent), spent)
        });
        let mut same = None;
        for (plan, spent) in plans {
            *open = open.saturating_sub(spent);
            let plan = plan.filter(|plan| plan.cost(stock) == cost);
            same = same.or(plan);
        }
        if let Some(same) = same {
            return same;
        }
    }
    best
}

/// Whether so many bars of these lengths can have this length together. For many bars of many lengths it is not reckoned.
fn can_buy(stock: &[Stock], length: u64, bars: u64) -> bool {
    let Some((own, rest)) = stock.split_first() else {
        return length == 0 && bars == 0;
    };
    let most = own
        .available
        .map_or(bars, |count| bars.min(u64::from(count)));
    if rest.is_empty() {
        return bars <= most && bars * own.length == length;
    }
    if bars.saturating_pow(rest.len() as u32) > 10_000 {
        return true;
    }
    (0..=most).any(|count| {
        let left = length.checked_sub(count * own.length);
        left.is_some_and(|left| can_buy(rest, left, bars - count))
    })
}

fn by_length(stock: &[Stock], set: &[usize]) -> Vec<usize> {
    let mut set = set.to_vec();
    set.sort_by_key(|at| stock.get(*at).map(|own| own.length));
    set
}

/// The combinations of stock lengths that get a plan of their own, the smallest first.
fn combinations(useful: &[usize]) -> Vec<Vec<usize>> {
    if useful.len() > MOST_COMBINED {
        let alone = useful.iter().map(|own| vec![*own]);
        return alone.chain([useful.to_vec()]).collect();
    }
    let sets = (1..1usize << useful.len()).map(|mask| {
        let own = useful.iter().enumerate();
        let own = own.filter(|(at, _)| mask >> at & 1 == 1);
        own.map(|(_, stock)| *stock).collect::<Vec<_>>()
    });
    let mut sets: Vec<Vec<usize>> = sets.collect();
    sets.sort_by_key(Vec::len);
    sets
}

/// No plan with all pieces is shorter than this, a little less for what rounding does.
fn least_length(kinds: &[Kind], stock: &[Stock], set: &[usize]) -> f64 {
    let need: f64 = kinds
        .iter()
        .map(|kind| kind.need as f64 * f64::from(kind.count))
        .sum();
    let own = set.iter().filter_map(|at| stock.get(*at));
    let least = own.map(|own| own.length as f64 / own.room.max(1) as f64);
    need * least.fold(f64::INFINITY, f64::min) * (1.0 - 1e-9)
}

/// What can lie on a bar.
struct Step {
    uses: Pieces,
    /// What the bar must hold.
    used: u64,
    /// By how much the number of the rest falls.
    down: usize,
}

/// Where a step leads.
#[derive(Clone, Copy)]
struct Fall {
    cost: Cost,
    /// By how much the number of the rest falls. Its digits are the pieces.
    down: usize,
    stock: Option<usize>,
}

impl Fall {
    const NONE: Self = Self {
        cost: (0, 0, 0),
        down: 0,
        stock: None,
    };
    const WORST: Self = Self {
        cost: (u64::MAX, 0, 0),
        ..Self::NONE
    };
}

/// A stock length and its place in the stock.
type Length = (usize, Stock);

/// The shortest of these lengths, sorted, that holds so much.
fn holding(stock: &[Length], used: u64) -> Option<Fall> {
    let (at, own) = stock.iter().find(|(_, own)| own.room >= used)?;
    Some(Fall {
        cost: (0, own.length, 1),
        down: 0,
        stock: Some(*at),
    })
}

/// Lists all bars with pieces of these kinds.
struct Steps<'a> {
    kinds: &'a [Kind],
    strides: &'a [usize],
    longest: u64,
    found: Vec<Step>,
}

impl Steps<'_> {
    /// Adds the bars with these pieces and more of the kinds from `next` on. False if there are too many.
    fn collect(&mut self, next: usize, used: u64, down: usize, pieces: &mut Pieces) -> bool {
        if !pieces.is_empty() {
            if self.found.len() >= MOST_LISTED {
                return false;
            }
            self.found.push(Step {
                uses: pieces.clone(),
                used,
                down,
            });
        }
        for at in next..self.kinds.len() {
            let (Some(kind), Some(stride)) = (self.kinds.get(at), self.strides.get(at)) else {
                break;
            };
            let room = self.longest.saturating_sub(used) / kind.need.max(1);
            for count in 1..=room.min(u64::from(kind.count)) as u32 {
                pieces.push((at, count));
                let used = used + kind.need * u64::from(count);
                let is_fine = self.collect(at + 1, used, down + stride * count as usize, pieces);
                pieces.pop();
                if !is_fine {
                    return false;
                }
            }
        }
        true
    }
}

/// Every bar with pieces of the list that the longest of these lengths holds. None if they are too many.
fn listed(
    kinds: &[Kind],
    strides: &[usize],
    stock: &[Length],
    spent: &mut u64,
) -> Option<Vec<Step>> {
    let mut steps = Steps {
        kinds,
        strides,
        longest: stock.last().map_or(0, |(_, own)| own.room),
        found: Vec::new(),
    };
    let is_all = steps.collect(0, 0, 0, &mut Vec::new());
    *spent += spent_on(steps.found.len() as u64, PLACED);
    is_all.then_some(steps.found)
}

/// Looks for the best step from one rest among all its parts.
struct Parts<'a> {
    kinds: &'a [Kind],
    strides: &'a [usize],
    /// By length.
    stock: &'a [Length],
    longest: u64,
    /// The least cost of the rests, at least of those that are smaller.
    known: &'a [Cost],
    rest: usize,
    digits: &'a [u32],
    best: Fall,
    looked: u64,
}

impl Parts<'_> {
    fn offer(&mut self, to: Fall) {
        let before = self.rest.checked_sub(to.down);
        if let Some(before) = before.and_then(|before| self.known.get(before)) {
            let cost = add(*before, to.cost);
            if cost < self.best.cost {
                self.best = Fall { cost, ..to };
            }
        }
    }

    /// The bars with the pieces taken so far, and with more of the kinds from `next` on.
    fn look(&mut self, next: usize, used: u64, down: usize) {
        self.looked += 1;
        if let Some(to) = holding(self.stock, used).filter(|_| down > 0) {
            self.offer(Fall { down, ..to });
        }
        for at in next..self.kinds.len() {
            let own = (
                self.kinds.get(at),
                self.digits.get(at),
                self.strides.get(at),
            );
            let (Some(kind), Some(left), Some(stride)) = own else {
                return;
            };
            let (mut used, mut down) = (used, down);
            for _ in 0..*left {
                used += kind.need;
                down += stride;
                if used > self.longest {
                    break;
                }
                self.look(at + 1, used, down);
            }
        }
    }

    /// The same with the bars of a list.
    fn try_all<'b>(&mut self, bars: impl Iterator<Item = &'b Step>) {
        for step in bars {
            self.looked += 1;
            let is_there = |(kind, count): &(usize, u32)| {
                self.digits.get(*kind).is_some_and(|own| own >= count)
            };
            if step.down > self.rest || !step.uses.iter().all(is_there) {
                continue;
            }
            if let Some(to) = holding(self.stock, step.used) {
                let down = step.down;
                self.offer(Fall { down, ..to });
            }
        }
    }
}

/// The best plan with these lengths, if it takes no more steps than this. First every rest of the list that there can be
/// gets its best plan with the lengths that never run out, from the smallest on; there the longest piece is always sawn
/// next, for the order of the bars does not matter. Then one bar after the other of those that are numbered is offered to
/// every rest. So their numbers add to the steps and do not multiply them.
fn exact(
    kinds: &[Kind],
    stock: &[Stock],
    set: &[usize],
    most: u64,
    spent: &mut u64,
) -> Option<Plan> {
    let own = by_length(stock, set).into_iter();
    let own = own.filter_map(|at| Some((at, *stock.get(at)?)));
    let (endless, numbered): (Vec<Length>, Vec<Length>) =
        own.partition(|(_, own)| own.available.is_none());
    // A rest is a number whose digits are the pieces of each kind that are left.
    let mut strides = vec![1usize; kinds.len()];
    let mut rests = 1usize;
    for (stride, kind) in strides.iter_mut().zip(kinds).rev() {
        *stride = rests;
        rests = rests
            .checked_mul(kind.count as usize + 1)
            .filter(|own| *own <= MOST_RESTS)?;
    }
    let layers = numbered.iter().filter_map(|(_, own)| own.available);
    let layers: u64 = layers.map(u64::from).sum();
    // Either every bar is listed once and tried on each rest, or each rest is looked through for its own parts.
    let parts = parts_of(kinds);
    let work = |list: &Option<Vec<Step>>| {
        let list = list.as_ref().map(|list| list.len() as u64 + 1);
        let list = list.map(|len| len.saturating_mul(rests as u64));
        let is_listed = list.is_some_and(|list| list < parts);
        (is_listed, list.unwrap_or(u64::MAX).min(parts))
    };
    let kept = (rests as u64).saturating_mul(layers + 1);
    if kept > most.min(MOST_RESTS as u64) {
        return None;
    }
    let bars = listed(kinds, &strides, &endless, spent);
    let (is_listed, first) = work(&bars);
    let numbered_bars = if layers > 0 {
        listed(kinds, &strides, &numbered, spent)
    } else {
        None
    };
    let (are_listed, other) = work(&numbered_bars);
    if first.saturating_add(other.saturating_mul(layers)) > most {
        return None;
    }
    let bars = bars.filter(|_| is_listed);
    let numbered_bars = numbered_bars.filter(|_| are_listed);

    let longest = endless.last().map_or(0, |(_, own)| own.room);
    let mut costs: Vec<Cost> = vec![(0, 0, 0)];
    // The last step to the best plan of each rest with the endless lengths.
    let mut falls: Vec<Fall> = vec![Fall::NONE];
    let mut by_first: Vec<Vec<&Step>> = kinds.iter().map(|_| Vec::new()).collect();
    for step in bars.iter().flatten() {
        let first = step.uses.first().map(|(kind, _)| *kind);
        if let Some(own) = first.and_then(|kind| by_first.get_mut(kind)) {
            own.push(step);
        }
    }
    let mut digits = vec![0u32; kinds.len()];
    for rest in 1..rests {
        count_up(&mut digits, kinds);
        let first = digits.iter().position(|own| *own > 0)?;
        let (kind, stride) = (kinds.get(first)?, *strides.get(first)?);
        let mut parts = Parts {
            kinds,
            strides: &strides,
            stock: &endless,
            longest,
            known: &costs,
            rest,
            digits: &digits,
            best: Fall::WORST,
            looked: 1,
        };
        if bars.is_some() {
            parts.try_all(by_first.get(first)?.iter().copied());
        } else {
            for count in 1..=*digits.get(first)? {
                let used = kind.need * u64::from(count);
                if used <= longest {
                    parts.look(first + 1, used, stride * count as usize);
                }
            }
        }
        if kind.need > longest {
            parts.offer(Fall {
                cost: (1, 0, 0),
                down: stride,
                stock: None,
            });
        }
        let (best, looked) = (parts.best, parts.looked);
        *spent += looked;
        costs.push(best.cost);
        falls.push(best);
    }
    // And for each numbered bar, what each rest saws from it: by how much it falls.
    let mut sawn: Vec<(usize, Vec<u32>)> = Vec::new();
    for (at, own) in &numbered {
        for _ in 0..own.available.unwrap_or(0) {
            let mut better = costs.clone();
            let mut taken = vec![0u32; rests];
            let mut is_better = false;
            let mut digits = vec![0u32; kinds.len()];
            for rest in 1..rests {
                count_up(&mut digits, kinds);
                let mut parts = Parts {
                    kinds,
                    strides: &strides,
                    stock: &[(*at, *own)],
                    longest: own.room,
                    known: &costs,
                    rest,
                    digits: &digits,
                    best: Fall {
                        cost: *costs.get(rest)?,
                        ..Fall::NONE
                    },
                    looked: 0,
                };
                if let Some(bars) = &numbered_bars {
                    parts.try_all(bars.iter());
                } else {
                    parts.look(0, 0, 0);
                }
                let (best, looked) = (parts.best, parts.looked);
                *spent += looked;
                if best.down > 0 {
                    is_better = true;
                    *better.get_mut(rest)? = best.cost;
                    *taken.get_mut(rest)? = u32::try_from(best.down).ok()?;
                }
            }
            if !is_better {
                // One more of them would not help either.
                break;
            }
            costs = better;
            sawn.push((*at, taken));
        }
    }

    let mut plan = Plan {
        bars: Vec::new(),
        left: vec![0; kinds.len()],
        is_best: true,
    };
    let mut rest = rests - 1;
    let pieces_of = |down: usize| -> Pieces {
        let own = strides.iter().zip(kinds).enumerate();
        let own = own
            .map(|(at, (stride, kind))| (at, (down / stride % (kind.count as usize + 1)) as u32));
        own.filter(|(_, count)| *count > 0).collect()
    };
    for (stock, downs) in sawn.into_iter().rev() {
        let down = *downs.get(rest)? as usize;
        if down > 0 {
            let pieces = pieces_of(down);
            plan.bars.push(Sawn { stock, pieces });
            rest = rest.checked_sub(down)?;
        }
    }
    while rest > 0 {
        let to = *falls.get(rest)?;
        let pieces = pieces_of(to.down);
        match to.stock {
            Some(stock) => plan.bars.push(Sawn { stock, pieces }),
            None => {
                for (kind, count) in pieces {
                    *plan.left.get_mut(kind)? += count;
                }
            }
        }
        rest = rest.checked_sub(to.down).filter(|_| to.down > 0)?;
    }
    Some(plan)
}

/// The next rest.
fn count_up(digits: &mut [u32], kinds: &[Kind]) {
    for (digit, kind) in digits.iter_mut().zip(kinds).rev() {
        *digit += 1;
        if *digit <= kind.count {
            break;
        }
        *digit = 0;
    }
}

/// A good plan with these lengths for a list that is too large for the exact search. The steps end the search for a better
/// one, a plan there is always.
fn near(kinds: &[Kind], stock: &[Stock], set: &[usize], most: u64, spent: &mut u64) -> Plan {
    let set = by_length(stock, set);
    let total: u32 = kinds.iter().map(|kind| kind.count).sum();
    *spent += spent_on(u64::from(total), PLACED);
    let one = best_fit(kinds, stock, &set);
    let other = filled(kinds, stock, &set, most / 4, spent);
    let mut plan = if other.cost(stock) < one.cost(stock) {
        other
    } else {
        one
    };
    if plan.left.iter().any(|count| *count > 0) {
        *spent += spent_on(u64::from(total), PLACED * 8);
        let short = shortest_first(kinds, stock, &set, total);
        if short.cost(stock) < plan.cost(stock) {
            plan = short;
        }
    }
    divide_anew(&mut plan, kinds, stock, &set, FEW, most, spent);
    plan
}

/// Where there are too few bars, the most pieces find a place if the longest are left over: as few of them as it takes for
/// the others to fit.
fn shortest_first(kinds: &[Kind], stock: &[Stock], set: &[usize], total: u32) -> Plan {
    let without = |mut longest: u32| {
        let own = kinds.iter().map(|kind| {
            let out = kind.count.min(longest);
            longest -= out;
            let count = kind.count - out;
            Kind { count, ..*kind }
        });
        let own: Vec<Kind> = own.collect();
        let mut plan = best_fit(&own, stock, set);
        let is_all = plan.left.iter().all(|count| *count == 0);
        for (left, (all, own)) in plan.left.iter_mut().zip(kinds.iter().zip(&own)) {
            *left += all.count - own.count;
        }
        (plan, is_all)
    };
    let (mut from, mut to) = (0, total);
    while from < to {
        let middle = from + (to - from) / 2;
        if without(middle).1 {
            to = middle;
        } else {
            from = middle + 1;
        }
    }
    without(to).0
}

fn take_one(available: &mut [Option<u32>], at: usize) {
    if let Some(Some(count)) = available.get_mut(at) {
        *count = count.saturating_sub(1);
    }
}

fn give_back(available: &mut [Option<u32>], at: usize) {
    if let Some(Some(count)) = available.get_mut(at) {
        *count += 1;
    }
}

/// The longest piece first, each on the bar with the least room that still holds it, else on a new one of the longest
/// there are. In the end each bar becomes the shortest that holds its pieces.
fn best_fit(kinds: &[Kind], stock: &[Stock], set: &[usize]) -> Plan {
    let mut available: Vec<Option<u32>> = stock.iter().map(|own| own.available).collect();
    let mut plan = Plan::default();
    let mut used: Vec<u64> = Vec::new();
    let mut rooms: BTreeSet<(u64, usize)> = BTreeSet::new();
    let has = |available: &[Option<u32>], at: usize| available.get(at) != Some(&Some(0));
    for (at, kind) in kinds.iter().enumerate() {
        let mut left = 0;
        for _ in 0..kind.count {
            let open = rooms.range((kind.need, 0)..).next().copied();
            let (room, bar) = match open {
                Some(place) => {
                    rooms.remove(&place);
                    place
                }
                None => {
                    let fits = |own: &usize| {
                        has(&available, *own)
                            && stock.get(*own).is_some_and(|own| own.room >= kind.need)
                    };
                    let Some(own) = set.iter().rev().copied().find(fits) else {
                        left += 1;
                        continue;
                    };
                    take_one(&mut available, own);
                    plan.bars.push(Sawn {
                        stock: own,
                        pieces: Vec::new(),
                    });
                    used.push(0);
                    let room = stock.get(own).map_or(0, |own| own.room);
                    (room, plan.bars.len() - 1)
                }
            };
            if let (Some(sawn), Some(used)) = (plan.bars.get_mut(bar), used.get_mut(bar)) {
                *used += kind.need;
                match sawn.pieces.last_mut() {
                    Some((own, count)) if *own == at => *count += 1,
                    _ => sawn.pieces.push((at, 1)),
                }
            }
            rooms.insert((room.saturating_sub(kind.need), bar));
        }
        plan.left.push(left);
    }
    let mut order: Vec<(u64, usize)> = used.into_iter().zip(0..).collect();
    order.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    for (used, bar) in order {
        let Some(sawn) = plan.bars.get_mut(bar) else {
            continue;
        };
        let holds = |own: &&usize| {
            (**own == sawn.stock || has(&available, **own))
                && stock.get(**own).is_some_and(|own| own.room >= used)
        };
        if let Some(own) = set.iter().find(holds).filter(|own| **own != sawn.stock) {
            give_back(&mut available, sawn.stock);
            take_one(&mut available, *own);
            sawn.stock = *own;
        }
    }
    plan
}

/// Looks for the pieces that fill a bar best.
struct Filling<'a> {
    kinds: &'a [Kind],
    left: &'a [u32],
    pieces: Pieces,
    best: (u64, Pieces),
    room: u64,
    steps: usize,
}

impl Filling<'_> {
    fn look(&mut self, next: usize, used: u64) {
        if used > self.best.0 {
            self.best = (used, self.pieces.clone());
        }
        if self.pieces.len() >= DEEPEST {
            return;
        }
        let open = self.room.saturating_sub(used);
        let rest = self.kinds.get(next..).unwrap_or_default();
        // Sorted by length: what is too long stands in front.
        let from = next + rest.partition_point(|kind| kind.need > open);
        for at in from..self.kinds.len() {
            if self.steps == 0 || self.best.0 == self.room {
                return;
            }
            self.steps -= 1;
            let (Some(kind), Some(left)) = (self.kinds.get(at), self.left.get(at)) else {
                return;
            };
            let most = (open / kind.need.max(1)).min(u64::from(*left)) as u32;
            for count in (1..=most).rev() {
                if self.steps == 0 {
                    return;
                }
                self.pieces.push((at, count));
                self.look(at + 1, used + kind.need * u64::from(count));
                self.pieces.pop();
            }
        }
    }
}

/// One bar after the other, each with the longest piece that is left and what fills it best, and of the length that has the
/// least waste with it.
fn filled(kinds: &[Kind], stock: &[Stock], set: &[usize], most: u64, spent: &mut u64) -> Plan {
    let mut available: Vec<Option<u32>> = stock.iter().map(|own| own.available).collect();
    let mut left: Vec<u32> = kinds.iter().map(|kind| kind.count).collect();
    let total: usize = left.iter().map(|count| *count as usize).sum();
    let steps = (most.min(200_000) as usize / total.max(1)).clamp(20, 400);
    let mut plan = Plan {
        left: vec![0; kinds.len()],
        ..Plan::default()
    };
    for (first, kind) in kinds.iter().enumerate() {
        while let Some(count) = left.get(first).copied().filter(|count| *count > 0) {
            // Length, used, place in the stock, pieces.
            let mut best: Option<(u64, u64, usize, Pieces)> = None;
            for at in set.iter().rev() {
                let Some(own) = stock.get(*at).filter(|own| own.room >= kind.need) else {
                    continue;
                };
                if available.get(*at) == Some(&Some(0)) {
                    continue;
                }
                let mut look = Filling {
                    kinds,
                    left: &left,
                    pieces: Vec::new(),
                    best: (0, Vec::new()),
                    room: own.room,
                    steps,
                };
                let most = (own.room / kind.need.max(1)).min(u64::from(count)) as u32;
                for count in (1..=most).rev() {
                    look.pieces.push((first, count));
                    look.look(first + 1, kind.need * u64::from(count));
                    look.pieces.pop();
                }
                *spent += (steps - look.steps) as u64;
                let (used, pieces) = look.best;
                let is_better = best.as_ref().is_none_or(|(length, by, ..)| {
                    u128::from(own.length) * u128::from(*by)
                        < u128::from(*length) * u128::from(used)
                });
                if is_better {
                    best = Some((own.length, used, *at, pieces));
                }
            }
            let Some((_, _, at, pieces)) = best else {
                // No bar is left that holds this kind.
                if let (Some(rest), Some(none)) = (left.get_mut(first), plan.left.get_mut(first)) {
                    *none = std::mem::take(rest);
                }
                break;
            };
            let times = pieces.iter().filter_map(|(kind, count)| {
                let left = left.get(*kind)?;
                Some(left / (*count).max(1))
            });
            let bars = available.get(at).copied().flatten().unwrap_or(u32::MAX);
            for _ in 0..times.min().unwrap_or(1).min(bars).max(1) {
                take_one(&mut available, at);
                for (kind, count) in &pieces {
                    if let Some(left) = left.get_mut(*kind) {
                        *left = left.saturating_sub(*count);
                    }
                }
                plan.bars.push(Sawn {
                    stock: at,
                    pieces: pieces.clone(),
                });
            }
        }
    }
    plan
}

/// Takes a few bars again and again, one of them with much waste, and divides their pieces in the best way. The choice looks
/// like chance and is the same every time.
fn divide_anew(
    plan: &mut Plan,
    kinds: &[Kind],
    stock: &[Stock],
    set: &[usize],
    how: Anew,
    most: u64,
    spent: &mut u64,
) {
    let mut seed = 1u64;
    let mut any = move |below: usize| {
        seed = seed
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (seed >> 33) as usize % below.max(1)
    };
    let mut available: Vec<Option<u32>> = stock.iter().map(|own| own.available).collect();
    for bar in &plan.bars {
        take_one(&mut available, bar.stock);
    }
    let waste = |bar: &Sawn| {
        let used = bar.pieces.iter().filter_map(|(kind, count)| {
            let kind = kinds.get(*kind)?;
            Some(kind.need * u64::from(*count))
        });
        let length = stock.get(bar.stock).map_or(0, |own| own.length);
        length.saturating_sub(used.sum())
    };
    let pieces_of = |bar: &Sawn| bar.pieces.iter().map(|(_, count)| count).sum::<u32>();
    let mut most_pieces = how.pieces;
    for _ in 0..how.rounds {
        if plan.bars.is_empty() || *spent >= most {
            return;
        }
        let some = (0..8).map(|_| any(plan.bars.len()));
        let worst = some.max_by_key(|at| plan.bars.get(*at).map(waste));
        let mut chosen: BTreeSet<usize> = BTreeSet::new();
        let mut pieces = 0;
        for at in worst
            .into_iter()
            .chain((0..8).map(|_| any(plan.bars.len())))
        {
            let count = plan.bars.get(at).map_or(0, pieces_of);
            if pieces + count <= most_pieces && chosen.insert(at) {
                pieces += count;
            }
        }
        let mut counts = vec![0u32; kinds.len()];
        let mut old = Vec::new();
        let mut has = available.clone();
        for at in &chosen {
            let Some(bar) = plan.bars.get(*at) else {
                continue;
            };
            give_back(&mut has, bar.stock);
            for (kind, count) in &bar.pieces {
                if let Some(own) = counts.get_mut(*kind) {
                    *own += count;
                }
            }
            old.push(bar.clone());
        }
        // One piece that found no bar gets another chance.
        let over = plan.left.iter().enumerate();
        let over: Vec<usize> = over
            .filter(|(_, count)| **count > 0)
            .map(|(kind, _)| kind)
            .collect();
        let over = over.get(any(over.len())).copied();
        if let Some(own) = over.and_then(|kind| counts.get_mut(kind)) {
            *own += 1;
        }
        let few = counts.iter().zip(kinds).enumerate();
        let few = few.filter(|(_, (count, _))| **count > 0);
        let (places, few): (Vec<usize>, Vec<Kind>) = few
            .map(|(at, (count, kind))| {
                let kind = Kind {
                    count: *count,
                    ..*kind
                };
                (at, kind)
            })
            .unzip();
        let total: u32 = few.iter().map(|kind| kind.count).sum();
        let open: Vec<Stock> = (stock.iter().zip(&has))
            .map(|(own, has)| Stock {
                available: *has,
                ..*own
            })
            .collect();
        let open = with_enough(&open, total);
        let old_cost = (
            u64::from(over.is_some()),
            length_of(&old, stock),
            old.len() as u64,
        );
        let Some(new) = exact(&few, &open, set, how.steps, spent) else {
            // Fewer pieces the next time.
            most_pieces = (most_pieces - 1).max(4);
            continue;
        };
        // A plan that is as good, but another one, leads on.
        if new.cost(stock) > old_cost {
            continue;
        }
        for at in chosen.iter().rev() {
            plan.bars.swap_remove(*at);
        }
        available = has;
        for bar in new.bars {
            take_one(&mut available, bar.stock);
            let pieces = bar.pieces.iter();
            let pieces = pieces.filter_map(|(kind, count)| Some((*places.get(*kind)?, *count)));
            plan.bars.push(Sawn {
                stock: bar.stock,
                pieces: pieces.collect(),
            });
        }
        if let Some(own) = over.and_then(|kind| plan.left.get_mut(kind)) {
            *own -= 1;
        }
        for (kind, count) in places.iter().zip(new.left) {
            if let Some(own) = plan.left.get_mut(*kind) {
                *own += count;
            }
        }
    }
}
