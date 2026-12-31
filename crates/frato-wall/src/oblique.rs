//! Walls that meet at an angle that is not square. Every layer ends there in an upright plane that stands
//! askew in the wall: at a side of the other wall if one of them runs through, or in the plane that halves
//! the corner. What stands upright keeps to where the whole layer has room, and the last stud gets the
//! slanting side. Plates, lying battens and sheets run out to the plane and are cut along it.
//! Specification: `docs/specs/wall.md`, section 6.

use frato_geom::{DVec2, DVec3, Plane};

use crate::builder::LayerCtx;
use crate::edge::{Edge, Foot, area, clip, extent};
use crate::error::{Result, WallError};
use crate::junction::{Block, Zones, projection};
use crate::output::{Bevel, Member, MemberRole, Panel, RectSection};
use crate::place::{EPS, WallGeo, place_shape};

/// Cosine of the greatest turn from one wall to the next at which the corner is halved: 60 degrees, and half a
/// degree more for places that were rounded. Where it is sharper, one wall runs through.
const HALVED: f64 = 0.4924;
/// The same if the caller said which wall runs through: 30 degrees and that half. At a flatter corner the plates of
/// that wall would end in tips half a metre long and more.
const HALVED_ANYWAY: f64 = 0.8616;
/// An end that is askew by less than this is square, in millimetres.
const LEAST: f64 = 0.5;
/// A stud gets the slanting side itself if it becomes no wider than so many times its width. Otherwise a
/// timber of its own fills the tip.
const WIDEST: f64 = 2.5;

/// How far a layer reaches beyond the end of the base line, at the depth where it begins and at the one
/// where it ends. Negative: it ends before that point.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub(crate) struct Slant {
    pub near: f64,
    pub far: f64,
}

impl Slant {
    pub fn most(&self) -> f64 {
        self.near.max(self.far)
    }

    pub fn least(&self) -> f64 {
        self.near.min(self.far)
    }
}

/// One of two walls at a corner: the unit vectors that lead away from it along the wall and into its body,
/// and its layers.
pub(crate) struct Arm<'a> {
    pub along: DVec2,
    pub body: DVec2,
    pub zones: &'a Zones,
}

impl Arm<'_> {
    /// How far the line at depth `t` goes on beyond the corner to the depth `s` of the other wall.
    fn reach(&self, t: f64, other: &Arm, s: f64) -> f64 {
        projection(self.along, self.body, t, other.along, other.body, s)
    }

    /// How far the framing of the other wall reaches beyond the corner, on both faces of the framing of this one.
    pub fn framing_of(&self, other: &Arm) -> Option<Slant> {
        let is_framed = |arm: &Arm| arm.zones.framing < arm.zones.roles.len();
        let (from, to) = self.zones.range(self.zones.framing);
        let (s0, s1) = other.zones.range(other.zones.framing);
        let most = |t: f64| self.reach(t, other, s0).max(self.reach(t, other, s1));
        (is_framed(self) && is_framed(other)).then(|| Slant {
            near: most(from),
            far: most(to),
        })
    }

    /// One end for each layer, by the depths it fills and its block.
    fn layers(&self, blocks: &[Block], slant: impl Fn((f64, f64), &Block) -> Slant) -> Vec<Slant> {
        let layers = blocks.iter().enumerate();
        let layers = layers.map(|(layer, block)| slant(self.zones.range(layer), block));
        layers.collect()
    }

    /// Where the layers end if each goes up to a depth of the other wall.
    pub fn butted(
        &self,
        other: &Arm,
        blocks: &[Block],
        depth: impl Fn(&Block) -> f64,
    ) -> Vec<Slant> {
        self.layers(blocks, |(from, to), block| Slant {
            near: self.reach(from, other, depth(block)),
            far: self.reach(to, other, depth(block)),
        })
    }

    /// Where the layers end if the corner is halved: every block from the corner of the lines where it begins in
    /// both walls to that of the lines where it ends.
    pub fn mitred(&self, other: &Arm, blocks: &[Block]) -> Vec<Slant> {
        self.layers(blocks, |(from, to), block| {
            let ((t0, t1), (s0, s1)) = (block.own, block.other);
            let (first, last) = (self.reach(t0, other, s0), self.reach(t1, other, s1));
            let at = |t: f64| first + (last - first) * (t - t0) / (t1 - t0).max(EPS);
            Slant {
                near: at(from),
                far: at(to),
            }
        })
    }

    /// The same for a bend that is hardly one: every line of the wall ends in the plane that halves it, whatever lies there
    /// in the other wall, as in one line. Between lines of different depths the corner would be metres long.
    pub fn bisected(&self, other: &Arm) -> Vec<Slant> {
        let layers = (0..self.zones.thickness.len()).map(|layer| {
            let (from, to) = self.zones.range(layer);
            Slant {
                near: self.reach(from, other, from),
                far: self.reach(to, other, to),
            }
        });
        layers.collect()
    }
}

