//! The framing layer: plates, studs on the grid, studs beside openings, lintels, sills, short
//! studs, blocking, corner and junction studs.
//!
//! Everything is laid out in the wall's own coordinates `(u, t, h)` and then placed. Heights
//! below are in `h`, from the foot of the wall.

use std::collections::BTreeMap;

use frato_geom::{DVec2, DVec3};

use crate::builder::{Builder, LayerCtx, MIN_PIECE, Op, Slab, Strips, cut_out};
use crate::detail::{Backing, CornerRules, NAILING, OpeningRules, PlateRules};
use crate::drawn::{Drawn, Fit};
use crate::edge::{Edge, Foot, Joint, Soffit, area, clip, extent, under};
use crate::error::{Result, WallError};
use crate::fitting::{Fits, Levels, Met, at_corner, at_opening, fill, fit_joint, put};
use crate::junction::Footprint;
use crate::model::{FramingRules, LayerRole, OpeningId, TooCloseAction};
use crate::output::{DrawnNote, EdgeNote, Member, MemberEnd, MemberRole, Panel};
use crate::place::{EPS, grid_lines, label};

/// Shortest stud that is worth making between the plates.
const MIN_STUD: f64 = 100.0;
/// Shortest stud above or below an opening. The lintel or the sill timber takes up a smaller rest.
pub(crate) const MIN_CRIPPLE: f64 = 100.0;
/// Shortest nogging behind another wall or in a row that is wanted. A shorter one splits when it is nailed.
const MIN_NOGGING: f64 = 100.0;
/// A sheet that stands further past the last timber than this is named.
const MOST_BEYOND: f64 = 50.0;
/// Shortest one behind a joint of sheets, which must not lie bare. Over a smaller gap a sheet needs none, and the check
/// of the model calls timbers under 50 too short.
const MIN_BLOCKING: f64 = 50.0;
/// A field that is wider than the grid by less than this is as wide as the grid.
const LITTLE: f64 = 0.01;
/// The edge of a sheet may stand out so far over the timber behind it.
const AT_EDGE: f64 = 10.0;
/// Most rows of noggings behind the end of a wall.
const MAX_ROWS: u32 = 100;

/// Where a sheet on the framing ends at a corner.
#[derive(Debug, Clone, Copy)]
pub(crate) struct SheetEnd {
    pub at: f64,
    pub is_outer: bool,
    /// How far it stands past the last timber of both walls.
    pub past: f64,
}

pub(crate) struct FrameInput<'a> {
    pub ctx: &'a LayerCtx<'a>,
    pub rules: &'a FramingRules,
    pub ops: &'a [Op],
    /// The corners this wall runs through, at its start and at its end.
    pub corners: [Option<CornerRules>; 2],
    /// The same for corners whose timbers somebody drew.
    pub met: [Option<&'a Met>; 2],
    /// Where sheets on the framing end at the corners at its start and at its end and want a stud behind their edge,
    pub sheet_ends: &'a [Vec<SheetEnd>; 2],
    /// The openings whose frame somebody drew.
    pub drawn: &'a BTreeMap<OpeningId, &'a Drawn>,
    /// What somebody drew for the joints between elements, and the upper edge of the wall on both sides of them.
    pub joint: Option<(&'a Drawn, Edge)>,
    pub tees: &'a [Footprint],
    /// Heights of horizontal sheet joints in this wall.
    pub joint_heights: &'a [f64],
    /// The heights of the rows of blocking that are wanted.
    pub blocking: &'a [f64],
    /// The edge along which the upper top plate lies if it does not end with the element.
    pub upper_plate: Option<Edge>,
}

pub(crate) struct FrameOutput {
    pub members: Vec<Member>,
    /// Sheets that belong to drawn details.
    pub panels: Vec<Panel>,
    pub notes: Vec<DrawnNote>,
    pub edges: Vec<EdgeNote>,
    /// Positions along the wall where a sheet joint may lie because a stud stands behind it
    /// over the whole height of the sheet.
    pub support_axes: Vec<f64>,
}

/// The lintel of an opening.
#[derive(Debug, Clone, Copy)]
struct Lintel {
    pieces: usize,
    up: f64,
    across: f64,
    /// Its timbers lie flush with both faces of the framing.
    at_faces: bool,
}

impl Lintel {
    /// Thin walls get as many timbers side by side as fit between their faces, and a flat lintel no wider
    /// than the studs.
    fn new(rules: &OpeningRules, depth: f64) -> Self {
        let side_by_side = f64::from(rules.lintel_pieces) * rules.lintel_small;
        let pieces = if rules.lintel_on_edge && side_by_side > depth + EPS {
            1
        } else {
            usize::from(rules.lintel_pieces)
        };
        let thick = pieces as f64 * rules.lintel_small;
        let (up, across) = if rules.lintel_on_edge {
            (rules.lintel_large, thick)
        } else {
            (thick, rules.lintel_large.min(depth))
        };
        Self {
            pieces,
            up,
            across,
            at_faces: rules.lintel_on_edge && pieces > 1,
        }
    }

    /// Whether it lies so far behind the faces of the studs that no joint of sheets can lie on it.
    fn is_behind(&self, depth: f64) -> bool {
        !self.at_faces && (depth - self.across) / 2.0 >= MIN_PIECE - EPS
    }
}

/// An opening with what the rules make of it, or the parts that somebody drew instead.
struct Place<'a> {
    op: Op,
    drawn: Option<Fits<'a>>,
    lintel: Lintel,
    /// The studs under the lintel and what is between them.
    span: (f64, f64),
    door: bool,
    sill: bool,
    /// How much higher the lintel is than the rules say, up to the top plates.
    lintel_more: f64,
    /// The lintel reaches the plates over its whole length.
    closed_above: bool,
    /// How much thicker the sill timber is, down to the bottom plate.
    sill_more: f64,
    /// Extent of everything beside the opening that is in the way of grid studs.
    zone: (f64, f64),
    /// Boards on both sides of the lintel make it as thick as the studs are deep.
    packed: bool,
}

impl<'a> Place<'a> {
    fn drawn(op: Op, fits: Fits<'a>, lintel: Lintel, door: bool) -> Self {
        let within = (op.x0, op.x1);
        let mut op = op;
        (op.rules.kings, op.rules.jacks) = (0, 0);
        Self {
            op,
            lintel,
            span: fits.stretch(|fit| !fit.is_full(), within),
            door,
            sill: false,
            lintel_more: 0.0,
            closed_above: false,
            sill_more: 0.0,
            zone: fits.stretch(|_| true, within),
            packed: false,
            drawn: Some(fits),
        }
    }

    fn is_in_way(&self, (lo, hi): (f64, f64)) -> bool {
        let (from, to) = self.span;
        lo < to - EPS && hi > from + EPS
    }

    /// Where a stud over the opening begins.
    fn above(&self, (lo, hi): (f64, f64)) -> f64 {
        let Some(fits) = &self.drawn else {
            return self.op.zt + self.lintel.up + self.lintel_more;
        };
        let own = fits.framing();
        let own = own.filter(|fit| fit.lo.x < hi - EPS && fit.hi.x > lo + EPS);
        own.map(|fit| fit.hi.z).fold(self.op.zt, f64::max)
    }
}

/// What the sheets are fixed to, seen from above.
#[derive(Debug, Clone, Copy)]
struct Bar {
    along: (f64, f64),
    /// Between it and the next one is an opening.
    opens: bool,
}

impl Bar {
    fn new(along: (f64, f64)) -> Self {
        Self {
            along,
            opens: false,
        }
    }

    fn middle(&self) -> f64 {
        f64::midpoint(self.along.0, self.along.1)
    }
}

/// The grid of studs where something else was in its way.
struct Grid {
    spacing: f64,
    clear: f64,
    /// Of a stud.
    width: f64,
    lines: Vec<(i64, f64)>,
    /// What stands in the wall from plate to plate, even if it does not fill its depth.
    full: Vec<(f64, f64)>,
}

