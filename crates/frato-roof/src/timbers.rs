//! Lays the timbers under the surfaces and finds out where they cut each other.
//!
//! All rafters stand upright, so what gets in each other's way shows in plan: a timber is a strip
//! there, and it is kept clear of another one by an upright plane along one of the other's sides or
//! ends. The order of rank is: ridge board, hip and valley rafters at their feet, rafters that go
//! through to the ridge, hip and valley rafters at their heads, jack rafters.

mod ties;
use std::collections::{BTreeMap, HashMap};

use frato_geom::{DVec2, DVec3, Frame, Plane};

use crate::division::Joint;
use crate::error::{Note, Result, RoofError};
use crate::framing::{CutReason, End, Face, Framing, Key, Role, Row, Slope, What};
use crate::front::opening;
use crate::joints::finish;
use crate::meeting::{Abutment, Cover};
use crate::openings::Hole;
use crate::plan::{Side, Wall, with_previous};
use crate::roof::{Line, LineKind, Roof, Surface, inside};
use crate::rules::{EavesCut, FramingRules, MAX_MEMBERS, PurlinPlace, RidgeTimber, Section};
use crate::spread::{
    Chord, Kept, SAME, Stand, chords, chords_beside, eaves_direction, is_level_ridge, spreads,
    straight_edges,
};
use crate::stick::{
    Link, Outline, Plan, Stick, StickCut, boxes_meet, clip, passes, polygon_area, shrunk,
};

/// Who loses more than this beside another timber runs past it and does not end there.
const LONG_LOSS: f64 = 400.0;
/// Timbers are looked at so far inside their edges, and what stands out over the next surface by less than
/// the second value is left: a hip rafter lies right under the roof boards, for others it needs no saw.
const HIP_STANDS_OUT: (f64, f64) = (0.05, 0.05);
const STANDS_OUT: (f64, f64) = (2.0, 0.5);
/// The ridge purlin leaves its place under the ridge if a rafter would get a shorter seat there than this.
const LEAST_SEAT: f64 = 30.0;
/// Rounding makes no seat too short.
const SAME_SEAT: f64 = 1e-6;
/// The widest ridge purlin that is proposed, and the steps in which widths are.
const WIDEST: u32 = 300;
const WIDTH_STEP: u32 = 20;
/// A shallower notch than this is not sawn.
pub(crate) const LEAST_NOTCH: f64 = 1.0;
/// Two pitches are the same if their tangents differ by less.
const SAME_PITCH: f64 = 1e-9;
/// A slope flatter than this across a valley counts as level.
const LEVEL_ACROSS: f64 = 1e-6;

#[derive(Clone, Copy)]
pub(crate) struct Rafter {
    pub stick: usize,
    pub surface: usize,
    /// Of the rafters that were spread along the eaves.
    pub spot: Option<Spot>,
    /// Level distances up the slope, as the surface's `uphill . p`.
    pub chord: Chord,
    /// Where it begins, or began before an opening parted it.
    foot: f64,
    /// Ends at the header below an opening.
    pub stops: bool,
    /// Its foot stands on another roof.
    pub on_roof: bool,
}

impl Seat {
    fn is_enough(self) -> bool {
        self.length >= LEAST_SEAT - SAME_SEAT
    }
}

impl Rafter {
    /// A piece of a rafter that an opening or another roof cut off.
    pub fn is_piece(&self) -> bool {
        self.stops || self.on_roof || self.chord.from > self.foot
    }
}

/// Which spread, which place in it, and what the rafters there are called.
#[derive(Clone, Copy)]
pub(crate) struct Spot {
    place: (usize, usize),
    row: Row,
}

/// A hip or valley rafter or a ridge board under a line of the roof.
pub(crate) struct Under {
    pub stick: usize,
    line: usize,
}

pub(crate) struct Purlin {
    pub stick: usize,
    pub top: f64,
    /// The surfaces whose rafters lie on it.
    pub carries: Vec<Carries>,
    /// Ends at a hip or valley, still to be joined with a neighbour.
    open: Vec<(End, usize)>,
}

/// How a purlin carries the rafters of a surface.
#[derive(Clone, Copy)]
pub(crate) struct Carries {
    pub surface: usize,
    /// The place of its face on the eaves side, as `uphill . p`.
    pub at: f64,
    /// How far up from there the rafters may lie on it.
    pub width: f64,
    pub heel: Face,
}

pub(crate) struct Builder<'a> {
    pub roof: &'a Roof,
    pub rules: &'a FramingRules,
    pub sticks: Vec<Stick>,
    /// How many timbers have a key, but for its last part.
    keys: HashMap<Key, u32>,
    pub rafters: Vec<Rafter>,
    pub hips: Vec<Under>,
    pub boards: Vec<Under>,
    pub purlins: Vec<Purlin>,
    pub ties: Vec<usize>,
    stations: Vec<ties::Station>,
    pub tie_level: Option<f64>,
    sites: Vec<crate::TieSite>,
    /// Pairs of purlins, by index in `purlins`.
    pub laps: Vec<(usize, usize)>,
    /// Timbers without room beside another one.
    pub left_out: Vec<usize>,
    pub holes: Vec<Hole>,
    /// Headers, and the short rafters between them.
    pub around_openings: Vec<usize>,
    /// Of the parted rafters the pieces that are too short to be made: those that were timbers before,
    /// and how many there are in all.
    pub gone: Vec<usize>,
    pub short: usize,
    /// True if a middle purlin has no room at all.
    no_room: bool,
    /// How many rafters, hip and valley rafters brush an inner corner and are cut off there.
    at_corners: usize,
    pub notes: Vec<Note>,
}

/// Where a purlin lies under a ridge.
struct RidgeSeats {
    /// From the ridge to its middle, along `uphill` of the first surface.
    aside: f64,
    /// How far its top lies below the ridge.
    below: f64,
    /// What it is to the rafters of each surface.
    seats: [Seat; 2],
    /// If a seat is too short: the least width with which none would be, if there is one.
    wider: Option<f64>,
}

/// The same as seen from the flatter side.
struct Place {
    /// From the ridge to the middle of the purlin, towards the flatter side.
    by: f64,
    below: f64,
    on_flat: Seat,
    on_steep: Seat,
}

#[derive(Clone, Copy)]
struct Seat {
    /// How far the purlin reaches out from the ridge under this surface.
    reach: f64,
    /// How much of that the notch of a rafter lies on, measured level. 0 if the rafters pass over it.
    length: f64,
}

/// `ends`: where the roof ends at others, and what ends at it. `joints`: those between its elements. `kept`: where a
/// rafter has to stand.
pub(crate) fn build(
    roof: &Roof,
    rules: &FramingRules,
    holes: Vec<Hole>,
    ends: (&[Abutment], &[Cover]),
    joints: &[Joint],
    kept: Option<Kept>,
) -> Result<Framing> {
    let mut builder = Builder {
        roof,
        rules,
        sticks: Vec::new(),
        keys: HashMap::new(),
        rafters: Vec::new(),
        hips: Vec::new(),
        boards: Vec::new(),
        purlins: Vec::new(),
        ties: Vec::new(),
        stations: Vec::new(),
        tie_level: None,
        sites: Vec::new(),
        laps: Vec::new(),
        left_out: Vec::new(),
        holes,
        around_openings: Vec::new(),
        gone: Vec::new(),
        short: 0,
        no_room: false,
        at_corners: 0,
        notes: Vec::new(),
    };
    let heads = builder.lay_hips()?;
    builder.say_lowered();
    builder.lay_boards()?;
    builder.lay_rafters(joints, kept)?;
    builder.keep_clear(&heads)?;
    builder.frame_openings()?;
    builder.pack_beside_cheeks()?;
    builder.lay_purlins()?;
    builder.look_through_openings();
    builder.look_at_fronts();
    builder.lay_ties()?;
    builder.end_at_houses(ends.1)?;
    for abutment in ends.0 {
        builder.end_at_roof(abutment)?;
    }
    if builder.no_room || !builder.left_out.is_empty() {
        builder.notes.push(Note::NoRoom);
    }
    if builder.at_corners > 0 {
        let count = builder.at_corners;
        builder.notes.push(Note::InnerCorner { count });
    }
    finish(builder)
}

/// A plumb plane through a line in plan; what lies beyond it, seen from `keep`, goes.
fn upright(from: DVec2, dir: DVec2, height: f64, keep: DVec2) -> Result<Plane> {
    let mut normal = dir.perp().normalize_or_zero();
    if normal.dot(keep - from) > 0.0 {
        normal = -normal;
    }
    Ok(Plane::new(from.extend(height), normal.extend(0.0))?)
}

/// Where two lines in plan cross.
fn crossing(a: DVec2, dir_a: DVec2, b: DVec2, dir_b: DVec2) -> Option<DVec2> {
    let cross = dir_a.perp_dot(dir_b);
    (cross.abs() > 1e-6).then(|| a + dir_a * ((b - a).perp_dot(dir_b) / cross))
}

fn middle_of(outline: &[DVec2]) -> DVec2 {
    outline.iter().fold(DVec2::ZERO, |sum, p| sum + *p) / outline.len().max(1) as f64
}

fn is_hip_like(kind: LineKind) -> bool {
    matches!(kind, LineKind::Hip | LineKind::RidgeHip | LineKind::Valley)
}

fn ends_at(line: &Line, node: DVec3) -> bool {
    line.start.distance(node) < SAME || line.end.distance(node) < SAME
}

