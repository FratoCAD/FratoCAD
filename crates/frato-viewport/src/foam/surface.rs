//! The skin of the foam. Each lump is a soft ball of density; where the sum reaches a level is the surface, so lumps
//! run into each other. It is worked out in blocks of a grid (naive surface nets), only where something moved. A
//! lump is not felt behind a board, and the surface ends exactly on the board.

use std::collections::{HashMap, HashSet};
use std::ops::Range;

use bytemuck::{Pod, Zeroable};
use frato_geom::DVec3;
use glam::Vec3;

use super::matter::{Lump, Size};
use super::walls::Wall;

/// Cells along a side of a block.
const CELLS: usize = 16;
/// Places where the density is worked out: one more cell towards the block before, whose corners are shared.
const ROW: usize = CELLS + 2;
const PLACES: usize = ROW * ROW * ROW;
/// How far a lump is felt, in radii.
const FELT: f32 = 2.1;
/// The density at one radius from a lump alone: `(1 - 1 / FELT²)³`.
const LEVEL: f32 = 0.4623;

/// Which block: the size of its cells and its number along each axis, from the origin of the foam.
pub(crate) type Key = (Size, [i32; 3]);

/// A corner of the surface. Places count from the origin of the foam.
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub(crate) struct FoamVertex {
    pub pos: [f32; 3],
    pub normal: [i8; 4],
    /// How hard, how open (0 deep between lumps), and the size of the cells as a power of two from -64 on.
    pub look: [u8; 4],
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Patch {
    pub vertices: Vec<FoamVertex>,
    pub indices: Vec<u32>,
    /// Its share of the volume, in cubic millimetres.
    pub volume: f64,
}

/// A lump as the surface sees it.
#[derive(Clone)]
struct Blob {
    at: Vec3,
    felt: f32,
    hard: f32,
    walls: Range<usize>,
}

/// A face with the side of the lump that minds it.
#[derive(Clone, Copy)]
struct Board {
    corners: [Vec3; 3],
    normal: Vec3,
}

impl Board {
    fn height(&self, at: Vec3) -> f32 {
        let [a, ..] = self.corners;
        (at - a).dot(self.normal)
    }

    /// Whether it stands between a lump before it and a place behind it, that share of the way from the lump.
    fn hides(&self, from: Vec3, to: Vec3, share: f32) -> bool {
        let meets = from + (to - from) * share;
        let [a, b, c] = self.corners;
        // Boards are made of triangles that must not let anything through between them.
        let is_left = |a: Vec3, b: Vec3| {
            let side = b - a;
            side.cross(meets - a).dot(self.normal) >= -1e-3 * side.length_squared()
        };
        is_left(a, b) && is_left(b, c) && is_left(c, a)
    }
}

/// All lumps as they were last, each with the blocks in which it is felt, from the first to the last one along each
/// axis.
#[derive(Default)]
pub(super) struct Surface {
    lumps: Vec<(Lump, Reach)>,
}

#[derive(Clone, Copy)]
struct Reach {
    low: [i32; 3],
    high: [i32; 3],
}

impl Reach {
    fn of(lump: &Lump, origin: DVec3) -> Self {
        let cell = Lump::cell(lump.size);
        let (side, far) = (cell * CELLS as f64, DVec3::splat(felt(lump.radius) + cell));
        let place = lump.at - origin;
        let block = |at: DVec3| (at / side).floor().to_array().map(|along| along as i32);
        Self {
            low: block(place - far),
            high: block(place + far),
        }
    }

    fn blocks(self, size: Size) -> impl Iterator<Item = Key> {
        let ([x0, y0, z0], [x1, y1, z1]) = (self.low, self.high);
        let row = move |y, z| (x0..=x1).map(move |x| (size, [x, y, z]));
        (z0..=z1).flat_map(move |z| (y0..=y1).flat_map(move |y| row(y, z)))
    }
}

impl Surface {
    /// Takes over the lumps that have changed, by their numbers, and makes the blocks anew that they are in or were in.
    pub fn follow(&mut self, lumps: Vec<(usize, Lump)>, origin: DVec3) -> Vec<(Key, Patch)> {
        let mut stale: HashSet<Key> = HashSet::new();
        for (number, lump) in lumps {
            let reach = Reach::of(&lump, origin);
            stale.extend(reach.blocks(lump.size));
            match self.lumps.get_mut(number) {
                Some(own) => {
                    stale.extend(own.1.blocks(lump.size));
                    *own = (lump, reach);
                }
                None => self.lumps.push((lump, reach)),
            }
        }
        let mut job = Job::default();
        let mut blocks: HashMap<Key, Vec<u32>> =
            stale.into_iter().map(|key| (key, Vec::new())).collect();
        for (lump, reach) in &self.lumps {
            let mut own = None;
            for block in reach.blocks(lump.size) {
                if let Some(felt) = blocks.get_mut(&block) {
                    felt.push(*own.get_or_insert_with(|| job.add(lump, origin)));
                }
            }
        }
        job.blocks = blocks.into_iter().collect();
        job.work()
    }
}

/// Work for the surface: blocks to make anew, and all that can be felt in them.
#[derive(Default)]
struct Job {
    blocks: Vec<(Key, Vec<u32>)>,
    blobs: Vec<Blob>,
    boards: Vec<Board>,
}

/// How far a lump of this radius is felt.
pub(super) fn felt(radius: f64) -> f64 {
    radius * f64::from(FELT)
}

impl Job {
    /// Adds a lump and gives its number in this job.
    fn add(&mut self, lump: &Lump, origin: DVec3) -> u32 {
        let start = self.boards.len();
        let felt = felt(lump.radius);
        for wall in &lump.walls {
            let height = wall.height(lump.at);
            if height.abs() < felt {
                self.boards.push(board(wall, height, origin));
            }
        }
        self.blobs.push(Blob {
            at: (lump.at - origin).as_vec3(),
            felt: felt as f32,
            hard: lump.hardness() as f32,
            walls: start..self.boards.len(),
        });
        u32::try_from(self.blobs.len() - 1).unwrap_or(u32::MAX)
    }

    /// Works out all blocks, on some threads if there are many.
    fn work(&self) -> Vec<(Key, Patch)> {
        let threads = (self.blocks.len() / 12).clamp(1, 4);
        let each = self.blocks.len().div_ceil(threads).max(1);
        std::thread::scope(|scope| {
            let mut shares = self.blocks.chunks(each);
            let own = shares.next().unwrap_or_default();
            let helpers: Vec<_> = shares
                .map(|share| {
                    let helper = std::thread::Builder::new().name("frato-foam-helper".into());
                    (share, helper.spawn_scoped(scope, move || self.make(share)))
                })
                .collect();
            let mut made = self.make(own);
            for (share, helper) in helpers {
                // What a thread could not do is done here.
                let theirs = helper.ok().and_then(|helper| helper.join().ok());
                made.extend(theirs.unwrap_or_else(|| self.make(share)));
            }
            made
        })
    }

    fn make(&self, blocks: &[(Key, Vec<u32>)]) -> Vec<(Key, Patch)> {
        let mut field = Field::default();
        let one = |(key, numbers): &(Key, Vec<u32>)| {
            field.clear(*key);
            for number in numbers {
                if let Some(blob) = self.blobs.get(*number as usize) {
                    field.feel(blob, &self.boards);
                }
            }
            (*key, field.skin(&self.boards))
        };
        blocks.iter().map(one).collect()
    }
}

fn board(wall: &Wall, height: f64, origin: DVec3) -> Board {
    let [a, b, c] = wall.corners.map(|corner| (corner - origin).as_vec3());
    let normal = wall.normal.as_vec3();
    if height < 0.0 {
        // Seen from the other side the corners go round the other way.
        Board {
            corners: [a, c, b],
            normal: -normal,
        }
    } else {
        Board {
            corners: [a, b, c],
            normal,
        }
    }
}

/// What is known at each place of a block.
#[derive(Clone, Copy, Default)]
struct Place {
    density: f32,
    /// Away from the lumps, and how much of that there is without regard to the direction.
    out: Vec3,
    all: f32,
    hard: f32,
    /// The board that hides a lump here, counted from 1.
    board: u32,
}

struct Field {
    cell: f32,
    size: Size,
    /// The first place, in the space of the foam.
    first: Vec3,
    places: Vec<Place>,
    /// Which corner of the surface lies in a cell, counted from 1.
    corners: Vec<u32>,
}

impl Default for Field {
    fn default() -> Self {
        Self {
            cell: 1.0,
            size: 0,
            first: Vec3::ZERO,
            places: vec![Place::default(); PLACES],
            corners: vec![0; PLACES],
        }
    }
}

const fn number(x: usize, y: usize, z: usize) -> usize {
    (z * ROW + y) * ROW + x
}

/// The corners of a cell: how far their numbers are from that of the first one, and where they lie.
const AROUND: [(usize, Vec3); 8] = [
    (0, Vec3::new(0.0, 0.0, 0.0)),
    (1, Vec3::new(1.0, 0.0, 0.0)),
    (ROW, Vec3::new(0.0, 1.0, 0.0)),
    (ROW + 1, Vec3::new(1.0, 1.0, 0.0)),
    (ROW * ROW, Vec3::new(0.0, 0.0, 1.0)),
    (ROW * ROW + 1, Vec3::new(1.0, 0.0, 1.0)),
    (ROW * ROW + ROW, Vec3::new(0.0, 1.0, 1.0)),
    (ROW * ROW + ROW + 1, Vec3::new(1.0, 1.0, 1.0)),
];
/// Its edges by the corners at both ends.
const EDGES: [(usize, usize); 12] = [
    (0, 1),
    (2, 3),
    (4, 5),
    (6, 7),
    (0, 2),
    (1, 3),
    (4, 6),
    (5, 7),
    (0, 4),
    (1, 5),
    (2, 6),
    (3, 7),
];

impl Field {
    fn clear(&mut self, (size, block): Key) {
        self.cell = Lump::cell(size) as f32;
        self.size = size;
        let [x, y, z] = block.map(|along| (i64::from(along) * CELLS as i64 - 1) as f32);
        self.first = Vec3::new(x, y, z) * self.cell;
        self.places.fill(Place::default());
        self.corners.fill(0);
    }

    /// Adds the density of a lump.
    fn feel(&mut self, blob: &Blob, boards: &[Board]) {
        let low = ((blob.at - blob.felt - self.first) / self.cell)
            .ceil()
            .max(Vec3::ZERO);
        let high = ((blob.at + blob.felt - self.first) / self.cell).floor();
        let high = high.min(Vec3::splat((ROW - 1) as f32));
        if !low.cmple(high).all() {
            return;
        }
        let span = |low: f32, high: f32| low as usize..high as usize + 1;
        let (across, along, up) = (
            span(low.x, high.x),
            span(low.y, high.y),
            span(low.z, high.z),
        );
        let boards = boards.get(blob.walls.clone()).unwrap_or_default();
        let heights: Vec<f32> = boards.iter().map(|board| board.height(blob.at)).collect();
        let share = 1.0 / (blob.felt * blob.felt);
        for z in up {
            for y in along.clone() {
                let start = self.first + Vec3::new(0.0, y as f32, z as f32) * self.cell - blob.at;
                let beside = start.y * start.y + start.z * start.z;
                if beside * share >= 1.0 {
                    continue;
                }
                let row = self
                    .places
                    .get_mut(number(across.start, y, z)..number(across.end, y, z));
                for (x, place) in across.clone().zip(row.into_iter().flatten()) {
                    let off = Vec3::new(start.x + x as f32 * self.cell, start.y, start.z);
                    let near = 1.0 - (off.x * off.x + beside) * share;
                    if near <= 0.0 {
                        continue;
                    }
                    // Its slope is felt behind a board as well, so that the foam is lit evenly up to the board.
                    let slope = near * near;
                    place.out += off * (slope * share);
                    place.all += off.length() * (slope * share);
                    let there = blob.at + off;
                    // The first one on the way counts: a thin board has two faces between two places of the grid.
                    let (mut hidden, mut first) = (None, f32::INFINITY);
                    for (number, (board, height)) in boards.iter().zip(&heights).enumerate() {
                        let below = board.height(there);
                        let share = height / (height - below);
                        if below < 0.0 && share < first && board.hides(blob.at, there, share) {
                            (hidden, first) = (Some(number), share);
                        }
                    }
                    if let Some(hidden) = hidden {
                        place.board = (blob.walls.start + hidden + 1) as u32;
                        continue;
                    }
                    let density = slope * near;
                    place.density += density;
                    place.hard += density * blob.hard;
                }
            }
        }
    }

    fn at(&self, number: usize) -> Place {
        self.places.get(number).copied().unwrap_or_default()
    }

    /// How far from `a` to `b` the surface is. One of them is inside.
    fn meets(&self, (a, from): (&Place, Vec3), (b, to): (&Place, Vec3), boards: &[Board]) -> f32 {
        let outer = if a.density > b.density { b } else { a };
        if let Some(board) = (outer.board as usize)
            .checked_sub(1)
            .and_then(|number| boards.get(number))
        {
            let (one, other) = (board.height(from), board.height(to));
            // A place on the board itself counts as before it, as above.
            if (one >= 0.0) != (other >= 0.0) {
                return one / (one - other);
            }
        }
        ((LEVEL - a.density) / (b.density - a.density)).clamp(0.0, 1.0)
    }

    /// The corner of the surface in a cell, if it goes through it.
    fn corner(&self, first: usize, low: Vec3, boards: &[Board]) -> Option<FoamVertex> {
        let around = AROUND.map(|(step, off)| (self.at(first + step), low + off * self.cell));
        let inside = around
            .iter()
            .filter(|(place, _)| place.density > LEVEL)
            .count();
        if inside == 0 || inside == around.len() {
            return None;
        }
        let (mut sum, mut count) = (Vec3::ZERO, 0.0);
        for (one, other) in EDGES {
            let (Some((a, from)), Some((b, to))) = (around.get(one), around.get(other)) else {
                continue;
            };
            if (a.density > LEVEL) != (b.density > LEVEL) {
                let share = self.meets((a, *from), (b, *to), boards);
                sum += *from + (*to - *from) * share;
                count += 1.0;
            }
        }
        let pos = sum / count;
        let part = (pos - low) / self.cell;
        let (mut out, mut all, mut hard, mut density) = (Vec3::ZERO, 0.0, 0.0, 0.0);
        for ((place, _), (_, off)) in around.iter().zip(AROUND) {
            let near = Vec3::ONE - (part - off).abs();
            let share = near.element_product().max(0.0);
            out += place.out * share;
            all += place.all * share;
            hard += place.hard * share;
            density += place.density * share;
        }
        let open = out.length() / all.max(1e-12);
        let normal = out.normalize_or(Vec3::Z) * 127.0;
        let part = |share: f32| (share.clamp(0.0, 1.0) * 255.0) as u8;
        Some(FoamVertex {
            pos: pos.to_array(),
            normal: [normal.x as i8, normal.y as i8, normal.z as i8, 0],
            look: [
                part(hard / density.max(1e-6)),
                part(open),
                (self.size + 64).clamp(0, 255) as u8,
                0,
            ],
        })
    }

    fn skin(&mut self, boards: &[Board]) -> Patch {
        let mut patch = Patch::default();
        let cells = 0..ROW - 1;
        for z in cells.clone() {
            for y in cells.clone() {
                for x in cells.clone() {
                    let first = number(x, y, z);
                    let low = self.first + Vec3::new(x as f32, y as f32, z as f32) * self.cell;
                    let Some(corner) = self.corner(first, low, boards) else {
                        continue;
                    };
                    patch.vertices.push(corner);
                    if let Some(own) = self.corners.get_mut(first) {
                        *own = patch.vertices.len() as u32;
                    }
                }
            }
        }
        // A face for each step of the grid that goes through the surface, between the four cells around it.
        for z in 1..=CELLS {
            for y in 1..=CELLS {
                for x in 1..=CELLS {
                    let here = number(x, y, z);
                    let is_inside = self.at(here).density > LEVEL;
                    for (step, one, other) in [
                        (1, ROW, ROW * ROW),
                        (ROW, ROW * ROW, 1),
                        (ROW * ROW, 1, ROW),
                    ] {
                        if (self.at(here + step).density > LEVEL) != is_inside {
                            let ring = [here - one - other, here - other, here, here - one];
                            self.face(&mut patch, ring, is_inside);
                        }
                    }
                }
            }
        }
        patch
    }

    fn face(&self, patch: &mut Patch, ring: [usize; 4], is_outwards: bool) {
        let ring = ring.map(|cell| self.corners.get(cell).and_then(|own| own.checked_sub(1)));
        let [Some(a), Some(b), Some(c), Some(d)] = ring else {
            return;
        };
        let at = |own: u32| {
            let corner = patch.vertices.get(own as usize);
            corner.map_or(Vec3::ZERO, |corner| Vec3::from(corner.pos))
        };
        // Along the shorter way from corner to corner it bends less.
        let is_short = at(a).distance_squared(at(c)) <= at(b).distance_squared(at(d));
        let halves = if is_short {
            [[a, b, c], [a, c, d]]
        } else {
            [[b, c, d], [b, d, a]]
        };
        for [a, b, c] in halves {
            let own = if is_outwards { [a, b, c] } else { [a, c, b] };
            let [p, q, r] = own.map(|own| at(own).as_dvec3());
            patch.volume += p.dot(q.cross(r)) / 6.0;
            patch.indices.extend(own);
        }
    }
}
