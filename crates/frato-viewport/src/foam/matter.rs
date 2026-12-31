//! The lumps the foam is made of. Each one swells for some seconds, pushes others away, stays on its side of the
//! boards and then sits still for good. Time goes on in even steps, so the foam is the same at any frame rate.

use frato_geom::DVec3;

use super::walls::Wall;

/// One step of time, in seconds.
pub(super) const STEP: f64 = 1.0 / 60.0;
/// Rounds in which lumps give way within a step.
const ROUNDS: usize = 3;
/// How far two lumps want to be from each other, as a share of both radii.
const APART: f64 = 0.74;
/// How far a lump wants to be from a board, as a share of its radius, and what it never falls below. The visible
/// foam reaches farther and so lies flat on the board, and lumps can be pressed into a joint.
const STAND: f64 = 0.62;
const LEAST: f64 = 0.08;
/// The volume grows by this, a little different for each lump.
pub(super) const GROWTH: f64 = 2.5;
/// A lump leaves the tube within this time, in seconds.
const OUT: f64 = 0.14;

/// Grid of the surface and of the search for neighbours: a power of two in millimetres.
pub(super) type Size = i32;

#[derive(Debug, Clone)]
pub(super) struct Lump {
    pub at: DVec3,
    /// Of the visible foam around a lump that stands alone.
    pub radius: f64,
    /// Fresh from the tube.
    fresh: f64,
    /// Final volume in fresh ones.
    grows: f64,
    /// Seconds until it is calm.
    lasts: f64,
    age: f64,
    pub size: Size,
    /// Faces it may come to.
    pub walls: Vec<Wall>,
    walls_from: DVec3,
    pub on_ground: bool,
    /// Which way it goes if another one sits in the same place.
    whim: DVec3,
    pub is_hard: bool,
}