/// Shorter (or lower) first. For equal lengths or levels keep the roof's side order,
/// not the rounding of a distance after a turn. Group after sorting: a comparison
/// with a tolerance would not give a total order.
fn by_size<T>(order: &mut [(f64, usize, T)]) {
    order.sort_by(|a, b| a.0.total_cmp(&b.0));
    for equal in order.chunk_by_mut(|a, b| b.0 - a.0 < 1e-6) {
        equal.sort_by_key(|item| item.1);
    }
}

fn at_foot(line: &Line, point: DVec2) -> bool {
    point.distance(line.start.truncate()) + 1e-6 < point.distance(line.end.truncate())
}

impl Builder<'_> {
    pub fn surface(&self, index: usize) -> Result<&Surface> {
        self.roof.surfaces.get(index).ok_or(RoofError::Unsolved)
    }

    fn line(&self, index: usize) -> Result<&Line> {
        self.roof.lines.get(index).ok_or(RoofError::Unsolved)
    }

    pub fn stick(&self, index: usize) -> Result<&Stick> {
        self.sticks.get(index).ok_or(RoofError::Unsolved)
    }

    fn wall(&self, side: usize) -> Option<&Wall> {
        self.roof.walls.iter().find(|wall| wall.side == side)
    }

    pub fn add(&mut self, mut stick: Stick) -> Result<usize> {
        stick.key = self.numbered(stick.key);
        self.put(stick)
    }

    /// The key for the next timber that is called like this.
    pub fn numbered(&mut self, mut key: Key) -> Key {
        key.piece = 0;
        let known = self.keys.entry(key).or_insert(0);
        key.piece = *known;
        *known += 1;
        key
    }

    /// Adds a timber that has its key already.
    pub fn put(&mut self, stick: Stick) -> Result<usize> {
        if self.sticks.len() >= MAX_MEMBERS {
            return Err(RoofError::TooManyMembers(MAX_MEMBERS));
        }
        self.sticks.push(stick);
        Ok(self.sticks.len() - 1)
    }

    pub fn cut(&mut self, stick: usize, plane: Plane, end: End, link: Link, reason: CutReason) {
        self.push(
            stick,
            StickCut {
                plane,
                end,
                link,
                reason,
            },
        );
    }

    /// Adds a cut unless the same plane is there already.
    fn push(&mut self, stick: usize, cut: StickCut) {
        let Some(stick) = self.sticks.get_mut(stick) else {
            return;
        };
        let known = |other: &&mut StickCut| {
            let (a, b) = (&other.plane, &cut.plane);
            a.normal().dot(b.normal()) > 1.0 - 1e-9 && a.signed_distance(b.origin()).abs() < 1e-3
        };
        if let Some(other) = stick.cuts.iter_mut().find(known) {
            if other.link == Link::None {
                other.link = cut.link;
            }
        } else {
            stick.cuts.push(cut);
        }
    }

    /// The key of a timber under one surface, or under the line between two.
    pub fn key(&self, what: What, surface: usize, other: Option<usize>) -> Result<Key> {
        let slope = |index: usize| -> Result<Slope> {
            let surface = self.surface(index)?;
            Ok((surface.sides.first().copied().unwrap_or(0), surface.band))
        };
        let (mut side, mut other) = (slope(surface)?, other.map(slope).transpose()?);
        if let Some(second) = other.as_mut().filter(|second| **second < side) {
            std::mem::swap(second, &mut side);
        }
        Ok(Key {
            what,
            side,
            other,
            piece: 0,
            dormer: None,
        })
    }

    // Timbers along the lines of the roof

    /// How the edge of the roof and walls cut what ends at `node`. `keep` lies on the timber.
    fn edge_planes(&self, node: DVec3, keep: DVec2) -> Result<Vec<Plane>> {
        let point = node.truncate();
        let cut = |dir: DVec2| upright(point, dir, node.z, keep);
        for edge in &self.roof.edges {
            let nexts = edge.iter().copied().cycle().skip(1);
            let spans: Vec<(DVec2, DVec2)> = edge.iter().copied().zip(nexts).collect();
            for ((start, corner), (_, next)) in with_previous(&spans) {
                let (before, after) = (*corner - *start, *next - *corner);
                if corner.distance(point) < SAME {
                    return if before.perp_dot(after) >= 0.0 {
                        Ok(vec![cut(before)?, cut(after)?])
                    } else {
                        // At an inner corner a square end stays inside the roof.
                        Ok(vec![cut((keep - point).perp())?])
                    };
                }
                let along = after.normalize_or_zero();
                let place = along.dot(point - *corner);
                let on_edge = along.perp_dot(point - *corner).abs() < SAME;
                if on_edge && place > 0.0 && place < after.length() - SAME {
                    return Ok(vec![cut(after)?]);
                }
            }
        }
        let mut out = Vec::new();
        for line in self.roof.lines.iter().filter(|line| ends_at(line, node)) {
            let plumb = matches!(
                line.kind,
                LineKind::Verge | LineKind::Wall | LineKind::TopEdge
            );
            let dir = (line.end - line.start).truncate();
            if plumb && dir.normalize_or_zero().perp_dot(keep - point).abs() > 1.0 {
                out.push(cut(dir)?);
            }
        }
        Ok(out)
    }

    /// Returns pairs whose heads may still meet after fitting the through rafters.
    fn lay_hips(&mut self) -> Result<Vec<(usize, usize)>> {
        let shortest = self.rules.shortest.max(1.0);
        let lines: Vec<(usize, Line)> = self
            .roof
            .lines
            .iter()
            .cloned()
            .enumerate()
            .filter(|(_, line)| is_hip_like(line.kind) && line.length() >= shortest)
            .collect();
        for (index, line) in &lines {
            let Some(other) = line.other else { continue };
            let stick = self.lay_hip(line, other)?;
            let middle = ((line.start + line.end) / 2.0).truncate();
            for (end, node) in [(End::Start, line.start), (End::End, line.end)] {
                for plane in self.edge_planes(node, middle)? {
                    self.cut(stick, plane, end, Link::None, CutReason::Eaves);
                }
                let others = lines.iter().filter(|(other, _)| other != index);
                let own = (middle - node.truncate()).normalize_or_zero();
                for away in neighbours(own, node, others.map(|(_, line)| line)) {
                    let normal = (away - own).normalize_or_zero().extend(0.0);
                    let plane = Plane::new(node, normal)?;
                    self.cut(stick, plane, end, Link::None, CutReason::Junction);
                }
                if !self
                    .stick(stick)?
                    .cuts
                    .iter()
                    .any(|cut| cut.end == end && cut.reason != CutReason::Backing)
                {
                    let plane = Plane::new(node, (-own).extend(0.0))?;
                    self.cut(stick, plane, end, Link::None, CutReason::Junction);
                }
            }
            let level = match self.rules.eaves_cut {
                EavesCut::Plumb | EavesCut::Square => None,
                EavesCut::Level => Some(0.0),
                EavesCut::PlumbLevel { face } => Some(face),
            };
            let at_eaves = self
                .stick(stick)?
                .cuts
                .iter()
                .any(|cut| cut.end == End::Start && cut.reason == CutReason::Eaves);
            if let Some(face) = level.filter(|_| at_eaves) {
                let plane = Plane::new(line.start - DVec3::Z * face, DVec3::NEG_Z)?;
                self.cut(stick, plane, End::Start, Link::None, CutReason::Eaves);
            }
            self.hips.push(Under {
                stick,
                line: *index,
            });
        }
        // Lines that end near each other without meeting: the shorter timber gives way.
        let mut order = Vec::new();
        for hip in &self.hips {
            order.push((self.line(hip.line)?.length(), hip.stick, hip.line));
        }
        by_size(&mut order);
        let mut heads = Vec::new();
        let mut plans = self.plans();
        for (index, &(_, short, a)) in order.iter().enumerate() {
            for &(_, long, b) in order.iter().skip(index + 1) {
                let Some(common) = Self::common(&plans, short, long) else {
                    continue;
                };
                let area = plans
                    .get(short)
                    .map_or(0.0, |plan| polygon_area(&plan.outline));
                if polygon_area(&common) > area / 2.0 {
                    // Beside a step of a few millimetres in the outline a hip and a valley nearly
                    // coincide. One timber does for both.
                    self.left_out.push(short);
                    break;
                }
                let middle = middle_of(&common);
                if at_foot(self.line(a)?, middle) || at_foot(self.line(b)?, middle) {
                    self.part_at_contact(&mut plans, short, long, CutReason::Junction)?;
                } else {
                    heads.push((short, long));
                }
            }
        }
        self.hips.retain(|hip| !self.left_out.contains(&hip.stick));
        Ok(heads)
    }

    /// Says how many hip and valley rafters are lower than the rules want.
    fn say_lowered(&mut self) {
        let hips = self.hips.iter();
        let heights = hips.filter_map(|hip| {
            let stick = self.sticks.get(hip.stick)?;
            let wanted = match stick.role {
                Role::ValleyRafter => self.rules.valley,
                _ => self.rules.hip,
            };
            (stick.section.height < wanted.height).then_some(stick.section.height)
        });
        let heights: Vec<f64> = heights.collect();
        if let Some(height) = heights.iter().copied().reduce(f64::min) {
            let count = heights.len();
            self.notes.push(Note::LowerHips { count, height });
        }
    }

    /// The timber under a hip or valley, bevelled but without its ends.
    fn lay_hip(&mut self, line: &Line, other: usize) -> Result<usize> {
        let valley = line.kind == LineKind::Valley;
        let (role, mut section) = match line.kind {
            LineKind::Valley => (Role::ValleyRafter, self.rules.valley),
            LineKind::RidgeHip => (Role::RidgeHipRafter, self.rules.hip),
            _ => (Role::HipRafter, self.rules.hip),
        };
        let backed = !valley && self.rules.backed_hips;
        let x = (line.end - line.start).normalize_or_zero();
        let y = DVec3::Z.cross(x).normalize_or_zero();
        let z = x.cross(y);
        let sides = [self.surface(line.surface)?, self.surface(other)?];
        let normals = sides.map(Surface::normal);
        // How much each surface rises to the left of the line, the lesser one first.
        let rise = |surface: &Surface| surface.uphill.dot(y.truncate()) * surface.pitch.tan();
        let mut rises = [(rise(sides[0]), normals[0]), (rise(sides[1]), normals[1])];
        rises.sort_by(|a, b| a.0.total_cmp(&b.0));
        let [low, high] = rises;
        // Beside a valley the surfaces rise on both sides. If one of them falls, under very unequal
        // pitches or at a blunt corner, the flat top is cut down to it.
        let falling = [
            (high.0 < -LEVEL_ACROSS).then_some(high.1),
            (low.0 > LEVEL_ACROSS).then_some(low.1),
        ];
        let falling = falling.into_iter().flatten().filter(|_| valley);
        let drop = if valley || backed {
            0.0
        } else {
            // The steeper side decides how far the upper edges would stand out.
            low.0.abs().max(high.0.abs()) * section.width / 2.0 * z.z
        };
        if self.rules.plate.is_none() {
            section.height = self.height_over_walls(line, section, drop);
        }
        let origin = line.start - y * section.width / 2.0 - z * (section.height + drop);
        let what = if valley { What::Valley } else { What::Hip };
        let stick = self.add(Stick {
            key: self.key(what, line.surface, Some(other))?,
            role,
            section,
            surfaces: (line.surface, Some(other)),
            frame: Frame::new(origin, x, y)?,
            cuts: Vec::new(),
        })?;
        for normal in normals.into_iter().filter(|_| backed).chain(falling) {
            let plane = Plane::new(line.start, normal)?;
            self.cut(stick, plane, End::Start, Link::None, CutReason::Backing);
        }
        Ok(stick)
    }

    /// The height of a hip or valley rafter that lies on the walls themselves, without a wall plate it
    /// could be notched over: like the rafters beside it, it comes down to the top of the wall and no
    /// further. Where the section is too high for that, it is as high as fits in full centimetres. `drop`
    /// is how far its top lies below the line, square to it.
    fn height_over_walls(&self, line: &Line, section: Section, drop: f64) -> f64 {
        let foot = line.start.truncate();
        let way = line.end.truncate() - foot;
        let (run, along) = (way.length(), way.normalize_or_zero());
        let slope = (line.end.z - line.start.z) / run.max(SAME);
        let half = section.width / 2.0;
        let mut room = f64::MAX;
        for wall in &self.roof.walls {
            let Side::Eaves(eaves) = &wall.spec else {
                continue;
            };
            let top = eaves.height - self.rules.rafter.height / eaves.pitch.cos();
            // The stretch of the wall's outer face that lies under the timber. The timber is lowest over
            // one of its ends.
            let from = wall.from - foot;
            let (mut first, mut last) = (0.0_f64, wall.length);
            for (axis, low, high) in [(along, 0.0, run), (along.perp(), -half, half)] {
                let (place, step) = (axis.dot(from), axis.dot(wall.dir));
                if step.abs() > 1e-9 {
                    let ends = [(low - place) / step, (high - place) / step];
                    first = first.max(ends[0].min(ends[1]));
                    last = last.min(ends[0].max(ends[1]));
                } else if place < low || place > high {
                    last = f64::MIN;
                }
            }
            if first <= last {
                for at in [first, last] {
                    let place = along.dot(from + wall.dir * at);
                    room = room.min(line.start.z + slope * place - top);
                }
            }
        }
        let fits = (room / (1.0 + slope * slope).sqrt() - drop) / 10.0;
        let fits = (fits + 1e-6).floor() * 10.0;
        // Beside a wall that stands far higher there is no height that would fit.
        if (section.height / 2.0..section.height).contains(&fits) {
            fits
        } else {
            section.height
        }
    }

    /// What every timber covers in plan.
    fn plans(&self) -> Vec<Plan> {
        self.sticks.iter().map(Stick::plan).collect()
    }

    /// The part two timbers share in plan.
    fn common(plans: &[Plan], a: usize, b: usize) -> Option<Outline> {
        plans.get(a)?.shared(plans.get(b)?)
    }

    /// Adds a cut and redraws the timber.
    fn shape(&mut self, plans: &mut [Plan], stick: usize, cut: StickCut) -> Result<()> {
        self.push(stick, cut);
        if let Some(plan) = plans.get_mut(stick) {
            *plan = self.stick(stick)?.plan();
        }
        Ok(())
    }

    /// Cuts the lower of two level timbers under the ridge short where they meet. Where they lie side
    /// by side there is no room for it and it is left out.
    fn shorten(&mut self, plans: &mut [Plan], low: usize, high: usize) -> Result<()> {
        let gone = self.left_out.contains(&low) || self.left_out.contains(&high);
        if gone || Self::common(plans, low, high).is_none() {
            return Ok(());
        }
        let (own, other) = (self.stick(low)?, self.stick(high)?);
        let across = |cut: &StickCut| cut.plane.normal().truncate().dot(own.along()).abs() > 0.3;
        let cut = own.clear_of(other, high, CutReason::Junction);
        match cut.map(|(cut, _)| cut).filter(across) {
            Some(cut) => self.shape(plans, low, cut)?,
            None => self.left_out.push(low),
        }
        Ok(())
    }

    /// Cuts `guest` so that it keeps clear of `host`, if they meet. Where the guest runs past the end
    /// of the host it is the host that is cut.
    fn give_way(
        &mut self,
        plans: &mut [Plan],
        guest: usize,
        host: usize,
        reason: CutReason,
    ) -> Result<()> {
        if Self::common(plans, guest, host).is_none() {
            return Ok(());
        }
        self.part_at_contact(plans, guest, host, reason)
    }

    fn part_at_contact(
        &mut self,
        plans: &mut [Plan],
        guest: usize,
        host: usize,
        reason: CutReason,
    ) -> Result<()> {
        let (own, other) = (self.stick(guest)?, self.stick(host)?);
        // Beside a rafter that goes through, a hip rafter ends at its side. The sawn end of that lies in the
        // ridge: cut there, one of two hips would lose the tip that the other one leans against.
        let is_hip = matches!(own.role, Role::HipRafter | Role::RidgeHipRafter);
        let is_through = is_hip && other.role == Role::Rafter;
        let cut = if is_through {
            own.clear_beside(other, host, reason)
        } else {
            own.clear_of(other, host, reason)
        };
        let loss = |cut: &Option<(StickCut, f64)>| cut.as_ref().map_or(f64::MAX, |(_, lost)| *lost);
        if loss(&cut) > LONG_LOSS {
            let turned = other.clear_of(own, guest, reason);
            if loss(&turned) < loss(&cut) / 2.0 {
                return match turned {
                    Some((cut, _)) => self.shape(plans, host, cut),
                    None => Ok(()),
                };
            }
        }
        match cut {
            Some((cut, _)) => self.shape(plans, guest, cut),
            None => Ok(()),
        }
    }

    /// The level ridges with the surfaces on both sides.
    fn level_ridges(&self) -> Vec<(usize, Line, usize, usize)> {
        let lines = self.roof.lines.iter().enumerate();
        lines
            .filter(|(_, line)| is_level_ridge(self.roof, line))
            .filter_map(|(index, line)| Some((index, line.clone(), line.surface, line.other?)))
            .collect()
    }

    /// Cuts the ends of a timber along a ridge: at the edge of the roof or a wall, or square a
    /// little beyond the last rafter of a hipped ridge.
    /// `aside`: the ridges whose timber lies beside them, and where.
    fn end_along_ridge(
        &mut self,
        stick: usize,
        line: &Line,
        aside: &[(Line, DVec2)],
    ) -> Result<()> {
        let middle = ((line.start + line.end) / 2.0).truncate();
        let along = self.stick(stick)?.along();
        for node in [line.start, line.end] {
            let away = (node.truncate() - middle).normalize_or_zero();
            let end = if away.dot(along) > 0.0 {
                End::End
            } else {
                End::Start
            };
            let planes = self.edge_planes(node, middle)?;
            let ridges = self.roof.lines.iter().filter(|other| *other != line);
            let ridges = ridges.filter(|other| is_level_ridge(self.roof, other));
            let others = neighbours(-away, node, ridges);
            // The middle of the timber along the ridge that leaves the node this way.
            let place = |way: DVec2| {
                let from = |ridge: &Line| {
                    let end = [ridge.start, ridge.end].into_iter();
                    let end = end.max_by(|a, b| a.distance(node).total_cmp(&b.distance(node)));
                    end.map(|end| (end - node).truncate().normalize_or_zero())
                };
                let mut known = aside.iter().filter(|(ridge, _)| ends_at(ridge, node));
                let own = known.find(|(r, _)| from(r).is_some_and(|d| d.distance(way) < 1e-6));
                own.map_or(DVec2::ZERO, |(_, by)| *by)
            };
            for other in &others {
                let normal = (*other + away).normalize_or_zero().extend(0.0);
                let (own, next) = (place(-away), place(*other));
                // Both timbers meet where their middles cross.
                let moved = if own == DVec2::ZERO && next == DVec2::ZERO {
                    None
                } else {
                    crossing(own, away, next, *other)
                };
                let at = node + moved.unwrap_or_default().extend(0.0);
                let plane = Plane::new(at, normal)?;
                self.cut(stick, plane, end, Link::None, CutReason::Mitre);
            }
            if planes.is_empty() && others.is_empty() {
                let hip_there = self.roof.lines.iter().any(|hip| {
                    matches!(hip.kind, LineKind::Hip | LineKind::RidgeHip) && ends_at(hip, node)
                });
                let beyond = if hip_there {
                    self.rules.rafter.width / 2.0
                } else {
                    0.0
                };
                let plane = Plane::new(node + (away * beyond).extend(0.0), away.extend(0.0))?;
                self.cut(stick, plane, end, Link::None, CutReason::Junction);
            }
            for plane in planes {
                self.cut(stick, plane, end, Link::None, CutReason::Verge);
            }
        }
        Ok(())
    }

    fn lay_boards(&mut self) -> Result<()> {
        let RidgeTimber::Board(section) = self.rules.ridge else {
            return Ok(());
        };
        for (index, line, first, second) in self.level_ridges() {
            let sides = (self.surface(first)?, self.surface(second)?);
            let steep = sides.0.pitch.max(sides.1.pitch).tan();
            let (x, y) = (eaves_direction(sides.0), sides.0.uphill);
            // Its upper edges lie in the roof surfaces.
            let top = line.start.z - section.width / 2.0 * steep;
            let corner = line.start.truncate() - y * section.width / 2.0;
            let origin = corner.extend(top - section.height);
            let stick = self.add(Stick {
                key: self.key(What::RidgeBoard, first, Some(second))?,
                role: Role::RidgeBoard,
                section,
                surfaces: (first, Some(second)),
                frame: Frame::new(origin, x.extend(0.0), y.extend(0.0))?,
                cuts: Vec::new(),
            })?;
            self.end_along_ridge(stick, &line, &[])?;
            self.boards.push(Under { stick, line: index });
        }
        let mut order = Vec::new();
        for board in &self.boards {
            order.push((self.stick(board.stick)?.frame.origin().z, board.stick, ()));
        }
        by_size(&mut order);
        let mut plans = self.plans();
        for (place, (_, low, _)) in order.iter().enumerate() {
            for (_, high, _) in order.iter().skip(place + 1) {
                self.shorten(&mut plans, *low, *high)?;
            }
        }
        self.boards
            .retain(|board| !self.left_out.contains(&board.stick));
        let boards: Vec<usize> = self.boards.iter().map(|board| board.stick).collect();
        let hips: Vec<usize> = self.hips.iter().map(|hip| hip.stick).collect();
        for board in boards {
            for hip in &hips {
                self.give_way(&mut plans, *hip, board, CutReason::Ridge)?;
            }
        }
        Ok(())
    }

    // Rafters

    fn lay_rafters(&mut self, joints: &[Joint], kept: Option<Kept>) -> Result<()> {
        let spreads = spreads(self.roof, self.rules, joints, kept)?;
        for (number, spread) in spreads.into_iter().enumerate() {
            self.count_stations(number, &spread)?;
            for surface in &spread.surfaces {
                let across = eaves_direction(self.surface(*surface)?);
                let sign = across.dot(spread.dir).signum();
                let own: Vec<&Stand> = spread.places_on(*surface).collect();
                let places = own.iter().map(|place| (place.at * sign, place.row));
                let places: Vec<(f64, Row)> = places.collect();
                let laid = self.around_dormers(*surface, &places)?;
                for ((place, (usual, row)), at) in own.iter().zip(&places).zip(laid) {
                    let Some(at) = at else {
                        continue;
                    };
                    let place = (number, place.number);
                    // One that moved has none opposite.
                    let spot = (at == *usual).then_some(Spot { place, row: *row });
                    self.lay_row(*surface, (at, What::Rafter(*row)), spot)?;
                }
            }
        }
        self.lay_under_cheeks()?;
        self.double_trimmers()?;
        self.pair_rafters()
    }

    /// Lays the rafters at one place along the eaves; more than one where the surface ends and goes on.
    /// False if there is none.
    pub fn lay_row(
        &mut self,
        surface: usize,
        (at, what): (f64, What),
        spot: Option<Spot>,
    ) -> Result<bool> {
        let slope = self.surface(surface)?;
        let (across, along) = (eaves_direction(slope), slope.uphill);
        let half = self.rules.rafter.width / 2.0;
        let edges = straight_edges(self.roof, surface, across);
        let beside = edges
            .iter()
            .filter(|(edge, ..)| (edge - at).abs() < half - 0.05);
        let beside: Vec<(f64, f64)> = beside
            .map(|(_, _, line)| {
                (
                    along.dot(line.start.truncate()),
                    along.dot(line.end.truncate()),
                )
            })
            .collect();
        let mut is_laid = false;
        for chord in chords(self.roof, surface, (across, along), at) {
            // It would stand out over a verge or into a wall beside its place.
            let sticks_out = beside
                .iter()
                .any(|(a, b)| a.max(*b).min(chord.to) - a.min(*b).max(chord.from) > 10.0);
            if chord.to - chord.from > 1.0 && !sticks_out {
                let stick = self.lay_rafter(surface, (at, what), chord)?;
                self.rafters.push(Rafter {
                    stick,
                    surface,
                    spot,
                    chord,
                    foot: chord.from,
                    stops: false,
                    on_roof: false,
                });
                is_laid = true;
            }
        }
        Ok(is_laid)
    }

    fn lay_rafter(&mut self, index: usize, (at, what): (f64, What), chord: Chord) -> Result<usize> {
        let surface = self.surface(index)?;
        let (eaves, up) = (eaves_direction(surface), surface.uphill);
        let place = |along: f64| {
            let point = eaves * at + up * along;
            point.extend(surface.height_at(point))
        };
        let section = self.rules.rafter;
        let (foot, head) = (place(chord.from), place(chord.to));
        let x = (up * surface.pitch.cos()).extend(surface.pitch.sin());
        let down = surface.normal() * -section.height;
        let origin = foot + (eaves * section.width / 2.0).extend(0.0) + down;
        let frame = Frame::new(origin, x, (-eaves).extend(0.0))?;
        let first = self.line(chord.first)?.clone();
        let last = self.line(chord.last)?.clone();
        let role = match (is_hip_like(first.kind), is_hip_like(last.kind)) {
            (false, false) => Role::Rafter,
            (false, true) => Role::HipJack,
            (true, false) => Role::ValleyJack,
            (true, true) => Role::CrippleJack,
        };
        let stick = self.add(Stick {
            key: self.key(what, index, None)?,
            role,
            section,
            surfaces: (index, None),
            frame,
            cuts: Vec::new(),
        })?;
        let middle = ((foot + head) / 2.0).truncate();
        if first.kind == LineKind::Eaves {
            let plumb = Plane::new(foot, (-up).extend(0.0))?;
            let planes = match self.rules.eaves_cut {
                EavesCut::Plumb => vec![plumb],
                EavesCut::Square => vec![Plane::new(foot, -x)?],
                EavesCut::Level => vec![Plane::new(foot, DVec3::NEG_Z)?],
                EavesCut::PlumbLevel { face } => {
                    vec![plumb, Plane::new(foot - DVec3::Z * face, DVec3::NEG_Z)?]
                }
            };
            for plane in planes {
                self.cut(stick, plane, End::Start, Link::None, CutReason::Eaves);
            }
        } else {
            self.cut_at_line(stick, chord.first, middle, End::Start)?;
        }
        self.cut_at_line(stick, chord.last, middle, End::End)?;
        Ok(stick)
    }

    /// Ends a rafter at a line of the roof: at the side of the timber under it, or on the line.
    fn cut_at_line(&mut self, stick: usize, index: usize, middle: DVec2, end: End) -> Result<()> {
        let line = self.line(index)?;
        let dir = (line.end - line.start).truncate();
        let start = line.start.truncate();
        let reason = match line.kind {
            LineKind::Ridge | LineKind::TopEdge => CutReason::Ridge,
            LineKind::Break => CutReason::Break,
            LineKind::Wall => CutReason::Wall,
            LineKind::Verge | LineKind::Eaves => CutReason::Verge,
            LineKind::Hip | LineKind::RidgeHip | LineKind::Valley => CutReason::Jack,
        };
        let height = line.start.z;
        let mut unders = self.hips.iter().chain(&self.boards);
        // The point to keep lies beside the timber, even where the rafter hardly reaches it.
        let (point, keep, link) = match unders.find(|under| under.line == index) {
            None => (start, middle, Link::None),
            Some(under) => {
                let host = self.stick(under.stick)?;
                let corner = host.frame.origin().truncate();
                let across = host.frame.y().truncate();
                let (point, away, face) = if across.dot(middle - start) > 0.0 {
                    (corner + across * host.section.width, across, Face::YMax)
                } else {
                    (corner, -across, Face::YMin)
                };
                let host = under.stick;
                (point, point + away, Link::Side { host, face })
            }
        };
        let plane = upright(point, dir, height, keep)?;
        self.cut(stick, plane, end, link, reason);
        Ok(())
    }

    /// The rafters that stand opposite each other at a level ridge.
    fn pairs(&self) -> Result<Vec<(usize, usize)>> {
        let mut waiting: BTreeMap<(usize, (usize, usize)), usize> = BTreeMap::new();
        let mut out = Vec::new();
        for (index, rafter) in self.rafters.iter().enumerate() {
            let Some(spot) = rafter.spot.filter(|_| !rafter.stops) else {
                continue;
            };
            if is_level_ridge(self.roof, self.line(rafter.chord.last)?) {
                let place = (rafter.chord.last, spot.place);
                match waiting.remove(&place) {
                    Some(first) => out.push((first, index)),
                    None => {
                        waiting.insert(place, index);
                    }
                }
            }
        }
        Ok(out)
    }

    /// Where the axis plane of a rafter meets the ridge, in plan.
    fn apex(&self, rafter: &Rafter) -> Result<DVec2> {
        let surface = self.surface(rafter.surface)?;
        let corner = self.stick(rafter.stick)?.frame.origin().truncate();
        let eaves = eaves_direction(surface);
        let at = eaves.dot(corner) - self.rules.rafter.width / 2.0;
        Ok(eaves * at + surface.uphill * rafter.chord.to)
    }

    /// Rafters that meet at a ridge without a board lean against each other. Under unequal pitches both keep
    /// their plumb cut on the ridge: the joint of a pair would cut them on the plane that halves their angle.
    fn pair_rafters(&mut self) -> Result<()> {
        if matches!(self.rules.ridge, RidgeTimber::Board(_)) {
            return Ok(());
        }
        for (first, second) in self.pairs()? {
            let (Some(first), Some(second)) = (self.rafters.get(first), self.rafters.get(second))
            else {
                continue;
            };
            let pitches = [first, second].map(|rafter| self.surface(rafter.surface));
            let [one, other] = pitches;
            if (one?.pitch.tan() - other?.pitch.tan()).abs() > SAME_PITCH {
                continue;
            }
            let (a, b) = (first.stick, second.stick);
            let height = self.line(first.chord.last)?.start.z;
            let apex = self.apex(first)?.extend(height);
            let facing = self.stick(a)?.frame.x() - self.stick(b)?.frame.x();
            for (stick, other, normal) in [(a, b, facing), (b, a, -facing)] {
                if let Some(stick) = self.sticks.get_mut(stick) {
                    stick.cuts.retain(|cut| cut.reason != CutReason::Ridge);
                }
                let plane = Plane::new(apex, normal)?;
                let link = Link::Pair { other };
                self.cut(stick, plane, End::End, link, CutReason::Ridge);
            }
        }
        Ok(())
    }

    // Clearing the junctions

    fn keep_clear(&mut self, heads: &[(usize, usize)]) -> Result<()> {
        for index in 0..self.sticks.len() {
            if !self.left_out.contains(&index) {
                self.trim_to_edges(index)?;
            }
        }
        let mut plans = self.plans();
        let hips: Vec<(usize, usize)> = self.hips.iter().map(|h| (h.stick, h.line)).collect();
        let rafters: Vec<usize> = self.rafters.iter().map(|rafter| rafter.stick).collect();
        for board in self
            .boards
            .iter()
            .map(|board| board.stick)
            .collect::<Vec<_>>()
        {
            for rafter in &rafters {
                self.give_way(&mut plans, *rafter, board, CutReason::Ridge)?;
            }
        }
        // First the feet of hip and valley rafters, then the rafters that go through at the top,
        // then the jack rafters.
        for step in 0..3 {
            if step == 2 {
                // At a short ridge a through pair can separate two heads completely.
                // Only their remaining wood can cut each other, before fitting the jacks.
                for &(short, long) in heads {
                    if !self.left_out.contains(&short) && !self.left_out.contains(&long) {
                        self.give_way(&mut plans, short, long, CutReason::Junction)?;
                    }
                }
            }
            for (hip, line) in &hips {
                let line = self.line(*line)?.clone();
                let is_hip = matches!(line.kind, LineKind::Hip | LineKind::RidgeHip);
                for rafter in &rafters {
                    let Some((a, b)) = plans.get(*hip).zip(plans.get(*rafter)) else {
                        continue;
                    };
                    if a.apart(b) {
                        continue;
                    }
                    let role = self.stick(*rafter)?.role;
                    let through = step == 1 && is_hip && role == Role::Rafter;
                    let common = if through {
                        a.intersection(b)
                    } else {
                        a.shared(b)
                    };
                    let Some(common) = common else { continue };
                    let middle = middle_of(&common);
                    let jack = matches!(role, Role::HipJack | Role::CrippleJack);
                    let (guest, host) = match (step, jack, at_foot(&line, middle)) {
                        (0, false, true) | (2, true, _) => (*rafter, *hip),
                        (1, false, false) => (*hip, *rafter),
                        _ => continue,
                    };
                    if through
                        && let Some(mitre) =
                            self.stick(*rafter)?.against_mitre(self.stick(*hip)?, b)
                    {
                        let cut = StickCut {
                            plane: Plane::new(mitre.origin(), -mitre.normal())?,
                            end: End::End,
                            link: Link::None,
                            reason: CutReason::Junction,
                        };
                        self.shape(&mut plans, *rafter, cut)?;
                    } else {
                        self.part_at_contact(&mut plans, guest, host, CutReason::Junction)?;
                    }
                }
            }
        }
        self.part_rafters(&mut plans)?;
        self.bevel(&plans)
    }

    /// Rafters of different surfaces that meet: two that go through are mitred on the line between
    /// their surfaces, a jack rafter gives way to one that goes through.
    fn part_rafters(&mut self, plans: &mut [Plan]) -> Result<()> {
        for i in 0..self.rafters.len() {
            for j in i + 1..self.rafters.len() {
                let (Some(a), Some(b)) = (self.rafters.get(i), self.rafters.get(j)) else {
                    continue;
                };
                let Some(common) = Self::common(plans, a.stick, b.stick) else {
                    continue;
                };
                let (a, b, surfaces) = (a.stick, b.stick, (a.surface, b.surface));
                if surfaces.0 == surfaces.1 {
                    // Two pieces of one rafter on both sides of an inner corner.
                    self.give_way(plans, b, a, CutReason::Junction)?;
                    continue;
                }
                let (role_a, role_b) = (self.stick(a)?.role, self.stick(b)?.role);
                match (role_a == Role::Rafter, role_b == Role::Rafter) {
                    (true, false) => self.give_way(plans, b, a, CutReason::Junction)?,
                    (false, true) => self.give_way(plans, a, b, CutReason::Junction)?,
                    _ => self.mitre_rafters(plans, (a, b), surfaces, middle_of(&common))?,
                }
            }
        }
        Ok(())
    }

    fn mitre_rafters(
        &mut self,
        plans: &mut [Plan],
        (a, b): (usize, usize),
        surfaces: (usize, usize),
        meeting: DVec2,
    ) -> Result<()> {
        let centre = |stick: usize| plans.get(stick).map(|plan| middle_of(&plan.outline));
        let (Some(centre_a), Some(centre_b)) = (centre(a), centre(b)) else {
            return Ok(());
        };
        let between = self.roof.lines.iter().find(|line| {
            line.other.is_some_and(|other| {
                (line.surface, other) == surfaces || (other, line.surface) == surfaces
            })
        });
        let away = |centre: DVec2| (centre - meeting).normalize_or_zero();
        let (point, dir) = between.map_or(
            (meeting, (away(centre_a) - away(centre_b)).perp()),
            |line| (line.start.truncate(), (line.end - line.start).truncate()),
        );
        for (stick, keep) in [(a, centre_a), (b, centre_b)] {
            let frame = self.stick(stick)?.frame;
            let plane = upright(point, dir, frame.origin().z, keep)?;
            let end = if plane.normal().dot(frame.x()) > 0.0 {
                End::End
            } else {
                End::Start
            };
            let (link, reason) = (Link::None, CutReason::Junction);
            self.shape(
                plans,
                stick,
                StickCut {
                    plane,
                    end,
                    link,
                    reason,
                },
            )?;
        }
        Ok(())
    }

    /// Ends of timbers reach a little into the next surface: a rafter at the end of a hipped ridge
    /// over the hip, a valley rafter over the ridge. There their tops are cut down to that surface.
    fn bevel(&mut self, plans: &[Plan]) -> Result<()> {
        let polygons = self.roof.surfaces.iter().map(|surface| &surface.polygon);
        let covers =
            polygons.map(|p| Plan::new(p.iter().map(|corner| corner.truncate()).collect()));
        let covers: Vec<Plan> = covers.collect();
        for (index, plan) in plans.iter().enumerate() {
            let stick = self.stick(index)?;
            let own = [Some(stick.surfaces.0), stick.surfaces.1];
            let sides = own.iter().flatten().map(|index| self.surface(*index));
            let sides = sides.collect::<Result<Vec<_>>>()?;
            let (base, x) = (stick.frame.origin(), stick.frame.x());
            let level = base.z + stick.frame.z().z * stick.section.height;
            let top = |p: DVec2| match stick.role {
                // Flat on top, along its line.
                Role::ValleyRafter | Role::RidgeBoard => {
                    let corner = base + stick.frame.z() * stick.section.height;
                    let along = stick.along();
                    let slope = x.z / x.truncate().length().max(1e-9);
                    level + (p - corner.truncate()).dot(along) * slope
                }
                _ => sides.iter().fold(f64::MAX, |z, s| z.min(s.height_at(p))),
            };
            // A little inside, so that touching a wall or verge is no standing out.
            let (inside_by, least) = match stick.role {
                Role::HipRafter | Role::RidgeHipRafter => HIP_STANDS_OUT,
                _ => STANDS_OUT,
            };
            let within = shrunk(&plan.outline, inside_by);
            let nexts = within.iter().cycle().skip(1);
            let border: Vec<DVec2> = within
                .iter()
                .zip(nexts)
                .flat_map(|(a, b)| (0..8).map(|k| *a + (*b - *a) * (f64::from(k) / 8.0)))
                .collect();
            let middle = middle_of(&plan.outline);
            let mut planes = Vec::new();
            let surfaces = self.roof.surfaces.iter().zip(&covers).enumerate();
            for (other, (surface, _)) in surfaces.filter(|(_, (_, cover))| !cover.apart(plan)) {
                let below = |p: DVec2| surface.height_at(p) < top(p) - least;
                let stands_out = |p: &DVec2| below(*p) && inside(&surface.polygon, *p);
                if !own.contains(&Some(other)) && !below(middle) && border.iter().any(stands_out) {
                    let corner = surface.polygon.first().ok_or(RoofError::Unsolved)?;
                    planes.push(Plane::new(*corner, surface.normal())?);
                }
            }
            for plane in planes {
                let end = if plane.normal().dot(x) > 0.0 {
                    End::End
                } else {
                    End::Start
                };
                self.cut(index, plane, end, Link::None, CutReason::Backing);
            }
        }
        Ok(())
    }

    /// Cuts what reaches over the edge of the roof, through a wall or, from a rafter, over a ridge
    /// beside the end of the timber.
    fn trim_to_edges(&mut self, index: usize) -> Result<()> {
        let stick = self.stick(index)?;
        let (mut plan, x) = (stick.plan(), stick.frame.x());
        let (middle, height) = (middle_of(&plan.outline), stick.frame.origin().z);
        let edges = self.roof.edges.iter();
        let edges = edges.flat_map(|edge| {
            edge.iter()
                .copied()
                .zip(edge.iter().copied().cycle().skip(1))
        });
        let surface = stick.surfaces.0;
        let level = x.z.abs() < 1e-9;
        let rafter = !level && stick.surfaces.1.is_none();
        let beside = |line: &&Line| match line.kind {
            LineKind::Wall => true,
            LineKind::Ridge => rafter && (line.surface == surface || line.other == Some(surface)),
            _ => false,
        };
        let walls = self.roof.lines.iter().filter(beside);
        let walls = walls.map(|line| (line.start.truncate(), line.end.truncate()));
        let mut planes = Vec::new();
        let mut at_corner = false;
        for (from, to) in edges.chain(walls) {
            if plan.apart(&Plan::new(vec![from, to])) || !passes(&plan.outline, from, to) {
                continue;
            }
            let plane = upright(from, to - from, height, middle)?;
            let outward = plane.normal().truncate();
            // A purlin is not sawn lengthwise.
            let crosses = !level || outward.dot(stick.along()).abs() > 0.1;
            let beyond = polygon_area(&clip(&plan.outline, from, -outward));
            if crosses && beyond > 10.0 {
                planes.push(plane);
                at_corner |= !level && beyond > LONG_LOSS * stick.section.width;
                plan = Plan::new(clip(&plan.outline, from, outward));
            }
        }
        for plane in planes {
            let end = if plane.normal().dot(x) > 0.0 {
                End::End
            } else {
                End::Start
            };
            self.cut(index, plane, end, Link::None, CutReason::Verge);
        }
        self.at_corners += usize::from(at_corner);
        Ok(())
    }

    // Purlins

    fn lay_purlins(&mut self) -> Result<()> {
        if let Some(section) = self.rules.plate {
            for (index, surface) in self.roof.surfaces.iter().enumerate() {
                let wall = surface.sides.first().and_then(|side| self.wall(*side));
                if let Some(wall) = wall.filter(|_| surface.band == 0) {
                    let at = surface.uphill.dot(wall.from);
                    self.lay_purlin(index, at, section, What::Plate)?;
                }
            }
        }
        for (number, place) in (0..).zip(&self.rules.middle_purlins) {
            self.lay_middle_purlins(number, *place)?;
        }
        let mut upper: Vec<(usize, f64)> = Vec::new();
        let breaks = self.roof.lines.iter().filter(|l| l.kind == LineKind::Break);
        for line in breaks {
            let Some(other) = line.other else { continue };
            let bands = (self.surface(line.surface)?.band, self.surface(other)?.band);
            let above = if bands.0 > bands.1 {
                line.surface
            } else {
                other
            };
            if !upper.iter().any(|(surface, _)| *surface == above) {
                let at = self.surface(above)?.uphill.dot(line.start.truncate());
                upper.push((above, at));
            }
        }
        for (surface, at) in upper {
            self.lay_purlin(surface, at, self.rules.purlin, What::BreakPurlin)?;
        }
        if let RidgeTimber::Purlin(section) = self.rules.ridge {
            self.lay_ridge_purlins(section)?;
            self.lay_top_purlins(section)?;
        }
        self.join_purlins()?;
        for purlin in self
            .purlins
            .iter()
            .map(|purlin| purlin.stick)
            .collect::<Vec<_>>()
        {
            self.trim_to_edges(purlin)?;
        }

        Ok(())
    }

    /// The upright distance from the top of a purlin to the roof surface over its outer edge.
    fn above_purlin(&self, surface: &Surface, width: f64) -> f64 {
        let depth = self.rules.birdsmouth_on(width, surface.pitch);
        (self.rules.rafter.height - depth) / surface.pitch.cos()
    }

    fn lay_middle_purlins(&mut self, number: u32, place: PurlinPlace) -> Result<()> {
        let section = self.rules.purlin;
        let mut laid = false;
        for (index, surface) in self.roof.surfaces.iter().enumerate() {
            let side = surface.sides.first().copied();
            let spec = side.and_then(|side| self.wall(side)).map(|wall| &wall.spec);
            let (Some(Side::Eaves(eaves)), Some(corner)) = (spec, surface.polygon.first()) else {
                continue;
            };
            let top = self.top_over_walls(side);
            let height = match place {
                PurlinPlace::Top(top) => top + self.above_purlin(surface, section.width),
                PurlinPlace::Share(share) => eaves.height + share * (top - eaves.height),
            };
            let heights = surface.polygon.iter().map(|corner| corner.z);
            let (low, high) = heights.fold((f64::MAX, f64::MIN), |(l, h), z| (l.min(z), h.max(z)));
            if height > low.max(eaves.height) + 1.0 && height < high - 1.0 {
                let at = surface.uphill.dot(corner.truncate())
                    + (height - corner.z) / surface.pitch.tan();
                laid |= self.lay_purlin(index, at, section, What::MiddlePurlin(number))?;
            }
        }
        if !laid {
            self.no_room = true;
        }
        Ok(())
    }

    /// The highest place of a side over the walls. The overhang at the upper edge of a lean-to does not count:
    /// there it is the wall under that edge.
    fn top_over_walls(&self, side: Option<usize>) -> f64 {
        // On a shed the highest wall corner decides, even if the high side slopes
        // and is therefore a verge, not a level TopEdge. Above a break, use a
        // band's plane only as far as the band runs.
        let shed = self
            .roof
            .surfaces
            .iter()
            .all(|surface| surface.sides.first().copied() == side);
        let surfaces = self.roof.surfaces.iter().enumerate();
        let own = surfaces.filter(|(_, other)| other.sides.first().copied() == side);
        let mut top = f64::MIN;
        for (index, surface) in own {
            if shed {
                let walls = self
                    .roof
                    .walls
                    .iter()
                    .map(|wall| surface.height_at(wall.from));
                let limit = walls.fold(f64::MIN, f64::max);
                let heights = surface.polygon.iter().map(|corner| corner.z);
                if heights.clone().any(|z| z <= limit) {
                    top = top.max(heights.fold(f64::MIN, f64::max).min(limit));
                }
                continue;
            }
            let lines = self.roof.lines.iter();
            let edges = lines.filter(|l| l.kind == LineKind::TopEdge && l.surface == index);
            let edges = edges.filter_map(|l| Some((l, self.wall(l.plumb_side?)?)));
            let edges: Vec<(&Line, &Wall)> = edges.collect();
            let is_edge = |corner: &DVec3| edges.iter().any(|(line, _)| ends_at(line, *corner));
            let corners = surface.polygon.iter().filter(|corner| !is_edge(corner));
            let walls = edges.iter().flat_map(|(_, wall)| {
                [wall.from, wall.from + wall.dir * wall.length].map(|end| surface.height_at(end))
            });
            top = corners
                .map(|corner| corner.z)
                .chain(walls)
                .fold(top, f64::max);
        }
        top
    }

    /// A level purlin under a surface, its outer face where `uphill . p = at`. False if there is no
    /// room for it.
    fn lay_purlin(&mut self, index: usize, at: f64, section: Section, what: What) -> Result<bool> {
        let role = match what {
            What::Plate => Role::WallPlate,
            What::RidgePurlin => Role::RidgePurlin,
            _ => Role::MiddlePurlin,
        };
        let surface = self.surface(index)?;
        let (eaves, up) = (eaves_direction(surface), surface.uphill);
        let top = surface.height_at(up * at) - self.above_purlin(surface, section.width);
        // Looked at a little further up, where the surface surely is.
        let outer = chords_beside(self.roof, index, (up, eaves), at, at + 0.05);
        let mut pieces: Vec<(Chord, Option<Chord>)> = Vec::new();
        if role == Role::MiddlePurlin {
            // Right under a ridge it would run on under the rafters of the other side, so its inner
            // face counts as well.
            let far = at + section.width;
            let inner = chords_beside(self.roof, index, (up, eaves), far, far - 0.05);
            for chord in outer {
                let common = |b: &&Chord| b.to.min(chord.to) - b.from.max(chord.from);
                let behind = inner.iter().filter(|b| common(b) >= section.width);
                pieces.extend(behind.map(|b| (chord, Some(*b))));
            }
        } else {
            let long = |chord: &Chord| chord.to - chord.from >= section.width;
            pieces.extend(outer.into_iter().filter(long).map(|chord| (chord, None)));
        }
        let laid = !pieces.is_empty();
        for (chord, behind) in pieces {
            let corner = eaves * chord.from + up * at;
            let origin = corner.extend(top - section.height);
            let stick = self.add(Stick {
                key: self.key(what, index, None)?,
                role,
                section,
                surfaces: (index, None),
                frame: Frame::new(origin, eaves.extend(0.0), up.extend(0.0))?,
                cuts: Vec::new(),
            })?;
            let mut middle = eaves * ((chord.from + chord.to) / 2.0) + up * at;
            let mut open = Vec::new();
            if let Some(behind) = behind {
                middle = eaves * ((behind.from + behind.to) / 2.0) + up * (at + section.width);
                let ends = [
                    (End::Start, chord.first, behind.first, behind.from),
                    (End::End, chord.last, behind.last, behind.to),
                ];
                for (end, own, line, place) in ends {
                    if line != own {
                        self.end_purlin_inside(stick, end, line, (eaves, place), middle)?;
                    }
                }
            }
            for (end, line) in [(End::Start, chord.first), (End::End, chord.last)] {
                let limit = self.line(line)?;
                if is_hip_like(limit.kind) {
                    open.push((end, line));
                    continue;
                }
                let mut from = limit.start.truncate();
                let mut dir = (limit.end - limit.start).truncate();
                // Beside a side that has its own eaves further up, the purlin ends on the wall.
                let wall = limit.plumb_side.and_then(|side| self.wall(side));
                if let Some(wall) = wall.filter(|wall| matches!(wall.spec, Side::Eaves(_))) {
                    (from, dir) = (wall.from, wall.dir);
                }
                let reason = if limit.kind == LineKind::Wall {
                    CutReason::Wall
                } else {
                    CutReason::Verge
                };
                let plane = upright(from, dir, top, middle)?;
                self.cut(stick, plane, end, Link::None, reason);
            }
            self.purlins.push(Purlin {
                stick,
                top,
                carries: vec![Carries {
                    surface: index,
                    at,
                    width: section.width,
                    heel: Face::YMin,
                }],
                open,
            });
        }
        Ok(laid)
    }

    /// Ends a purlin where its inner face leaves the surface sooner than the outer one: square at a
    /// ridge, along any other line.
    fn end_purlin_inside(
        &mut self,
        stick: usize,
        end: End,
        line: usize,
        (eaves, place): (DVec2, f64),
        middle: DVec2,
    ) -> Result<()> {
        let line = self.line(line)?;
        let height = self.stick(stick)?.frame.origin().z;
        let plane = match line.kind {
            LineKind::Ridge => {
                let point = middle + eaves * (place - eaves.dot(middle));
                upright(point, eaves.perp(), height, middle)?
            }
            _ => {
                let dir = (line.end - line.start).truncate();
                upright(line.start.truncate(), dir, height, middle)?
            }
        };
        self.cut(stick, plane, end, Link::None, CutReason::Junction);
        Ok(())
    }

    /// The purlin under the upper edge of a surface that has none behind it.
    fn lay_top_purlins(&mut self, section: Section) -> Result<()> {
        let mut tops: Vec<(usize, f64)> = Vec::new();
        for line in self
            .roof
            .lines
            .iter()
            .filter(|l| l.kind == LineKind::TopEdge)
        {
            if tops.iter().any(|(surface, _)| *surface == line.surface) {
                continue;
            }
            // Its outer face stands over the wall, not at the edge of the overhang.
            let wall = line.plumb_side.and_then(|side| self.wall(side));
            let point = wall.map_or(line.start.truncate(), |wall| wall.from);
            let at = self.surface(line.surface)?.uphill.dot(point) - section.width;
            tops.push((line.surface, at));
        }
        for (surface, at) in tops {
            self.lay_purlin(surface, at, section, What::RidgePurlin)?;
        }
        Ok(())
    }

    fn lay_ridge_purlins(&mut self, section: Section) -> Result<()> {
        let sloping =
            |line: &Line| line.kind == LineKind::Ridge && !is_level_ridge(self.roof, line);
        if self.roof.lines.iter().any(sloping) {
            self.notes.push(Note::SlopingRidge);
        }
        let half = section.width / 2.0;
        let mut ridges = Vec::new();
        let mut short: BTreeMap<usize, f64> = BTreeMap::new();
        // Of several ridges the one that needs most.
        let mut width = Some(0.0);
        for (_, line, first, second) in self.level_ridges() {
            let pair = [self.surface(first)?, self.surface(second)?];
            let seats = self.ridge_seats(pair, section.width);
            for (surface, seat) in pair.iter().zip(&seats.seats) {
                if let Some(side) = surface.sides.first().filter(|_| !seat.is_enough()) {
                    let least = short.entry(*side).or_insert(seat.length);
                    *least = least.min(seat.length);
                }
            }
            if !seats.seats.iter().all(|seat| seat.is_enough()) {
                width = width.zip(seats.wider).map(|(a, b): (f64, f64)| a.max(b));
            }
            let aside = pair[0].uphill * seats.aside;
            ridges.push(((line, aside), (first, second), seats));
        }
        let aside: Vec<(Line, DVec2)> = ridges.iter().map(|(ridge, ..)| ridge.clone()).collect();
        for ((line, by), (first, second), seats) in ridges {
            let top = line.start.z - seats.below;
            let mut carries = Vec::new();
            let sides = [(first, Face::YMin), (second, Face::YMax)];
            for ((index, heel), seat) in sides.into_iter().zip(seats.seats) {
                if seat.length > 0.0 {
                    carries.push(Carries {
                        surface: index,
                        at: self.surface(index)?.uphill.dot(line.start.truncate()) - seat.reach,
                        width: seat.reach,
                        heel,
                    });
                }
            }
            let surface = self.surface(first)?;
            let (x, y) = (eaves_direction(surface), surface.uphill);
            let corner = line.start.truncate() + by - y * half;
            let origin = corner.extend(top - section.height);
            let stick = self.add(Stick {
                key: self.key(What::RidgePurlin, first, Some(second))?,
                role: Role::RidgePurlin,
                section,
                surfaces: (first, Some(second)),
                frame: Frame::new(origin, x.extend(0.0), y.extend(0.0))?,
                cuts: Vec::new(),
            })?;
            self.end_along_ridge(stick, &line, &aside)?;
            self.purlins.push(Purlin {
                stick,
                top,
                carries,
                open: Vec::new(),
            });
        }
        if !short.is_empty() {
            let seats = short.into_iter().collect();
            self.notes.push(Note::ShortSeats { seats, width });
        }
        Ok(())
    }

    /// Where the purlin under a ridge lies: where both sides have seats of [`LEAST_SEAT`], see
    /// [`Builder::under_both`]. If there is no such place it carries the flatter rafters alone, over its whole
    /// width and with their usual birdsmouth; its face lies in the plumb cut of the steeper ones. Between equal
    /// pitches it stays in the middle even so.
    fn ridge_seats(&self, pair: [&Surface; 2], width: f64) -> RidgeSeats {
        let [first, second] = pair;
        let is_first_flat = first.pitch <= second.pitch;
        let (flat, steep) = if is_first_flat {
            (first, second)
        } else {
            (second, first)
        };
        let place = self.under_both((flat, steep), width);
        let mut wider = None;
        let place = place.unwrap_or_else(|| {
            let widths = (1..=WIDEST / WIDTH_STEP).map(|n| f64::from(n * WIDTH_STEP));
            let mut widths = widths.filter(|wide| *wide > width);
            wider = widths.find(|wide| self.under_both((flat, steep), *wide).is_some());
            if (steep.pitch.tan() - flat.pitch.tan()).abs() < SAME_PITCH {
                return self.ridge_place((flat, steep), width, 0.0);
            }
            let below = self.below_ridge(flat, width);
            let none = Seat {
                reach: 0.0,
                length: 0.0,
            };
            Place {
                by: width / 2.0,
                below,
                on_flat: self.ridge_seat(flat, width, below),
                on_steep: none,
            }
        });
        let (aside, seats) = if is_first_flat {
            (-place.by, [place.on_flat, place.on_steep])
        } else {
            (place.by, [place.on_steep, place.on_flat])
        };
        RidgeSeats {
            aside,
            below: place.below,
            seats,
            wider,
        }
    }

    /// The place of a ridge purlin that gives both sides seats of [`LEAST_SEAT`]: in the middle, or else as near to it
    /// as possible on the flatter side. There it comes closer to the flatter rafters, which lie higher, while the
    /// steeper ones lose.
    fn under_both(&self, pair: (&Surface, &Surface), width: f64) -> Option<Place> {
        let at = |by: f64| self.ridge_place(pair, width, by);
        let (mut low, mut high) = (0.0, width / 2.0);
        if at(low).on_flat.is_enough() {
            high = low;
        }
        for _ in 0..60 {
            let middle = (low + high) / 2.0;
            if at(middle).on_flat.is_enough() {
                high = middle;
            } else {
                low = middle;
            }
        }
        let place = at(high);
        (place.on_flat.is_enough() && place.on_steep.is_enough()).then_some(place)
    }

    /// The flatter and the steeper surface over a ridge purlin that lies so far `by` the ridge, towards the flatter
    /// one, and as high as the usual birdsmouths of both allow.
    fn ridge_place(&self, (flat, steep): (&Surface, &Surface), width: f64, by: f64) -> Place {
        let (far, near) = (width / 2.0 + by, width / 2.0 - by);
        let below = self.below_ridge(flat, far);
        let below = below.max(self.below_ridge(steep, near));
        Place {
            by,
            below,
            on_flat: self.ridge_seat(flat, far, below),
            on_steep: self.ridge_seat(steep, near, below),
        }
    }

    /// From the ridge down to the top of a purlin that reaches out so far under a surface, if that alone counts.
    fn below_ridge(&self, surface: &Surface, reach: f64) -> f64 {
        reach * surface.pitch.tan() + self.above_purlin(surface, reach)
    }

    fn ridge_seat(&self, surface: &Surface, reach: f64, below: f64) -> Seat {
        let (tan, cos) = (surface.pitch.tan(), surface.pitch.cos());
        let cut = reach * tan + self.rules.rafter.height / cos - below;
        let is_notched = cut * cos > LEAST_NOTCH;
        let length = if is_notched {
            (cut / tan).min(reach)
        } else {
            0.0
        };
        Seat { reach, length }
    }

    /// Joins purlins of neighbouring surfaces at hips and valleys: lapped at right angles, mitred
    /// otherwise.
    fn join_purlins(&mut self) -> Result<()> {
        let mut ends: Vec<(usize, End, usize)> = Vec::new();
        for (index, purlin) in self.purlins.iter().enumerate() {
            ends.extend(purlin.open.iter().map(|(end, line)| (index, *end, *line)));
        }
        for (index, end, line_index) in &ends {
            let line = self.line(*line_index)?.clone();
            let (start, dir) = (line.start.truncate(), (line.end - line.start).truncate());
            let own = self.face(*index)?;
            let corner = crossing(own.from, own.inward.perp(), start, dir).unwrap_or(own.from);
            let mut partner: Option<(f64, usize)> = None;
            for (other, _, other_line) in &ends {
                if other == index || other_line != line_index {
                    continue;
                }
                let face = self.face(*other)?;
                let Some(there) = crossing(face.from, face.inward.perp(), start, dir) else {
                    continue;
                };
                let common = own.top.min(face.top) - own.bottom.max(face.bottom);
                let distance = there.distance(corner);
                // Off the hip one of them would lie under the rafters of the other surface.
                let meeting = crossing(own.from, own.inward.perp(), face.from, face.inward.perp());
                let off = |p: DVec2| dir.normalize_or_zero().perp_dot(p - start).abs();
                let plates = own.plate && face.plate;
                let on_line =
                    plates || meeting.is_some_and(|p| off(p) < self.rules.hip.width / 4.0);
                if common > 1.0
                    && on_line
                    && distance < 4.0 * (own.width + face.width)
                    && partner.is_none_or(|(nearest, _)| distance < nearest)
                {
                    partner = Some((distance, *other));
                }
            }
            let outward = match end {
                End::Start => own.inward.perp(),
                End::End => -own.inward.perp(),
            };
            let keep = corner - outward * 1.0e4;
            let mut plane = upright(start, dir, own.top, keep)?;
            if let Some((_, other_index)) = partner {
                let other = self.face(other_index)?;
                let along = other.inward.perp();
                let (inner, other_inner) = (own.inner(), other.inner());
                if own.inward.dot(other.inward).abs() < 1e-3 {
                    // Up to the far side of the other purlin.
                    let valley = line.kind == LineKind::Valley;
                    let far = if valley { other_inner } else { other.from };
                    plane = upright(far, along, own.top, keep)?;
                    let pair = (*index.min(&other_index), *index.max(&other_index));
                    if !self.laps.contains(&pair) {
                        self.laps.push(pair);
                    }
                } else if let (Some(a), Some(b)) = (
                    crossing(own.from, own.inward.perp(), other.from, along),
                    crossing(inner, own.inward.perp(), other_inner, along),
                ) && a.distance(b) > 1.0
                {
                    plane = upright(a, b - a, own.top, keep)?;
                }
            }
            self.cut(own.stick, plane, *end, Link::None, CutReason::Mitre);
        }
        self.part_purlins()
    }

    /// Where the ends of two ridges lie near each other their purlins would run into each other; the
    /// lower one gives way.
    fn part_purlins(&mut self) -> Result<()> {
        let mut order: Vec<(f64, usize, usize)> = Vec::new();
        for (index, purlin) in self.purlins.iter().enumerate() {
            order.push((purlin.top, purlin.stick, index));
        }
        by_size(&mut order);
        let mut plans = self.plans();
        for (place, (_, low, first)) in order.iter().enumerate() {
            for (_, high, second) in order.iter().skip(place + 1) {
                let pair = (*first.min(second), *first.max(second));
                if Self::common(&plans, *low, *high).is_none() || self.laps.contains(&pair) {
                    continue;
                }
                let (a, b) = (self.stick(*low)?, self.stick(*high)?);
                let ranges = a.range().zip(b.range());
                if ranges.is_some_and(|(x, y)| boxes_meet((a, x), (b, y))) {
                    self.shorten(&mut plans, *low, *high)?;
                }
            }
        }
        Ok(())
    }

    fn face(&self, purlin: usize) -> Result<OuterFace> {
        let purlin = self.purlins.get(purlin).ok_or(RoofError::Unsolved)?;
        let stick = self.stick(purlin.stick)?;
        Ok(OuterFace {
            stick: purlin.stick,
            from: stick.frame.origin().truncate(),
            inward: stick.frame.y().truncate(),
            width: stick.section.width,
            top: purlin.top,
            bottom: purlin.top - stick.section.height,
            plate: stick.role == Role::WallPlate,
        })
    }

    // Collar ties

    fn lay_ties(&mut self) -> Result<()> {
        let Some(ties) = self.rules.collar_ties else {
            return Ok(());
        };
        if let crate::TieLayout::New(kind) = ties.layout {
            return self.frame_stations(ties, kind);
        }
        let crate::TieHeight::Fixed(height) = ties.height else {
            return Err(RoofError::TieSupport);
        };
        let section = ties.section;
        let mut parted = 0;
        for (first, second) in self.pairs()? {
            let (Some(a), Some(b)) = (self.rafters.get(first), self.rafters.get(second)) else {
                continue;
            };
            let Some(spot) = a.spot else { continue };
            let what = What::CollarTie(spot.row);
            let key = self.key(what, a.surface, Some(b.surface))?;
            let ridge = self.line(a.chord.last)?.start.z;
            // How far from the ridge the underside of a rafter is at a height.
            let away = |rafter: &Rafter, height: f64| -> Result<f64> {
                let surface = self.surface(rafter.surface)?;
                let under = ridge - self.rules.rafter.height / surface.pitch.cos();
                Ok((under - height) / surface.pitch.tan())
            };
            let (low_a, low_b) = (away(a, height)?, away(b, height)?);
            let top = height + section.height;
            let (high_a, high_b) = (away(a, top)?, away(b, top)?);
            let is_there = low_a < a.chord.to - a.foot && low_b < b.chord.to - b.foot;
            if !is_there || high_a + high_b < section.height {
                continue;
            }
            let apex = self.apex(a)?;
            // Of a rafter that is parted, the piece at the height of the tie.
            let piece = |upper: &Rafter, low: f64, high: f64| {
                let place = |rafter: &Rafter| (rafter.surface, rafter.spot.map(|spot| spot.place));
                let (low, high) = (upper.chord.to - low, upper.chord.to - high);
                let mut pieces = self.rafters.iter().filter(|r| place(r) == place(upper));
                pieces.find(|r| r.chord.from < low && (!r.stops || high < r.chord.to))
            };
            let (Some(a), Some(b)) = (piece(a, low_a, high_a), piece(b, low_b, high_b)) else {
                parted += 1;
                continue;
            };
            let x = self.surface(a.surface)?.uphill;
            let y = x.perp();
            let origin = apex - x * low_a - y * section.width / 2.0;
            let hosts = [
                (a.stick, a.surface, apex - x * low_a, End::Start),
                (b.stick, b.surface, apex + x * low_b, End::End),
            ];
            let stick = self.add(Stick {
                key,
                role: Role::CollarTie,
                section,
                surfaces: (hosts[0].1, Some(hosts[1].1)),
                frame: Frame::new(origin.extend(height), x.extend(0.0), y.extend(0.0))?,
                cuts: Vec::new(),
            })?;
            for (host, surface, point, end) in hosts {
                let plane = Plane::new(point.extend(height), self.surface(surface)?.normal())?;
                let face = Face::ZMin;
                let link = Link::Side { host, face };
                self.cut(stick, plane, end, link, CutReason::Jack);
            }
            self.ties.push(stick);
        }
        if parted > 0 {
            self.notes.push(Note::NoTieAtOpening { count: parted });
        } else if self.ties.is_empty() {
            self.notes.push(Note::NoCollar);
        }
        Ok(())
    }
}

/// The outer face of a purlin as a line in plan.
#[derive(Clone, Copy)]
struct OuterFace {
    stick: usize,
    from: DVec2,
    inward: DVec2,
    width: f64,
    top: f64,
    bottom: f64,
    plate: bool,
}

impl OuterFace {
    fn inner(&self) -> DVec2 {
        self.from + self.inward * self.width
    }
}

/// Of all lines that end at `node`, the directions of the nearest one to the left and to the right of
/// `own`, all seen from the node.
fn neighbours<'l>(own: DVec2, node: DVec3, lines: impl Iterator<Item = &'l Line>) -> Vec<DVec2> {
    let mut found: Vec<(f64, DVec2)> = lines
        .filter_map(|line| {
            let away = if line.start.distance(node) < SAME {
                line.end - line.start
            } else if line.end.distance(node) < SAME {
                line.start - line.end
            } else {
                return None;
            };
            let away = away.truncate().normalize_or_zero();
            Some((opening(own, away), away))
        })
        .collect();
    found.sort_by(|a, b| a.0.total_cmp(&b.0));
    let ends = [found.first(), found.last()];
    ends.into_iter().flatten().map(|(_, away)| *away).collect()
}