impl Grid {
    /// The places and keys of the studs that are missing for no field to be wider than the grid: each beside its line, as
    /// far aside as it has to be, and named by it as `what`. `within` is where their middles can be.
    fn missing(
        &self,
        b: &Builder,
        what: &str,
        mut bars: Vec<Bar>,
        within: (f64, f64),
    ) -> Vec<(String, f64)> {
        bars.sort_by(|a, b| a.middle().total_cmp(&b.middle()));
        let half = self.width / 2.0;
        let mut out: Vec<(String, f64)> = Vec::new();
        for (left, right) in bars.iter().zip(bars.iter().skip(1)) {
            if left.opens {
                continue;
            }
            let mut left = *left;
            while right.middle() - left.middle() > self.spacing + LITTLE {
                let from = left.middle();
                let between = (left.along.1 + half, right.along.0 - half);
                let between = (between.0.max(within.0), between.1.min(within.1));
                let apart = (between.0 + self.clear, between.1 - self.clear);
                let room = if apart.0 <= apart.1 { apart } else { between };
                let most = room.1.min(from + self.spacing);
                let least = room.0.max(right.middle() - self.spacing).min(most);
                if room.0 > room.1 || most <= from + EPS {
                    break;
                }
                // The line that is out of use here. One that a neighbour stands for has its name already.
                let near = |line: &&(i64, f64)| {
                    line.1 >= from - EPS && line.1 <= from + self.spacing + self.width
                };
                let is_free = |key: &String| {
                    let whole = b.ctx.key(key);
                    !b.out.iter().any(|m| m.key == whole) && !out.iter().any(|own| own.0 == *key)
                };
                let lines = self.lines.iter().filter(near);
                let named =
                    lines.map(|(number, line)| (format!("{what}{}", label(*number)), *line));
                let more = named.clone().map(|(key, line)| (key + "b", line));
                let Some((key, line)) = named.chain(more).find(|(key, _)| is_free(key)) else {
                    break;
                };
                let mut middle = line.max(least).min(most);
                let in_way =
                    |(lo, hi): &&(f64, f64)| lo - half < middle - EPS && hi + half > middle + EPS;
                if let Some((lo, hi)) = self.full.iter().find(in_way) {
                    middle = if hi + half <= most + EPS {
                        hi + half
                    } else {
                        lo - half
                    };
                    if middle <= from + self.width - EPS {
                        break;
                    }
                }
                out.push((key, middle));
                left = Bar::new((middle - half, middle + half));
            }
        }
        out
    }
}

/// Whether something stands beside the opening that sheets can be fixed to.
fn op_has_studs(rules: &OpeningRules) -> bool {
    rules.kings + rules.jacks > 0
}

/// Whether a timber stands from plate to plate and fills the whole depth of the framing.
fn is_whole_stud(member: &Member, (t0, t1): (f64, f64)) -> bool {
    let is_stud = matches!(
        member.role,
        MemberRole::EndStud
            | MemberRole::CornerStud
            | MemberRole::JunctionStud
            | MemberRole::Stud
            | MemberRole::Post
    );
    is_stud
        && member.opening.is_none()
        && member.wall_min.y < t0 + EPS
        && member.wall_max.y > t1 - EPS
}

/// The uprights that reach one face of the framing, seen from above.
fn behind(members: &[Member], is_outer: bool) -> impl Iterator<Item = (f64, f64)> {
    let uprights = || members.iter().filter(|m| m.role.is_vertical());
    let depths = uprights().map(|m| (m.wall_min.y, m.wall_max.y));
    let (low, high) = depths.fold((f64::MAX, f64::MIN), |(low, high), own| {
        (low.min(own.0), high.max(own.1))
    });
    let own = uprights().filter(move |m| {
        if is_outer {
            m.wall_max.y > high - EPS
        } else {
            m.wall_min.y < low + EPS
        }
    });
    own.map(|m| (m.wall_min.x, m.wall_max.x))
}

/// Whether timbers without a gap between them lie behind the edge of a sheet at this place, as far as nails need them.
fn is_nailed(timbers: impl Iterator<Item = (f64, f64)>, end: f64, at_start: bool) -> bool {
    // Seen from the edge into the wall.
    let timbers = timbers.map(|(lo, hi)| {
        if at_start {
            (lo - end, hi - end)
        } else {
            (end - hi, end - lo)
        }
    });
    let mut timbers: Vec<(f64, f64)> = timbers.collect();
    timbers.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut reach = AT_EDGE;
    for (lo, hi) in timbers {
        if lo <= reach + EPS {
            reach = f64::max(reach, hi);
        }
    }
    reach >= NAILING - EPS
}

/// The longest side along the wall of the smallest sheets on the framing, less the strip that may be left beside a
/// joint; none if there are no sheets.
fn largest_sheet(ctx: &LayerCtx) -> Option<f64> {
    let layers = ctx.wall.layers.iter();
    let has_sheets = layers.clone().any(|layer| layer.role == LayerRole::Panel);
    let rules = &ctx.wall.panels;
    let side = if rules.standing {
        rules.sheet_width
    } else {
        rules.sheet_length
    };
    (has_sheets && rules.joints_on_studs).then_some(side - rules.smallest_strip)
}

/// The short studs over and under an opening that are missing for no field there to be wider than the grid.
fn short_studs(
    b: &mut Builder,
    uprights: &Uprights,
    grid: &Grid,
    (place, on_lintel): (&Place, &[(f64, f64)]),
) -> Result<()> {
    let (op, w) = (place.op, grid.width);
    let own = |b: &Builder, role: MemberRole| -> Vec<Bar> {
        let own = b.out.iter();
        let own = own.filter(|m| m.role == role && m.opening == Some(op.id));
        own.map(|m| Bar::new((m.wall_min.x, m.wall_max.x)))
            .collect()
    };
    if !place.closed_above {
        let (from, to) = place.zone;
        let mut bars = own(b, MemberRole::CrippleAbove);
        bars.extend(on_lintel.iter().copied().map(Bar::new));
        bars.retain(|bar| bar.along.0 >= from - EPS && bar.along.1 <= to + EPS);
        bars.extend([(from, from + w), (to - w, to)].map(Bar::new));
        let within = (place.span.0 + w / 2.0, place.span.1 - w / 2.0);
        let what = format!("o{}/above", op.id.0);
        for (key, middle) in grid.missing(b, &what, bars, within) {
            let along = (middle - w / 2.0, middle + w / 2.0);
            let foot = (op.zt + place.lintel.up, MIN_CRIPPLE - EPS);
            let role = MemberRole::CrippleAbove;
            uprights.stand(b, key, role, along, foot, Some(op.id))?;
        }
    }
    let below_to = op.zb - op.rules.sill_thickness - place.sill_more;
    let bottom = uprights.base.highest((op.x0, op.x1));
    if place.sill && below_to - bottom >= MIN_CRIPPLE - EPS {
        let side = f64::from(op.rules.jacks.min(1)) * w;
        let mut bars = own(b, MemberRole::CrippleBelow);
        bars.extend([(op.x0 - side, op.x0), (op.x1, op.x1 + side)].map(Bar::new));
        let within = (op.x0 + w / 2.0, op.x1 - w / 2.0);
        let what = format!("o{}/below", op.id.0);
        for (key, middle) in grid.missing(b, &what, bars, within) {
            let what = (key, MemberRole::CrippleBelow);
            let along = (middle - w / 2.0, middle + w / 2.0);
            uprights.stand_to(b, what, along, below_to, Some(op.id))?;
        }
    }
    Ok(())
}

fn v(u: f64, t: f64, h: f64) -> DVec3 {
    DVec3::new(u, t, h)
}

/// The key of the lowest top plate along a piece of the edge. The first one is called as that of a level
/// wall.
fn top_plate(row: u8, piece: usize) -> String {
    match piece {
        0 => format!("top-plate{}", row + 1),
        _ => format!("top-plate{}.{piece}", row + 1),
    }
}

/// An upright timber that has its place from the shape of the upper edge.
struct Fixed {
    key: String,
    role: MemberRole,
    lo: f64,
    hi: f64,
}