/// Whether two walls that lead away from a corner like this share it by halves. `is_said`: the caller wants
/// one of them to run through.
pub(crate) fn is_halved(a: DVec2, b: DVec2, is_said: bool) -> bool {
    -a.dot(b) > if is_said { HALVED_ANYWAY } else { HALVED }
}

/// The upright plane in which a layer ends, seen from above: the place along the wall and the depth, where
/// the layer begins and where it ends.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Cut {
    at_start: bool,
    near: DVec2,
    far: DVec2,
}

impl Cut {
    /// At the `place` where the layer would end by itself, and as much further out as it reaches.
    pub fn new(at_start: bool, place: f64, slant: Slant, (ta, tb): (f64, f64)) -> Self {
        let beyond = |reach: f64| {
            if at_start {
                place - reach
            } else {
                place + reach
            }
        };
        let mut near = DVec2::new(beyond(slant.near), ta);
        let mut far = DVec2::new(beyond(slant.far), tb);
        if (near.x - far.x).abs() < LEAST {
            let square = beyond(slant.least());
            (near.x, far.x) = (square, square);
        }
        Self {
            at_start,
            near,
            far,
        }
    }

    /// Its place along the wall at a depth.
    pub fn at(&self, t: f64) -> f64 {
        let part = (t - self.near.y) / (self.far.y - self.near.y).max(EPS);
        self.near.x + (self.far.x - self.near.x) * part
    }

    /// Up to where the wall has room over the whole of this depth, and the furthest place it reaches in it.
    fn places(&self, (t0, t1): (f64, f64)) -> (f64, f64) {
        let (a, b) = (self.at(t0), self.at(t1));
        if self.at_start {
            (a.max(b), a.min(b))
        } else {
            (a.min(b), a.max(b))
        }
    }

    /// Where the layer ends: what lies runs out to the tip, what stands keeps to where it has room.
    pub fn end(&self, stands: bool) -> f64 {
        let (room, tip) = self.places((self.near.y, self.far.y));
        if stands { room } else { tip }
    }

    pub(crate) fn is_square(&self) -> bool {
        self.near.x == self.far.x
    }

    fn bevel(&self, geo: &WallGeo) -> Result<Bevel> {
        let way = (self.far - self.near).normalize_or(DVec2::Y);
        let out = if self.at_start {
            way.perp()
        } else {
            -way.perp()
        };
        let origin = geo.world(DVec3::new(self.near.x, self.near.y, 0.0));
        Ok(Bevel {
            at_start: self.at_start,
            plane: Plane::new(origin, geo.d * out.x + geo.b * out.y)?,
            line: [self.near, self.far],
        })
    }

    /// The cut through a part that fills this much along the wall and across it, if it is in its way.
    /// The left or right edge of a guest seen in the host's local depth.
    /// No carpentry allowance here: the two faces must coincide.
    pub fn contact(at_start: bool, at: f64, shift: f64, near: f64, far: f64) -> Self {
        Self {
            at_start,
            near: DVec2::new(at + shift * near, near),
            far: DVec2::new(at + shift * far, far),
        }
    }

    pub fn through(&self, geo: &WallGeo, lo: DVec3, hi: DVec3) -> Result<Option<Bevel>> {
        let (room, _) = self.places((lo.y, hi.y));
        let is_in_the_way = if self.at_start {
            lo.x < room - EPS
        } else {
            hi.x > room + EPS
        };
        let is_cut = !self.is_square() && is_in_the_way;
        is_cut.then(|| self.bevel(geo)).transpose()
    }
}