fn smooth(share: f64) -> f64 {
    let t = share.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// A number from 0 to 1 that belongs to a count, always the same.
pub(super) fn chance(count: u64, which: u64) -> f64 {
    let mut h = (count.wrapping_mul(8) + which).wrapping_add(0x9e37_79b9_7f4a_7c15);
    h = (h ^ (h >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    h = (h ^ (h >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    ((h ^ (h >> 31)) >> 11) as f64 / (1_u64 << 53) as f64
}

impl Lump {
    /// The lump with this number, `fresh` its usual radius.
    pub fn new(number: u64, at: DVec3, fresh: f64, on_ground: bool) -> Self {
        let own = |which| chance(number, which);
        // Some that follow each other swell more than the next ones, so a bead gets billows.
        let (few, share) = (number / 4, (number % 4) as f64 / 4.0);
        let wave = chance(few, 1) + (chance(few + 1, 1) - chance(few, 1)) * smooth(share);
        let whim = DVec3::new(own(3) - 0.5, own(4) - 0.5, own(5) - 0.5);
        Self {
            at,
            radius: fresh * 0.5,
            fresh: fresh * (0.80 + 0.40 * own(0)),
            grows: GROWTH * (0.7 + 0.2 * own(1) + 0.4 * wave),
            lasts: 5.0 + 3.0 * own(2),
            age: 0.0,
            size: (fresh * 0.7).log2().floor() as Size,
            walls: Vec::new(),
            walls_from: DVec3::INFINITY,
            on_ground,
            whim: whim.try_normalize().unwrap_or(DVec3::Z),
            is_hard: false,
        }
    }

    /// The size of a cell of its surface.
    pub fn cell(size: Size) -> f64 {
        f64::from(size).exp2()
    }

    /// How far from the middle its foam can be felt, also when it is fully grown and has moved a little.
    pub fn reach(&self) -> f64 {
        3.5 * self.fresh
    }

    /// Whether the faces around it have to be looked for again.
    pub fn is_lost(&self) -> bool {
        self.at.distance_squared(self.walls_from) > (0.4 * self.fresh).powi(2)
    }

    pub fn learn(&mut self, walls: Vec<Wall>) {
        self.walls = walls;
        if self.on_ground {
            self.walls.push(Wall::ground(self.at, self.fresh));
        }
        self.walls_from = self.at;
    }

    /// 0 fresh, 1 hard.
    pub fn hardness(&self) -> f64 {
        smooth(self.age / self.lasts * 1.25 - 0.25)
    }

    fn swell(&mut self) {
        self.age += STEP;
        // Slow at first, then faster, and calm in the end.
        let volume = 1.0 + (self.grows - 1.0) * smooth(self.age / self.lasts);
        self.radius = self.fresh * (0.5 + 0.5 * smooth(self.age / OUT)) * volume.cbrt();
    }

    /// How readily it gives way.
    fn soft(&self) -> f64 {
        if self.is_hard {
            return 0.0;
        }
        1.0 - 0.75 * smooth(self.age / self.lasts)
    }

    /// The push of the boards, and the normal of the nearest one it touches.
    fn held(&self) -> (DVec3, Option<DVec3>) {
        let mut push = DVec3::ZERO;
        let mut touched: Option<(f64, DVec3)> = None;
        for wall in &self.walls {
            let off = self.at - wall.nearest(self.at);
            let far = off.length();
            let normal = off.try_normalize().unwrap_or(wall.normal);
            let stand = STAND * self.radius;
            if far < stand {
                push += normal * (stand - far) * 0.7;
            }
            if far < 0.95 * self.radius && touched.is_none_or(|(best, _)| far < best) {
                touched = Some((far, normal));
            }
        }
        (push, touched.map(|(_, normal)| normal))
    }

    /// What its own weight does to it while it is fresh: it runs down a wall a little and stays under a ceiling.
    fn sag(&self) -> f64 {
        0.9 * self.radius * STEP * (-self.age / 0.9).exp()
    }

    /// Goes there, but never through a board.
    fn go(&mut self, by: DVec3) {
        let mut to = self.at + by;
        for wall in &self.walls {
            if !wall.parts(self.at, to) {
                continue;
            }
            let side = wall.height(self.at).signum();
            let short = LEAST * self.radius - wall.height(to) * side;
            to += wall.normal * side * short.max(0.0);
        }
        if to.is_finite() && !self.is_parted(to) {
            self.at = to;
        }
    }

    /// Whether a board stands between it and a place.
    pub fn is_parted(&self, from: DVec3) -> bool {
        self.walls.iter().any(|wall| wall.parts(self.at, from))
    }
}

/// Who is near: the lumps of each size in lists by a number made of their cell.
struct Near {
    size: Size,
    cell: f64,
    widest: f64,
    heads: Vec<u32>,
    next: Vec<(u32, [i64; 3])>,
}

const NOBODY: u32 = u32::MAX;

fn cell_of(at: DVec3, cell: f64) -> [i64; 3] {
    (at / cell).floor().to_array().map(|c| c as i64)
}

fn slot([x, y, z]: [i64; 3], slots: usize) -> usize {
    let mixed =
        x.wrapping_mul(73_856_093) ^ y.wrapping_mul(19_349_663) ^ z.wrapping_mul(83_492_791);
    // `slots` is a power of two.
    (mixed ^ (mixed >> 17)) as usize & (slots - 1)
}

impl Near {
    fn all(lumps: &[Lump]) -> Vec<Self> {
        let mut sizes: Vec<Size> = lumps.iter().map(|lump| lump.size).collect();
        sizes.sort_unstable();
        sizes.dedup();
        sizes
            .into_iter()
            .map(|size| Self::of(lumps, size))
            .collect()
    }

    fn of(lumps: &[Lump], size: Size) -> Self {
        let own = || (0_u32..).zip(lumps).filter(|(_, lump)| lump.size == size);
        let widest = own().map(|(_, lump)| lump.radius).fold(0.0, f64::max);
        let cell = (2.0 * APART * widest).max(1e-3);
        let slots = lumps.len().next_power_of_two().max(64);
        let mut heads = vec![NOBODY; slots];
        let mut next = vec![(NOBODY, [0; 3]); lumps.len()];
        for (number, lump) in own() {
            let place = cell_of(lump.at, cell);
            if let Some(head) = heads.get_mut(slot(place, slots))
                && let Some(link) = next.get_mut(number as usize)
            {
                *link = (*head, place);
                *head = number;
            }
        }
        Self {
            size,
            cell,
            widest,
            heads,
            next,
        }
    }

    /// Calls `meet` with the number of each lump that may be nearer than `reach`.
    fn around(&self, at: DVec3, reach: f64, mut meet: impl FnMut(usize)) {
        let low = cell_of(at - DVec3::splat(reach), self.cell);
        let high = cell_of(at + DVec3::splat(reach), self.cell);
        let [across, along, up] = [0, 1, 2].map(|axis| {
            let end = |cells: &[i64; 3]| cells.get(axis).copied().unwrap_or(0);
            end(&low)..=end(&high)
        });
        let cells = |range: &std::ops::RangeInclusive<i64>| range.end() - range.start() + 1;
        let count = cells(&across)
            .saturating_mul(cells(&along))
            .saturating_mul(cells(&up));
        if count > self.next.len() as i64 {
            // Among much smaller ones it is quicker to ask all.
            (0..self.next.len()).for_each(meet);
            return;
        }
        for x in across {
            for y in along.clone() {
                for z in up.clone() {
                    let place = [x, y, z];
                    let mut at = self.heads.get(slot(place, self.heads.len())).copied();
                    while let Some(number) = at.filter(|number| *number != NOBODY) {
                        let link = self.next.get(number as usize);
                        if link.is_some_and(|(_, cell)| *cell == place) {
                            meet(number as usize);
                        }
                        at = link.map(|(next, _)| *next);
                    }
                }
            }
        }
    }
}

/// One step of time for all that is not hard yet.
pub(super) fn step(lumps: &mut [Lump]) {
    for lump in lumps.iter_mut().filter(|lump| !lump.is_hard) {
        lump.swell();
    }
    let near = Near::all(lumps);
    for round in 0..ROUNDS {
        let ways: Vec<(usize, DVec3)> = lumps
            .iter()
            .enumerate()
            .filter(|(_, lump)| !lump.is_hard)
            .map(|(number, lump)| (number, way(lumps, &near, number, lump, round == 0)))
            .collect();
        for (number, by) in ways {
            if let Some(lump) = lumps.get_mut(number) {
                lump.go(by);
            }
        }
    }
    for lump in lumps.iter_mut() {
        lump.is_hard |= lump.age > lump.lasts + 0.5;
    }
}

/// Where a lump goes within one round.
fn way(lumps: &[Lump], near: &[Near], number: usize, lump: &Lump, sags: bool) -> DVec3 {
    let own = lump.soft();
    let mut push = DVec3::ZERO;
    for level in near {
        level.around(lump.at, APART * (lump.radius + level.widest), |other| {
            let Some(them) = lumps.get(other).filter(|them| them.size == level.size) else {
                return;
            };
            let off = lump.at - them.at;
            let wanted = APART * (lump.radius + them.radius);
            let far = off.length();
            if other == number || far >= wanted || lump.is_parted(them.at) {
                return;
            }
            let aside = off.try_normalize().unwrap_or(lump.whim);
            push += aside * (wanted - far) * own / (own + them.soft()).max(1e-6);
        });
    }
    push *= 0.35;
    let (held, touched) = lump.held();
    if let Some(normal) = touched {
        // It sticks: along the board it moves with difficulty.
        let square = normal * push.dot(normal);
        push = square + (push - square) * 0.45;
    }
    let mut by = (push + held).clamp_length_max(0.3 * lump.radius);
    if sags {
        let share = touched.map_or(0.6, |normal| 1.0 - normal.z.abs());
        by.z -= lump.sag() * share;
    }
    by
}