/// A post under each purlin that lies in the wall, a stud at every step where the higher part begins,
/// and one where two slopes meet.
fn fixed_studs(edge: &Edge, soffit: &Soffit, width: f64) -> Vec<Fixed> {
    let pieces = edge.pieces();
    let last = pieces.len().saturating_sub(1);
    let mut out = Vec::new();
    let mut stud = |key: String, role: MemberRole, lo: f64, hi: f64| {
        out.push(Fixed { key, role, lo, hi });
    };
    let (mut posts, mut steps) = (0, 0);
    for (index, piece) in pieces.iter().enumerate() {
        let after = edge.joint_after(index);
        let before = index.checked_sub(1).and_then(|n| edge.joint_after(n));
        let (from, to) = (piece.from.x, piece.to.x);
        let left = before == Some(Joint::Down);
        let right = after == Some(Joint::Up);
        if !edge.is_pocket(index) {
            // The low side of a step without a purlin.
            for (lo, _) in [(from - width, left), (to, right)].iter().filter(|s| s.1) {
                stud(
                    format!("step-stud{steps}"),
                    MemberRole::Stud,
                    *lo,
                    lo + width,
                );
                steps += 1;
            }
            continue;
        }
        // At the end of the wall the purlin lies on the other wall, and the end stud is there.
        let place = match index {
            0 => "foot-start".to_owned(),
            _ if index == last => "foot-end".to_owned(),
            _ => {
                posts += 1;
                let key = format!("post{}", posts - 1);
                stud(key.clone(), MemberRole::Post, from, to);
                key
            }
        };
        if left {
            stud(
                format!("{place}-left"),
                MemberRole::Stud,
                from - width,
                from,
            );
        }
        if right {
            stud(format!("{place}-right"), MemberRole::Stud, to, to + width);
        }
    }
    for (count, place) in soffit.kinks().into_iter().enumerate() {
        let lo = place - width / 2.0;
        stud(
            format!("ridge-stud{count}"),
            MemberRole::Stud,
            lo,
            lo + width,
        );
    }
    out
}

/// The upright timbers of a layer between its plates.
pub(crate) struct Uprights<'a> {
    soffit: &'a Soffit,
    /// The upper side of the bottom plate, or the lower edge without one.
    base: &'a Foot,
    foot: &'a Foot,
    /// From where to where the pieces of the bottom plate reach, if it slopes.
    sloping: &'a [(f64, f64)],
    t: (f64, f64),
}

impl Uprights<'_> {
    /// Where one begins and where it ends.
    pub fn lowest(&self, along: (f64, f64)) -> f64 {
        self.base.lowest(along)
    }

    pub fn highest(&self, along: (f64, f64)) -> f64 {
        extent(&self.soffit.under(along, self.lowest(along)), DVec2::Y).1
    }

    /// The box of a piece between two heights.
    pub fn piece(&self, (from, to): (f64, f64), (bottom, top): (f64, f64)) -> (DVec3, DVec3) {
        (v(from, self.t.0, bottom), v(to, self.t.1, top))
    }

    /// The same between other faces.
    pub fn at(&self, t: (f64, f64)) -> Self {
        Uprights { t, ..*self }
    }

    /// The same beside the bottom plate, down to what that lies on.
    pub fn past_the_plate(&self) -> Self {
        Uprights {
            base: self.foot,
            sloping: &[],
            ..*self
        }
    }

    /// The key of the sloping bottom plate under a stretch.
    fn plate_below(&self, (lo, hi): (f64, f64)) -> Option<String> {
        let mut pieces = self.sloping.iter();
        let own = pieces.position(|(from, to)| lo < to - EPS && hi > from + EPS);
        own.map(|piece| format!("bottom-plate{piece}"))
    }

    /// Adds one from `foot`, or from the bottom plate where that is higher, up to the plates, if it gets at
    /// least `least` long.
    pub fn stand(
        &self,
        b: &mut Builder,
        key: String,
        role: MemberRole,
        (lo, hi): (f64, f64),
        (foot, least): (f64, f64),
        opening: Option<OpeningId>,
    ) -> Result<bool> {
        let shape = self.base.above(&self.soffit.under((lo, hi), foot));
        let (low, high) = extent(&shape, DVec2::Y);
        if shape.is_empty() || high - low < least {
            return Ok(false);
        }
        let plate = self.soffit.sloping_plate((lo, hi));
        let plate = plate.map(|piece| top_plate(0, piece));
        let slab = Slab { shape, t: self.t };
        let below = self.plate_below((lo, hi));
        let plates = [below.as_deref(), plate.as_deref()];
        b.add_slab(key, role, slab, DVec2::Y, opening, plates)?;
        Ok(true)
    }

    /// Adds one that ends square at a height.
    pub fn stand_to(
        &self,
        b: &mut Builder,
        (key, role): (String, MemberRole),
        (lo, hi): (f64, f64),
        top: f64,
        opening: Option<OpeningId>,
    ) -> Result<()> {
        let bottom = self.base.lowest((lo, hi));
        let corners = [(lo, bottom), (hi, bottom), (hi, top), (lo, top)];
        let slab = Slab {
            shape: self.base.above(&corners.map(|(u, h)| DVec2::new(u, h))),
            t: self.t,
        };
        let below = self.plate_below((lo, hi));
        let plates = [below.as_deref(), None];
        b.add_slab(key, role, slab, DVec2::Y, opening, plates)
    }
}

/// A stud that would stand across a step moves to its higher side.
fn beside_step(edge: &Edge, (lo, hi): (f64, f64)) -> (f64, f64) {
    let steps = edge.pieces().iter().enumerate();
    let step = steps
        .filter_map(|(index, piece)| Some((piece.to.x, edge.joint_after(index)?)))
        .find(|(place, joint)| *joint != Joint::Kink && *place > lo + EPS && *place < hi - EPS);
    match step {
        Some((place, Joint::Up)) => (place, place + hi - lo),
        Some((place, _)) => (place - hi + lo, place),
        None => (lo, hi),
    }
}

/// The name of the first of several alike, and of the others.
fn counted(name: &str, index: u8) -> String {
    match index {
        0 => name.to_owned(),
        _ => format!("{name}{}", index + 1),
    }
}

/// Positive if the gap between two intervals is smaller than `min_gap`.
fn conflicts(list: &[(f64, f64)], lo: f64, hi: f64, min_gap: f64) -> bool {
    list.iter()
        .any(|&(a, z)| (lo - z).max(a - hi) < min_gap - EPS)
}

/// What a lintel or a sill timber takes up of the rest between it and the plate: all of it where a stud
/// would be too short to be nailed.
fn taken_up(rest: f64, rules: &OpeningRules) -> f64 {
    if rules.cripples && rest > EPS && rest < MIN_CRIPPLE - EPS {
        rest
    } else {
        0.0
    }
}

/// Timbers that lie with their wide side against a face of the framing.
struct Lies {
    wide: f64,
    thick: f64,
    /// The faces of the framing.
    t: (f64, f64),
}

impl Lies {
    /// Whether there is anything to turn about.
    fn has_two_sides(&self) -> bool {
        self.wide > self.thick + EPS
    }

    fn at_face(&self, outside: bool) -> (f64, f64) {
        if outside {
            (self.t.1 - self.thick, self.t.1)
        } else {
            (self.t.0, self.t.0 + self.thick)
        }
    }
}

/// The place of a nailing base, or the one beside the studs at the end that are in its way.
fn beside((lo, hi): (f64, f64), end_studs: &[(f64, f64)], at_start: bool) -> (f64, f64) {
    let in_way = end_studs
        .iter()
        .filter(|stud| lo < stud.1 - EPS && hi > stud.0 + EPS);
    if at_start {
        let edge = in_way.map(|stud| stud.1).fold(lo, f64::max);
        (edge, edge + hi - lo)
    } else {
        let edge = in_way.map(|stud| stud.0).fold(hi, f64::min);
        (edge - hi + lo, edge)
    }
}

/// Short timbers behind the end of another wall, between the studs that stand beside it or in its way.
fn back_with_noggings(
    b: &mut Builder,
    places: &[Place],
    footprint: &Footprint,
    lies: &Lies,
    (base, soffit): (&Foot, &Soffit),
) -> Result<()> {
    let studs = b.out.iter().filter(|m| m.role.is_vertical());
    let mut studs: Vec<(f64, f64)> = studs.map(|m| (m.wall_min.x, m.wall_max.x)).collect();
    studs.sort_by(|a, z| a.0.total_cmp(&z.0));
    let (t0, t1) = lies.at_face(footprint.outside);
    let half = lies.wide / 2.0;
    let mut bays = 0;
    for (left, right) in studs.iter().zip(studs.iter().skip(1)) {
        let (from, to) = (left.1, right.0);
        let is_behind = from < footprint.hi - EPS && to > footprint.lo + EPS;
        if !is_behind || to - from < MIN_NOGGING - EPS {
            continue;
        }
        let (low, high) = (base.highest((from, to)), soffit.lowest((from, to)));
        let rows = ((high - low - half) / footprint.rules.every)
            .floor()
            .max(0.0);
        for row in 1..=(rows as u32).min(MAX_ROWS) {
            let middle = low + f64::from(row) * footprint.rules.every;
            let (lo, hi) = (v(from, t0, middle - half), v(to, t1, middle + half));
            let meets = |a: (f64, f64), z: (f64, f64)| a.0 < z.1 - EPS && z.0 < a.1 - EPS;
            let is_taken = b.out.iter().any(|m| {
                meets((lo.x, hi.x), (m.wall_min.x, m.wall_max.x))
                    && meets((lo.y, hi.y), (m.wall_min.y, m.wall_max.y))
                    && meets((lo.z, hi.z), (m.wall_min.z, m.wall_max.z))
            });
            let is_open = places.iter().any(|place| {
                let op = place.op;
                meets((lo.x, hi.x), (op.x0, op.x1)) && meets((lo.z, hi.z), (op.zb, op.zt))
            });
            if is_taken || is_open {
                continue;
            }
            let bay = if bays == 0 {
                String::new()
            } else {
                format!("-{bays}")
            };
            let key = format!("junction-nogging{}-{row}{bay}", footprint.other.0);
            b.add(key, MemberRole::Blocking, lo, hi, None)?;
        }
        bays += 1;
    }
    Ok(())
}