/// Lets the plates of a framing layer run out to the planes in which it ends, and gives the studs that
/// stand there the slanting side. The timbers were laid out as if the layer ended square where it still has
/// room.
pub(crate) fn finish_framing(ctx: &LayerCtx, members: &mut Vec<Member>) -> Result<()> {
    for cut in ctx.ends.iter().filter(|cut| !cut.is_square()) {
        let room = cut.end(true);
        let mut tips = Vec::new();
        for member in members.iter_mut() {
            let (lo, hi) = (member.wall_min, member.wall_max);
            let end = if cut.at_start { lo.x } else { hi.x };
            if (end - room).abs() > EPS {
                continue;
            }
            let (_, tip) = cut.places((lo.y, hi.y));
            let is_plate = matches!(member.role, MemberRole::BottomPlate | MemberRole::TopPlate);
            let width = hi.x - lo.x;
            if is_plate
                || member.role == MemberRole::EndStud
                    && width + (tip - room).abs() <= WIDEST * width
            {
                stretch(ctx.geo, member, (room, tip), false)?;
            } else if member.role == MemberRole::EndStud {
                let mut timber = member.clone();
                timber.key = ctx.key(if cut.at_start { "tip-start" } else { "tip-end" });
                stretch(ctx.geo, &mut timber, (room, tip), true)?;
                timber.bevels.push(cut.bevel(ctx.geo)?);
                tips.push(timber);
                continue;
            } else {
                continue;
            }
            member.bevels.push(cut.bevel(ctx.geo)?);
        }
        members.append(&mut tips);
    }
    Ok(())
}

fn finish_ends(ctx: &LayerCtx, lo: DVec3, hi: DVec3, bevels: &mut Vec<Bevel>) -> Result<()> {
    for cut in &ctx.ends {
        bevels.extend(cut.through(ctx.geo, lo, hi)?);
    }
    for (guest, [left, right]) in &ctx.oblique {
        let cut = if hi.x <= left.end(false) + EPS {
            left
        } else if lo.x >= right.end(false) - EPS {
            right
        } else {
            return Err(WallError::ObliqueTee {
                host: ctx.wall.id,
                guest: *guest,
            });
        };
        bevels.extend(cut.through(ctx.geo, lo, hi)?);
    }
    Ok(())
}

/// Cuts the lying battens of a layer along the planes in which it ends.
pub(crate) fn finish_battens(ctx: &LayerCtx, members: &mut [Member]) -> Result<()> {
    for member in members {
        finish_ends(ctx, member.wall_min, member.wall_max, &mut member.bevels)?;
    }
    Ok(())
}

/// The same for sheets.
pub(crate) fn finish_sheets(ctx: &LayerCtx, panels: &mut [Panel]) -> Result<()> {
    for panel in panels {
        finish_ends(ctx, panel.wall_min, panel.wall_max, &mut panel.bevels)?;
    }
    Ok(())
}

/// Moves an end of a timber from one place along the wall to another one, along its edges. With `alone` only
/// what lies between both is left.
fn stretch(geo: &WallGeo, member: &mut Member, (from, to): (f64, f64), alone: bool) -> Result<()> {
    let shape = &member.shape;
    let is_there = |corner: &DVec2| (corner.x - from).abs() <= EPS;
    let previous = shape.iter().cycle().skip(shape.len().max(1) - 1);
    let nexts = shape.iter().cycle().skip(1);
    let moved = shape.iter().zip(previous).zip(nexts);
    let moved = moved.map(|((corner, before), after)| {
        if !is_there(corner) {
            return *corner;
        }
        let way = *corner - if is_there(before) { *after } else { *before };
        let slope = if way.x.abs() > EPS {
            way.y / way.x
        } else {
            0.0
        };
        DVec2::new(to, corner.y + (to - from) * slope)
    });
    let mut shape: Vec<DVec2> = moved.collect();
    if alone {
        shape = clip(&shape, DVec2::X * from, DVec2::X * (from - to).signum());
    }
    let upright = member.role.is_vertical();
    let along = member.frame.x();
    let axis = if upright {
        DVec2::Y
    } else {
        DVec2::new(along.dot(geo.d), along.z)
    };
    let placed = place_shape(
        geo,
        &shape,
        (member.wall_min.y, member.wall_max.y),
        axis,
        upright,
    )?;
    // The end that was plumb and square to the wall is gone.
    let out = geo.d * (to - from).signum();
    let is_end = |plane: &Plane| plane.normal().dot(out) > 1.0 - 1e-9;
    member.cuts.retain(|cut| !is_end(&cut.plane));
    member.frame = placed.frame;
    member.length = placed.length;
    member.section = RectSection {
        width: placed.width,
        height: placed.height,
    };
    let ((u0, u1), (h0, h1)) = (extent(&shape, DVec2::X), extent(&shape, DVec2::Y));
    (member.wall_min.x, member.wall_max.x) = (u0, u1);
    (member.wall_min.z, member.wall_max.z) = (h0, h1);
    member.shape = shape;
    Ok(())
}

/// A gable need not be convex. Take each straight stretch of its top down to the foot
/// separately, and cut it at the same planes as the plates and end studs.
pub(crate) fn between_ends(
    geo: &WallGeo,
    cuts: [Cut; 2],
    edge: &Edge,
    foot: Foot,
    across: (f64, f64),
) -> Option<f64> {
    let bevels = cuts
        .iter()
        .filter(|cut| !cut.is_square())
        .map(|cut| cut.bevel(geo));
    let bevels = bevels.collect::<Result<Vec<_>>>().ok()?;
    let parts = edge.pieces().iter().map(|piece| {
        let (a, b) = (piece.from, piece.to);
        let low = foot.lowest((a.x, b.x)).min(a.y).min(b.y);
        let shape = foot.above(&[DVec2::new(a.x, low), DVec2::new(b.x, low), b, a]);
        volume(&shape, across, &bevels)
    });
    Some(parts.sum())
}

/// The volume of a convex shape in the plane of the wall that fills a depth, without what the bevels take.
pub(crate) fn volume(shape: &[DVec2], (t0, t1): (f64, f64), bevels: &[Bevel]) -> f64 {
    if bevels.is_empty() {
        return area(shape) * (t1 - t0);
    }
    let left_at = |t: f64| {
        let shape = bevels.iter().fold(shape.to_vec(), |shape, bevel| {
            let out = if bevel.at_start { -DVec2::X } else { DVec2::X };
            clip(&shape, DVec2::X * bevel.at(t), out)
        });
        area(&shape)
    };
    // Between the depths at which a plane passes a corner of the shape, and those where two of them cross,
    // the area is a polynomial of the second degree in the depth, and the rule of Simpson is exact.
    let mut depths = vec![t0, t1];
    for bevel in bevels {
        depths.extend(shape.iter().filter_map(|corner| bevel.depth_at(corner.x)));
    }
    if let [one, other] = bevels {
        depths.extend(one.crossing(other));
    }
    depths.retain(|t| (t0..=t1).contains(t));
    depths.sort_by(f64::total_cmp);
    let steps = depths.iter().zip(depths.iter().skip(1));
    let parts = steps.map(|(from, to)| {
        let middle = left_at((from + to) / 2.0);
        (to - from) * (left_at(*from) + 4.0 * middle + left_at(*to)) / 6.0
    });
    parts.sum()
}

impl Bevel {
    /// Where the plane is along the wall at a depth.
    fn at(&self, t: f64) -> f64 {
        let [near, far] = self.line;
        near.x + (far.x - near.x) * (t - near.y) / (far.y - near.y).max(EPS)
    }

    /// The depth at which it passes a place along the wall.
    fn depth_at(&self, u: f64) -> Option<f64> {
        let [near, far] = self.line;
        let way = far.x - near.x;
        (way.abs() > EPS).then(|| near.y + (far.y - near.y) * (u - near.x) / way)
    }

    /// The depth at which two of them are at one place.
    fn crossing(&self, other: &Self) -> Option<f64> {
        let (from, to) = (self.at(0.0) - other.at(0.0), self.at(1.0) - other.at(1.0));
        ((to - from).abs() > 1e-9).then(|| -from / (to - from))
    }
}