pub(crate) fn frame_layer(input: &FrameInput) -> Result<FrameOutput> {
    let c = input.ctx;
    let r = input.rules;
    let wall = c.wall.id;
    let w = r.stud_width;
    let thickness = c.tb - c.ta;
    let depth = r.stud_depth.unwrap_or(thickness);
    if depth > thickness + 1e-6 {
        return Err(WallError::FramingDepth { wall });
    }
    let (t0, t1) = (c.ta, c.ta + depth);
    let (mut foot, head) = (c.wall.foot_rules(), c.wall.head_rules());
    if c.in_gable {
        // It stands on the plates of the wall below.
        foot = PlateRules {
            pieces: foot.pieces.min(1),
            material: String::new(),
            ..foot
        };
    }
    let ph = foot.thickness;
    let has_foot = foot.pieces > 0;
    let base = c.foot.raised(f64::from(foot.pieces) * ph);
    let slopes = !c.foot.is_level();
    let zs0 = base.lowest((c.u0, c.u1));
    let edge = c.edge.clone().for_frame(w);
    let soffit = Soffit::new(&edge, head.pieces, head.thickness);
    if soffit.room_over(&base) < MIN_STUD {
        return Err(WallError::WallTooLow { wall });
    }
    let whole = (zs0, MIN_STUD);
    let levels = Levels {
        foot: &c.foot,
        base: &base,
        soffit: &soffit,
        edge: &edge,
    };
    // What somebody drew for the corners.
    let mut at_ends: [Option<Fits>; 2] = [None, None];
    for ((at_start, met), slot) in [true, false].into_iter().zip(input.met).zip(&mut at_ends) {
        if let Some(met) = met {
            let spot = at_corner(c.wall, c.geo, at_start, met, levels);
            let fits = spot.fit(met.parts(), None)?;
            *slot = Some(Fits::new(fits, (t0, t1), levels, (wall, None))?);
        }
    }
    // And for the joints: each element has what lies on its side, and both keep clear of what lies
    // across.
    let joints = [(true, &c.segment.start), (false, &c.segment.end)];
    let on_both_sides = input.joint.as_ref().map(|(drawn, edge)| {
        let edge = edge.clone().for_frame(w);
        let soffit = Soffit::new(&edge, head.pieces, head.thickness);
        (*drawn, edge, soffit)
    });
    for ((at_start, joint), slot) in joints.into_iter().zip(&mut at_ends) {
        let joint = joint.as_ref().map(|joint| joint.at);
        if let (Some(at), Some((drawn, edge, soffit))) = (joint, &on_both_sides) {
            let levels = Levels {
                soffit,
                edge,
                ..levels
            };
            let mut fits = fit_joint(c.wall, c.geo, at, drawn, levels)?;
            fits.retain(|fit| {
                let (from, to) = fit.along();
                if at_start {
                    to > at + EPS
                } else {
                    from < at - EPS
                }
            });
            *slot = Some(Fits::new(fits, (t0, t1), levels, (wall, None))?);
        }
    }
    if c.u1 - c.u0 < 2.0 * w + EPS {
        return Err(WallError::WallTooShort {
            wall,
            length: c.u1 - c.u0,
            needed: 2.0 * w,
        });
    }
    let mut places = Vec::with_capacity(input.ops.len());
    for &op in input.ops {
        let below = c.foot.highest((op.x0, op.x1));
        if op.x0 < c.u0 - EPS || op.x1 > c.u1 + EPS || op.zb < below - EPS {
            return Err(WallError::OpeningBeyondWall {
                opening: op.id,
                wall,
            });
        }
        let r = &op.rules;
        let lintel = Lintel::new(r, depth);
        let trim = f64::from(r.jacks) * w;
        let over = (op.x0 - trim, op.x1 + trim);
        // Nobody walks through a door on a slope.
        let ground = base.highest(over);
        let door = !slopes && op.zb <= ground + EPS;
        if let Some(drawn) = input.drawn.get(&op.id) {
            let spot = at_opening(c.wall, c.geo, &op, levels);
            let fits = spot.fit(&drawn.parts, Some(op.id))?;
            let fits = Fits::new(fits, (t0, t1), levels, (wall, Some(op.id)))?;
            places.push(Place::drawn(op, fits, lintel, door));
            continue;
        }
        let sill = !door && op.zb >= ground + r.sill_thickness - EPS;
        if !door && !sill {
            return Err(WallError::SillTooLow { opening: op.id });
        }
        let below = op.zb - r.sill_thickness - ground;
        let low = soffit.lowest(over);
        let rest = low - op.zt - lintel.up;
        if rest < -EPS {
            let tenth = |value: f64| (value * 10.0).round() / 10.0;
            let wall = edge.lowest(over);
            return Err(WallError::OpeningTooHigh {
                opening: op.id,
                sill: tenth(op.zb),
                height: tenth(op.zt - op.zb),
                lintel: tenth(lintel.up),
                plates: tenth(wall - low),
                wall: tenth(wall),
            });
        }
        if lintel.across > depth + EPS {
            return Err(WallError::LintelDoesNotFit { opening: op.id });
        }
        // Under a slope the lintel stays as it is, and the studs over it end where they get too short.
        let level = extent(&soffit.under(over, low - 1.0), DVec2::Y).1 < low + EPS;
        let lintel_more = if level { taken_up(rest, r) } else { 0.0 };
        places.push(Place {
            op,
            drawn: None,
            lintel,
            span: over,
            door,
            sill,
            lintel_more,
            closed_above: level && rest - lintel_more < EPS,
            sill_more: if slopes { 0.0 } else { taken_up(below, r) },
            zone: (op.x0, op.x1),
            packed: false,
        });
    }

    let mut b = Builder::new(c);
    let mut axes: Vec<f64> = Vec::new();
    // Where parts were drawn into the plates these are cut.
    let drawn = places.iter().filter_map(|place| place.drawn.as_ref());
    let drawn: Vec<&Fits> = drawn.chain(at_ends.iter().flatten()).collect();
    let drawn = || drawn.iter().flat_map(|fits| fits.framing());
    let through_foot = drawn().filter(|fit| {
        let is_cut = fit.is_upright() && fit.is_at_plates().0;
        !is_cut && fit.lo.z < base.highest(fit.along()) - EPS
    });
    let mut feet = vec![(c.u0, c.u1)];
    for (from, to) in through_foot.map(Fit::along) {
        feet = cut_out(feet, from, to);
    }
    feet.retain(|(from, to)| to - from >= MIN_PIECE);
    let uprights = Uprights {
        soffit: &soffit,
        base: &base,
        foot: &c.foot,
        sloping: if slopes && has_foot { &feet } else { &[] },
        t: (t0, t1),
    };
    let through_head = drawn().filter(|fit| fit.ends_in_plate());
    let through_head: Vec<(f64, f64)> = through_head.map(Fit::along).collect();

    // Plates.
    // The studs stand on the upper one, which has the usual name.
    let rows = (0..foot.pieces).map(|below| {
        let name = move |i: usize| match below {
            0 => format!("bottom-plate{i}"),
            _ => format!("bottom-plate{i}.{below}"),
        };
        (name, f64::from(foot.pieces - 1 - below) * ph)
    });
    if slopes {
        for (name, up) in rows {
            let whole = b.on_slope(&c.foot.raised(up), ph);
            for (i, &(from, to)) in feet.iter().enumerate() {
                let part = clip(&whole, DVec2::X * from, DVec2::NEG_X);
                let slab = Slab {
                    shape: clip(&part, DVec2::X * to, DVec2::X),
                    t: (t0, t1),
                };
                let role = MemberRole::BottomPlate;
                b.add_slab(name(i), role, slab, c.foot.direction(), None, [None, None])?;
            }
        }
    } else {
        let mut pieces = feet.clone();
        let sawn_out = |place: &&Place| place.door && !place.op.rules.plate_through;
        for place in places.iter().filter(sawn_out) {
            pieces = cut_out(pieces, place.op.x0, place.op.x1);
        }
        // It ends beside a purlin that lies at its height, and where nothing of the wall is above its foot.
        for (index, over) in edge.pieces().iter().enumerate() {
            let (low, high) = (over.from.y.min(over.to.y), over.from.y.max(over.to.y));
            if high < c.h0 + EPS || edge.is_pocket(index) && low < zs0 - EPS {
                pieces = cut_out(pieces, over.from.x, over.to.x);
            }
        }
        for (name, up) in rows {
            for (i, &(a, z)) in pieces.iter().enumerate() {
                if z - a >= MIN_PIECE {
                    // It runs through to the tip where the wall ends in one.
                    let slab = Slab {
                        shape: under(edge.pieces(), (a, z), (c.h0 + up, c.h0 + up + ph)),
                        t: (t0, t1),
                    };
                    let role = MemberRole::BottomPlate;
                    b.add_slab(name(i), role, slab, DVec2::X, None, [None, None])?;
                }
            }
        }
    }
    let plates = Strips {
        edge: &edge,
        role: MemberRole::TopPlate,
        rows: head.pieces,
        upper: input.upper_plate.as_ref().map(|_| false),
        thick: head.thickness,
        t: (t0, t1),
        foot: base,
    };
    let stretches = |shape: &[DVec2]| {
        let whole = vec![extent(shape, DVec2::X)];
        let cuts = through_head.iter();
        let mut left = cuts.fold(whole, |left, (from, to)| cut_out(left, *from, *to));
        left.retain(|(from, to)| to - from >= MIN_PIECE || through_head.is_empty());
        left
    };
    let plate_key = |row: u8, piece: usize, count: usize| match count {
        0 => top_plate(row, piece),
        _ => format!("{}-{count}", top_plate(row, piece)),
    };
    b.follow(&plates, stretches, plate_key)?;
    if let Some(edge) = input.upper_plate.clone() {
        let own = b.out.len();
        let edge = edge.for_frame(w);
        let plate = Strips {
            edge: &edge,
            upper: Some(true),
            ..plates
        };
        b.follow(&plate, stretches, plate_key)?;
        for member in b.out.iter_mut().skip(own) {
            member.segment = None;
        }
    }

    // Studs that stand over the whole height and are in nobody's way: ends, corner, junctions.
    let mut full: Vec<(f64, f64)> = Vec::new();
    let is_free = |full: &[(f64, f64)], (lo, hi): (f64, f64)| {
        lo >= c.u0 - EPS
            && hi <= c.u1 + EPS
            && !conflicts(full, lo, hi, 0.0)
            // Beside an opening its own studs do the work, and in it there is nothing to stand on.
            && !places.iter().any(|place| place.is_in_way((lo, hi)))
    };
    let corners = [(true, "start"), (false, "end")]
        .into_iter()
        .zip(input.corners);
    let mut end_studs: Vec<(f64, f64)> = Vec::new();
    let drawn_at = |at_start: bool| {
        let [first, last] = &at_ends;
        if at_start { first } else { last }.as_ref()
    };
    for ((at_start, word), corner) in corners.clone() {
        let joint = if at_start {
            &c.segment.start
        } else {
            &c.segment.end
        };
        if let Some(fits) = drawn_at(at_start) {
            let joint = joint.as_ref().map(|joint| joint.at);
            let what = joint.map_or("corner", |_| "joint");
            for fit in &fits.all {
                let place = fit.along();
                let is_inside = fits.is_in_framing(fit);
                // It is put on when both elements stand, and belongs to none of them. It is made with
                // the one after the joint, whose keys have the name of the joint.
                let is_loose = joint.is_some_and(|at| place.0 < at - EPS && place.1 > at + EPS);
                if is_loose && !at_start {
                    if is_inside {
                        full.push(place);
                    }
                    continue;
                }
                if is_inside && places.iter().any(|other| other.is_in_way(place)) {
                    continue;
                }
                let key = format!("{what}-part-{word}{}", fit.number());
                if is_loose {
                    let (members, panels) = (b.out.len(), b.panels.len());
                    let across = Uprights {
                        soffit: on_both_sides
                            .as_ref()
                            .map_or(uprights.soffit, |(.., soffit)| soffit),
                        ..uprights
                    };
                    put(&mut b, &across, key, fit, None)?;
                    for member in b.out.iter_mut().skip(members) {
                        member.segment = None;
                        // It lies against the plates of two elements.
                        for cut in &mut member.cuts {
                            cut.plate = None;
                        }
                    }
                    for panel in b.panels.iter_mut().skip(panels) {
                        panel.segment = None;
                    }
                } else {
                    put(&mut b, &uprights, key, fit, None)?;
                }
                if is_inside {
                    full.push(place);
                    end_studs.push(place);
                }
                axes.extend(fits.axis(fit));
            }
            continue;
        }
        let end = c.wall.end_rules(at_start);
        let joint = joint.as_ref().map(|_| c.wall.joint_rules());
        let (studs, gap, name) = match (joint, corner) {
            (Some(rules), _) => {
                let rules = rules.unwrap_or_default();
                (rules.studs, rules.gap, "joint-stud")
            }
            (None, Some(corner)) => (corner.studs, corner.gap, "end-stud"),
            (None, None) => (end.studs, end.gap, "end-stud"),
        };
        for index in 0..studs {
            let in_from_end = f64::from(index) * (w + gap);
            let lo = if at_start {
                c.u0 + in_from_end
            } else {
                c.u1 - in_from_end - w
            };
            let place = (lo, lo + w);
            if index > 0 && !is_free(&full, place) {
                continue;
            }
            let key = counted(&format!("{name}-{word}"), index);
            if uprights.stand(&mut b, key, MemberRole::EndStud, place, whole, None)? {
                full.push(place);
                end_studs.push(place);
                axes.push(lo + w / 2.0);
            }
        }
    }
    let lies = Lies {
        wide: depth,
        thick: w,
        t: (t0, t1),
    };
    // Where a sheet on the inner face ends in front of this framing.
    let edge_at = |at_start: bool| {
        let [first, last] = input.sheet_ends;
        let mut ends = if at_start { first } else { last }.iter();
        let own = ends.find(|own| !own.is_outer && own.at > c.u0 + EPS && own.at < c.u1 - EPS);
        own.map(|own| own.at)
    };
    for ((at_start, word), corner) in corners {
        let corner = corner.filter(|corner| corner.base != Backing::None);
        let Some(corner) = corner.filter(|_| drawn_at(at_start).is_none()) else {
            continue;
        };
        let flat = corner.base == Backing::Flat && lies.has_two_sides();
        let wide = if flat { depth } else { w };
        // From the inner corner, into the wall to both sides.
        let place_with = |reach: f64| {
            let (near, far) = if at_start {
                (reach - wide, reach)
            } else {
                let length = c.geo.length;
                (length - reach, length - reach + wide)
            };
            // Behind thick layers it goes out to the edge of the sheet that it holds.
            let more = edge_at(at_start).map_or(0.0, |edge| {
                let more = if at_start { near - edge } else { edge - far };
                more.max(0.0)
            });
            let more = if at_start { -more } else { more };
            let place = beside((near + more, far + more), &end_studs, at_start);
            if flat {
                place
            } else {
                beside_step(&edge, place)
            }
        };
        let wanted = Some(place_with(corner.reach)).filter(|place| is_free(&full, *place));
        // Without room for that beside an opening it lies within the other wall, where none can be.
        let within = || {
            let (lo, hi) = place_with(0.0);
            let is_inside = lo >= c.u0 - EPS && hi <= c.u1 + EPS;
            (!flat && is_inside && !conflicts(&full, lo, hi, 0.0)).then_some((lo, hi))
        };
        let Some(place) = wanted.or_else(within) else {
            continue;
        };
        let key = format!("corner-stud-{word}");
        let stands = uprights.at(if flat { lies.at_face(false) } else { (t0, t1) });
        if stands.stand(&mut b, key, MemberRole::CornerStud, place, whole, None)? {
            if flat {
                b.turn_last()?;
            } else {
                axes.push((place.0 + place.1) / 2.0);
            }
            full.push(place);
        }
    }
    let mut bare: Vec<EdgeNote> = Vec::new();
    // They come later, but where they will stand is known.
    let jacks = input.ops.iter().flat_map(|op| {
        let trim = f64::from(op.rules.jacks) * w;
        [(op.x0 - trim, op.x0), (op.x1, op.x1 + trim)]
    });
    let jacks: Vec<(f64, f64)> = jacks.collect();
    for footprint in input.tees {
        let rules = &footprint.rules;
        let (lo, hi) = (footprint.lo - rules.reach, footprint.hi + rules.reach);
        let middle = (lo + hi) / 2.0;
        let flat = rules.base == Backing::Flat && lies.has_two_sides();
        let spots = match rules.base {
            Backing::None | Backing::Noggings => Vec::new(),
            Backing::Flat if flat => {
                let place = (middle - depth / 2.0, middle + depth / 2.0);
                vec![("a", beside(place, &end_studs, middle < (c.u0 + c.u1) / 2.0))]
            }
            _ if hi - lo >= 2.0 * w => vec![("a", (lo, lo + w)), ("b", (hi - w, hi))],
            _ => vec![("a", (middle - w / 2.0, middle + w / 2.0))],
        };
        for (suffix, place) in spots {
            // Without room for that it stands beside what is in the way, or right behind the edge of the other wall.
            let goes_up = suffix == "a";
            let own = if goes_up {
                (footprint.lo, footprint.lo + w)
            } else {
                (footprint.hi - w, footprint.hi)
            };
            let there = || full.iter().chain(&jacks);
            let in_way = there().filter(|(lo, hi)| place.0 < hi - EPS && place.1 > lo + EPS);
            let next = in_way.map(|(lo, hi)| {
                if goes_up {
                    (*hi, hi + w)
                } else {
                    (lo - w, *lo)
                }
            });
            let next = next.filter(|(lo, hi)| {
                *lo >= footprint.lo - rules.reach - EPS && *hi <= footprint.hi + rules.reach + EPS
            });
            // The studs that are in the way may do: with so much of them there, or right behind the other wall, that has
            // something to hold on to. At its end the wall has its last stud, and in a slanting tip what fills it.
            let covered = |(from, to): (f64, f64)| {
                let own = there().map(|(lo, hi)| hi.min(to) - lo.max(from));
                own.map(|own| own.max(0.0)).sum::<f64>()
            };
            let is_wanted = place.0 > c.u0 - EPS
                && place.1 < c.u1 + EPS
                && covered(place).max(covered(own)) < NAILING - EPS;
            let more = next.chain([own]).filter(|_| !flat && is_wanted);
            let mut places = std::iter::once(place).chain(more);
            let Some(place) = places.find(|place| is_free(&full, *place)) else {
                let note = EdgeNote::NoTeeStud {
                    wall: c.wall.id,
                    other: footprint.other,
                };
                if is_wanted && !bare.contains(&note) {
                    bare.push(note);
                }
                continue;
            };
            let key = format!("junction-stud{}-{suffix}", footprint.other.0);
            let role = MemberRole::JunctionStud;
            let stands = uprights.at(if flat {
                lies.at_face(footprint.outside)
            } else {
                (t0, t1)
            });
            if stands.stand(&mut b, key, role, place, whole, None)? {
                if flat {
                    b.turn_last()?;
                } else {
                    axes.push((place.0 + place.1) / 2.0);
                }
                full.push(place);
            }
        }
    }

    // The edge of every sheet that ends at a corner lies on a stud.
    for ((at_start, word), ends) in [(true, "start"), (false, "end")]
        .into_iter()
        .zip(input.sheet_ends)
    {
        if drawn_at(at_start).is_some() {
            continue;
        }
        let mut count = 0;
        for sheet in ends {
            let (end, is_outer, by) = (sheet.at, sheet.is_outer, sheet.past);
            if by > MOST_BEYOND {
                bare.push(EdgeNote::Overhang {
                    wall: c.wall.id,
                    at_start,
                    by,
                });
            }
            // Further out it lies on the framing of the other wall.
            if end < c.u0 + EPS
                || end > c.u1 - EPS
                || is_nailed(behind(&b.out, is_outer), end, at_start)
            {
                continue;
            }
            let place = if at_start {
                (end + NAILING - w, end + NAILING)
            } else {
                (end - NAILING, end - NAILING + w)
            };
            // Where another stud is in its way it stands beside that, on the side where the edge needs it.
            let in_way = full
                .iter()
                .filter(|(lo, hi)| place.0 < hi - EPS && place.1 > lo + EPS);
            let beside = in_way.flat_map(|(lo, hi)| [(lo - w, *lo), (*hi, hi + w)]);
            let mut places = std::iter::once(place).chain(beside);
            let holds = |place: &(f64, f64)| {
                let studs = [*place].into_iter().chain(behind(&b.out, is_outer));
                is_nailed(studs, end, at_start)
            };
            let place = places.find(|place| is_free(&full, *place) && holds(place));
            let Some(place) = place else {
                continue;
            };
            count += 1;
            let key = counted(&format!("corner-stud-{word}"), count);
            if uprights.stand(&mut b, key, MemberRole::CornerStud, place, whole, None)? {
                full.push(place);
                axes.push((place.0 + place.1) / 2.0);
            }
        }
    }

    // Studs beside the openings. First the ones that carry the lintel, which may not touch
    // anything; then the full-height ones, which give way to a neighbour that is too close.
    let mut jacks: Vec<(f64, f64, OpeningId)> = Vec::new();
    for place in &places {
        let op = place.op;
        for index in 0..op.rules.jacks {
            let out = f64::from(index) * w;
            let left = (op.x0 - out - w, op.x0 - out, "left");
            for (lo, hi, side) in [left, (op.x1 + out, op.x1 + out + w, "right")] {
                let other = jacks
                    .iter()
                    .find(|jack| lo < jack.1 - EPS && hi > jack.0 + EPS)
                    .map(|jack| jack.2);
                if lo < c.u0 - EPS
                    || hi > c.u1 + EPS
                    || conflicts(&full, lo, hi, 0.0)
                    || other.is_some()
                {
                    return Err(WallError::OpeningTooClose {
                        opening: op.id,
                        other,
                    });
                }
                let key = counted(&format!("o{}/jack-{side}", op.id.0), index);
                let what = (key, MemberRole::Jack);
                uprights.stand_to(&mut b, what, (lo, hi), op.zt, Some(op.id))?;
                jacks.push((lo, hi, op.id));
            }
        }
        // Nor may anything of a drawn frame but its studs from plate to plate.
        let Some(fits) = &place.drawn else {
            continue;
        };
        for fit in fits.all.iter().filter(|fit| !fit.is_full()) {
            let (lo, hi) = fit.along();
            if fits.is_in_framing(fit) {
                let mut others = jacks.iter().filter(|jack| jack.2 != op.id);
                let other = others.find(|jack| lo < jack.1 - EPS && hi > jack.0 + EPS);
                let other = other.map(|jack| jack.2);
                let is_beyond = lo < c.u0 - EPS || hi > c.u1 + EPS;
                if is_beyond || other.is_some() || conflicts(&full, lo, hi, 0.0) {
                    return Err(WallError::OpeningTooClose {
                        opening: op.id,
                        other,
                    });
                }
                jacks.push((lo, hi, op.id));
            }
            let key = format!("o{}/part{}", op.id.0, fit.number());
            put(&mut b, &uprights, key, fit, Some(op.id))?;
        }
    }
    // Then those that belong to the upper edge. Over an opening they stand on the lintel.
    let mut on_lintels: Vec<(f64, f64)> = Vec::new();
    for Fixed { key, role, lo, hi } in fixed_studs(&edge, &soffit, w) {
        if lo < c.u0 - EPS || hi > c.u1 + EPS || conflicts(&full, lo, hi, 0.0) {
            continue;
        }
        let over = places.iter().find(|place| place.is_in_way((lo, hi)));
        let Some((place, (from, to))) = over.map(|place| (place, place.span)) else {
            if uprights.stand(&mut b, key, role, (lo, hi), whole, None)? {
                full.push((lo, hi));
                axes.push((lo + hi) / 2.0);
            }
            continue;
        };
        if lo >= from - EPS && hi <= to + EPS {
            let op = place.op;
            let key = format!("o{}/{key}", op.id.0);
            // A post carries its purlin however short it is.
            let least = match role {
                MemberRole::Post => MIN_PIECE,
                _ => MIN_CRIPPLE - EPS,
            };
            let foot = (place.above((lo, hi)), least);
            if uprights.stand(&mut b, key, role, (lo, hi), foot, Some(op.id))? {
                on_lintels.push((lo, hi));
            }
        }
    }
    for place in &mut places {
        let op = place.op;
        let before = full.clone();
        if let Some(fits) = &place.drawn {
            for fit in fits.all.iter().filter(|fit| fit.is_full()) {
                let (lo, hi) = fit.along();
                let mut others = jacks.iter().filter(|jack| jack.2 != op.id);
                let gives_way = lo < c.u0 - EPS
                    || hi > c.u1 + EPS
                    || conflicts(&before, lo, hi, 0.0)
                    || others.any(|jack| lo < jack.1 - EPS && hi > jack.0 + EPS);
                let is_inside = fits.is_in_framing(fit);
                if is_inside && gives_way {
                    continue;
                }
                let key = format!("o{}/part{}", op.id.0, fit.number());
                put(&mut b, &uprights, key, fit, Some(op.id))?;
                if is_inside {
                    full.push((lo, hi));
                }
                axes.extend(fits.axis(fit));
            }
            continue;
        }
        let (from, to) = place.span;
        place.zone = (from, to);
        for (side, outwards) in [("left", -1.0), ("right", 1.0)] {
            for index in 0..op.rules.kings {
                let out = f64::from(index) * w;
                let lo = if outwards < 0.0 {
                    from - out - w
                } else {
                    to + out
                };
                let hi = lo + w;
                let near_jack = jacks.iter().any(|jack| {
                    jack.2 != op.id && (lo - jack.1).max(jack.0 - hi) < r.min_clear - EPS
                });
                if lo < c.u0 - EPS
                    || hi > c.u1 + EPS
                    || conflicts(&before, lo, hi, r.min_clear)
                    || near_jack
                {
                    break;
                }
                let key = counted(&format!("o{}/king-{side}", op.id.0), index);
                let role = MemberRole::King;
                if !uprights.stand(&mut b, key, role, (lo, hi), whole, Some(op.id))? {
                    break;
                }
                full.push((lo, hi));
                axes.push((lo + hi) / 2.0);
                place.zone = (place.zone.0.min(lo), place.zone.1.max(hi));
            }
        }
    }
    let mut obstacles = full.clone();
    obstacles.extend(places.iter().map(|place| place.zone));

    // The grid.
    let mut placed_right = f64::NEG_INFINITY;
    let lines = grid_lines(r.start_edge, c.geo.length, r.spacing, 0.0, c.u0, c.u1);
    for (number, a) in lines.iter().copied() {
        let (il, ir) = (a - w / 2.0, a + w / 2.0);
        if full.iter().any(|&(lo, hi)| a > lo - EPS && a < hi + EPS) {
            continue;
        }
        let mut handled = false;
        for place in &places {
            let (op, rules) = (place.op, &place.op.rules);
            if let Some(fits) = &place.drawn {
                if il >= place.zone.1 - EPS || ir <= place.zone.0 + EPS {
                    continue;
                }
                let what = (&place.op, fits);
                if rules.cripples && fill(&mut b, &uprights, what, (il, ir), &label(number))? {
                    axes.push(a);
                }
                handled = true;
                break;
            }
            let (lintel_lo, lintel_hi) = place.span;
            if il >= lintel_lo - EPS && ir <= lintel_hi + EPS {
                if rules.cripples {
                    let has_above = place.closed_above
                        || (!conflicts(&on_lintels, il, ir, r.min_clear)
                            && uprights.stand(
                                &mut b,
                                format!("o{}/above{}", op.id.0, label(number)),
                                MemberRole::CrippleAbove,
                                (il, ir),
                                (op.zt + place.lintel.up, MIN_CRIPPLE - EPS),
                                Some(op.id),
                            )?);
                    let in_open = il >= op.x0 - EPS && ir <= op.x1 + EPS;
                    let below_to = op.zb - rules.sill_thickness - place.sill_more;
                    let has_below = in_open && place.sill;
                    if has_below && below_to - base.highest((il, ir)) >= MIN_CRIPPLE - EPS {
                        let key = format!("o{}/below{}", op.id.0, label(number));
                        let what = (key, MemberRole::CrippleBelow);
                        let to = Some(op.id);
                        uprights.stand_to(&mut b, what, (il, ir), below_to, to)?;
                    }
                    let straddles = !in_open
                        && ((il < op.x0 - EPS && ir > op.x0 + EPS)
                            || (il < op.x1 - EPS && ir > op.x1 + EPS));
                    // Timber from the opening to the plate, be it a stud or the lintel itself.
                    if has_above && !straddles && !place.lintel.is_behind(depth) {
                        axes.push(a);
                    }
                }
                handled = true;
                break;
            }
            if il < place.zone.1 - EPS && ir > place.zone.0 + EPS {
                handled = true;
                break;
            }
        }
        if handled {
            continue;
        }
        let mut previous = placed_right;
        let mut next = f64::INFINITY;
        for &(lo, hi) in &obstacles {
            if (lo + hi) / 2.0 < a {
                previous = previous.max(hi);
            } else {
                next = next.min(lo);
            }
        }
        let lowest = (previous + r.min_clear + w / 2.0).max(c.u0 + w / 2.0);
        let highest = (next - r.min_clear - w / 2.0).min(c.u1 - w / 2.0);
        let position = if a >= lowest - EPS && a <= highest + EPS {
            Some(a)
        } else if r.too_close == TooCloseAction::Move && lowest <= highest + EPS {
            Some(a.max(lowest).min(highest.max(lowest)))
        } else {
            None
        };
        if let Some(p) = position {
            let key = format!("stud{}", label(number));
            let place = (p - w / 2.0, p + w / 2.0);
            if uprights.stand(&mut b, key, MemberRole::Stud, place, whole, None)? {
                placed_right = place.1;
                axes.push(p);
            }
        }
    }
    let grid = Grid {
        spacing: r.spacing,
        clear: r.min_clear,
        width: w,
        lines,
        full: full.clone(),
    };
    // Where a line of the grid was left out and the field is wider than the grid now, a stud stands aside.
    let mut bars: Vec<Bar> = Vec::new();
    for m in b.out.iter().filter(|m| is_whole_stud(m, (t0, t1))) {
        bars.push(Bar::new((m.wall_min.x, m.wall_max.x)));
    }
    // Drawn ones as well, from plate to plate and as deep as the framing.
    for fits in at_ends.iter().flatten() {
        let whole = fits.all.iter().filter(|fit| fits.axis(fit).is_some());
        bars.extend(whole.map(|fit| Bar::new(fit.along())));
    }
    for place in &places {
        let (from, to) = place.zone;
        let side = if place.drawn.is_none() && op_has_studs(&place.op.rules) {
            w
        } else {
            0.0
        };
        bars.push(Bar {
            opens: true,
            ..Bar::new((from, from + side))
        });
        bars.push(Bar::new((to - side, to)));
    }
    let within = (c.u0 + w / 2.0, c.u1 - w / 2.0);
    for (key, middle) in grid.missing(&b, "stud", bars, within) {
        let place = (middle - w / 2.0, middle + w / 2.0);
        if uprights.stand(&mut b, key, MemberRole::Stud, place, whole, None)? {
            axes.push(middle);
        }
    }
    let largest = largest_sheet(c);
    for place in &mut places {
        if place.drawn.is_some() {
            continue;
        }
        let (op, rules) = (place.op, place.op.rules);
        if rules.cripples {
            short_studs(&mut b, &uprights, &grid, (place, &on_lintels))?;
        }
        // A sheet that cannot reach from one side of the opening to the other has its joint over it, and the lintel
        // is packed out to both faces. Otherwise no joint lies there.
        let (from, to) = place.zone;
        let is_wide = to - from - w > largest.unwrap_or(f64::INFINITY);
        if place.lintel.is_behind(depth) && is_wide {
            place.packed = true;
            let above = b
                .out
                .iter()
                .filter(|m| m.opening == Some(op.id) && m.role == MemberRole::CrippleAbove);
            let above: Vec<f64> = above.map(|m| (m.wall_min.x + m.wall_max.x) / 2.0).collect();
            let mut joints = above;
            if place.closed_above {
                let lines = grid_lines(r.start_edge, c.geo.length, r.spacing, 0.0, op.x0, op.x1);
                joints.extend(lines.into_iter().map(|(_, line)| line));
            }
            // The joint goes on under the sill.
            let below_to = op.zb - rules.sill_thickness - place.sill_more;
            let is_open_below = place.sill && below_to > base.lowest((op.x0, op.x1)) + EPS;
            let below = |joint: &f64| {
                let own = |m: &Member| {
                    m.opening == Some(op.id)
                        && m.role == MemberRole::CrippleBelow
                        && (f64::midpoint(m.wall_min.x, m.wall_max.x) - joint).abs() < LITTLE
                };
                !is_open_below || b.out.iter().any(own)
            };
            axes.extend(joints.into_iter().filter(below));
        }
    }

    // Lintels and sills.
    for place in places.iter().filter(|place| place.drawn.is_none()) {
        let (op, r) = (place.op, &place.op.rules);
        let (lintel_lo, lintel_hi) = place.span;
        let Lintel {
            pieces: n_lintel,
            across: lintel_across,
            ..
        } = place.lintel;
        for i in 0..n_lintel {
            // Of timbers that lie on each other the top one is thicker.
            let more = if r.lintel_on_edge || i + 1 == n_lintel {
                place.lintel_more
            } else {
                0.0
            };
            let (lo, hi) = if r.lintel_on_edge {
                let gap = if n_lintel > 1 {
                    (depth - r.lintel_small) / (n_lintel - 1) as f64
                } else {
                    0.0
                };
                let start = if n_lintel > 1 {
                    t0 + i as f64 * gap
                } else {
                    t0 + (depth - r.lintel_small) / 2.0
                };
                (
                    v(lintel_lo, start, op.zt),
                    v(
                        lintel_hi,
                        start + r.lintel_small,
                        op.zt + r.lintel_large + more,
                    ),
                )
            } else {
                let start = t0 + (depth - lintel_across) / 2.0;
                let z0 = op.zt + i as f64 * r.lintel_small;
                (
                    v(lintel_lo, start, z0),
                    v(lintel_hi, start + lintel_across, z0 + r.lintel_small + more),
                )
            };
            b.add(
                format!("o{}/lintel{}", op.id.0, i + 1),
                MemberRole::Lintel,
                lo,
                hi,
                Some(op.id),
            )?;
        }
        if place.packed {
            let free = (depth - lintel_across) / 2.0;
            let top = op.zt + place.lintel.up + place.lintel_more;
            for (side, start) in [("inside", t0), ("outside", t1 - free)] {
                b.add(
                    format!("o{}/lintel-{side}", op.id.0),
                    MemberRole::Packing,
                    v(lintel_lo, start, op.zt),
                    v(lintel_hi, start + free, top),
                    Some(op.id),
                )?;
            }
        }
        if place.sill {
            b.add(
                format!("o{}/sill", op.id.0),
                MemberRole::Sill,
                v(op.x0, t0, op.zb - r.sill_thickness - place.sill_more),
                v(op.x1, t1, op.zb),
                Some(op.id),
            )?;
        }
    }

    blocking(input, &mut b, &places, (t0, t1), (&base, &soffit))?;
    for footprint in input.tees {
        if footprint.rules.base == Backing::Noggings {
            back_with_noggings(&mut b, &places, footprint, &lies, (&base, &soffit))?;
        }
    }
    for (role, rules) in [
        (MemberRole::BottomPlate, &foot),
        (MemberRole::TopPlate, &head),
    ] {
        let own = b.out.iter_mut().filter(|member| member.role == role);
        for member in own.filter(|_| !rules.material.is_empty()) {
            member.material.clone_from(&rules.material);
        }
    }
    axes.sort_by(f64::total_cmp);
    let ends = at_ends.iter().flatten().map(|fits| (fits, None));
    let own = places.iter();
    let own = own.filter_map(|place| Some((place.drawn.as_ref()?, Some(place.op.id))));
    let notes = own.chain(ends);
    let notes = notes.flat_map(|(fits, opening)| fits.overlaps((wall, opening)));
    Ok(FrameOutput {
        notes: notes.collect(),
        edges: bare,
        panels: b.panels,
        members: b.out,
        support_axes: axes,
    })
}

fn blocking(
    input: &FrameInput,
    b: &mut Builder,
    places: &[Place],
    (t0, t1): (f64, f64),
    (base, soffit): (&Foot, &Soffit),
) -> Result<()> {
    let r = input.rules;
    let c = input.ctx;
    let thickness = r.stud_width;
    let (zs0, zs1) = (base.lowest((c.u0, c.u1)), soffit.highest());
    let mut heights = input.blocking.to_vec();
    heights.sort_by(f64::total_cmp);
    heights.dedup_by(|a, z| (*a - *z).abs() < 0.5);
    if r.blocking_at_sheet_joints && zs1 - zs0 >= thickness {
        // A joint that lies on a plate needs nothing behind it. Beside a plate, the row moves up to it
        // and still carries the joint. A row that is there already serves for joints close to it.
        let half = thickness / 2.0;
        let between = |joint: &&f64| **joint > zs0 + EPS && **joint < zs1 - EPS;
        for joint in input.joint_heights.iter().filter(between) {
            let row = joint.clamp(zs0 + half, zs1 - half);
            if heights.iter().all(|other| (other - row).abs() >= thickness) {
                heights.push(row);
            }
        }
        heights.sort_by(f64::total_cmp);
    }
    for (n, &height) in heights.iter().enumerate() {
        let (z0, z1) = (height - thickness / 2.0, height + thickness / 2.0);
        let mut joints = input.joint_heights.iter();
        let is_joint = joints.any(|joint| *joint > z0 - EPS && *joint < z1 + EPS);
        let least = if is_joint { MIN_BLOCKING } else { MIN_NOGGING };
        if z0 < zs0 - EPS || z1 > zs1 + EPS {
            // The wall has room for it, but this element does not under its slope.
            if !c.segment.is_whole() {
                continue;
            }
            return Err(WallError::BlockingOutside {
                wall: input.ctx.wall.id,
                height,
            });
        }
        let mut standing: Vec<(f64, f64)> = b
            .out
            .iter()
            .filter(|m| {
                let is_cut = |end| m.cuts.iter().any(|cut| cut.end == end);
                let top = if is_cut(MemberEnd::End) {
                    z0
                } else {
                    z1 - 2.0 * EPS
                };
                let bottom = if is_cut(MemberEnd::Start) {
                    z1
                } else {
                    z0 + 2.0 * EPS
                };
                m.role.is_vertical() && m.wall_min.z <= bottom - EPS && m.wall_max.z >= top + EPS
            })
            .map(|m| (m.wall_min.x, m.wall_max.x))
            .collect();
        // Where a slope closes the bay at the end, the row runs against it.
        for place in [c.u0, c.u1] {
            let around = (place - 1.0, place + 1.0);
            if soffit.lowest(around) < z0 - EPS || base.highest(around) > z1 + EPS {
                standing.push((place, place));
            }
        }
        standing.sort_by(|a, z| a.0.total_cmp(&z.0).then(a.1.total_cmp(&z.1)));
        let timbers: Vec<(DVec3, DVec3)> = b
            .out
            .iter()
            .filter(|m| {
                let role = m.role;
                matches!(
                    role,
                    MemberRole::Lintel | MemberRole::Packing | MemberRole::Sill | MemberRole::Drawn
                )
            })
            .map(|m| (m.wall_min, m.wall_max))
            .collect();
        let mut index = 0;
        for pair in standing.windows(2) {
            let (Some(left), Some(right)) = (pair.first(), pair.get(1)) else {
                continue;
            };
            let (from, to) = (left.1, right.0);
            if to - from < least - EPS {
                continue;
            }
            let in_opening = places.iter().any(|place| {
                from < place.op.x1 - EPS
                    && to > place.op.x0 + EPS
                    && z0 < place.op.zt - EPS
                    && z1 > place.op.zb + EPS
            });
            let on_timber = timbers.iter().any(|(lo, hi)| {
                from < hi.x - EPS && to > lo.x + EPS && z0 < hi.z - EPS && z1 > lo.z + EPS
            });
            if in_opening || on_timber {
                continue;
            }
            for shape in soffit.bands((from, to), (z0, z1)) {
                let shape = base.above(&shape);
                let is_full = extent(&shape, DVec2::Y).0 < z0 + EPS;
                if !is_full || area(&shape) < least * thickness - EPS {
                    continue;
                }
                let key = format!("blocking{n}-{index}");
                let slab = Slab { shape, t: (t0, t1) };
                let role = MemberRole::Blocking;
                b.add_slab(key, role, slab, DVec2::X, None, [None, None])?;
                index += 1;
            }
        }
    }
    Ok(())
}
