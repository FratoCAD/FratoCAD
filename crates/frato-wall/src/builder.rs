//! Collects the members of one layer of one wall.

use frato_geom::{DVec2, DVec3, Frame, Plane, Region};

use crate::detail::OpeningRules;
use crate::drawn::{Direction, Fit};
use crate::edge::{Edge, Foot, clip, extent};
use crate::error::{Result, WallError};
use crate::model::{Opening, OpeningId, Wall};
use crate::oblique::Cut;
use crate::output::{Member, MemberCut, MemberEnd, MemberRole, Panel, RectSection};
use crate::place::{Axis, EPS, Placed, WallGeo, place_box, place_shape};
use crate::segment::Segment;

/// More members than this in one layer of a wall are refused, and more sheets.
pub(crate) const MAX_MEMBERS_PER_WALL: usize = 4000;
/// Shortest member that is still made, in millimetres.
pub(crate) const MIN_PIECE: f64 = 10.0;
/// A cut that takes less than this is none.
const SLIVER: f64 = 0.01;

/// An opening in the wall's own coordinates: `x0..x1` along the wall, `zb..zt` in height.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Op {
    pub id: OpeningId,
    pub x0: f64,
    pub x1: f64,
    pub zb: f64,
    pub zt: f64,
    /// What stands around it.
    pub rules: OpeningRules,
}

impl Op {
    pub fn new(wall: &Wall, opening: &Opening) -> Self {
        Self {
            id: opening.id,
            x0: opening.position,
            x1: opening.position + opening.width,
            zb: opening.sill,
            zt: opening.sill + opening.height,
            rules: wall.opening_rules(opening),
        }
    }
}

/// One layer of one wall and the extent it fills.
pub(crate) struct LayerCtx<'a> {
    pub wall: &'a Wall,
    pub geo: &'a WallGeo,
    pub layer: usize,
    /// The layer's depth range from the base line.
    pub ta: f64,
    pub tb: f64,
    /// Along the wall.
    pub u0: f64,
    pub u1: f64,
    /// The lower edge, and its lowest height above the foot of the wall.
    pub foot: Foot,
    pub h0: f64,
    /// The upper edge, from `u0` to `u1`.
    pub edge: Edge,
    /// Where it ends at both ends, also where it does not end square.
    pub ends: [Cut; 2],
    /// What an incoming core displaces in this layer, seen square to the wall.
    pub contacts: frato_geom::Areas,
    pub oblique: Vec<(crate::WallId, [Cut; 2])>,
    /// It is the part above a level wall.
    pub in_gable: bool,
    /// The element of the wall that is built.
    pub segment: &'a Segment,
}

/// What stands where the whole wall wants it: it has the same key in whatever element that is.
const OF_THE_WALL: [&str; 6] = [
    "stud",
    "o",
    "junction-",
    "corner-stud-",
    "end-stud-",
    "corner-part-",
];

impl LayerCtx<'_> {
    /// The key of a part of this layer.
    pub(crate) fn key(&self, place: &str) -> String {
        let part = if self.in_gable { 'g' } else { 'l' };
        let start = self.segment.start.as_ref();
        let own = start.filter(|_| !OF_THE_WALL.iter().any(|known| place.starts_with(known)));
        let own = own.map_or(String::new(), |joint| format!("{}/", joint.name));
        format!("w{}/{part}{}/{own}{place}", self.wall.id.0, self.layer)
    }
}

/// A convex shape in the plane of the wall, `(u, h)`, anticlockwise, and the depth it fills.
#[derive(Debug, Clone)]
pub(crate) struct Slab {
    pub shape: Vec<DVec2>,
    pub t: (f64, f64),
}

/// Members that follow an edge below it, `rows` on each other, each `thick` square to the edge. None
/// reaches below `foot`.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Strips<'a> {
    pub edge: &'a Edge,
    pub role: MemberRole,
    pub rows: u8,
    /// Only the uppermost one, or only the others.
    pub upper: Option<bool>,
    pub thick: f64,
    pub t: (f64, f64),
    pub foot: Foot,
}

pub(crate) struct Builder<'a> {
    pub ctx: &'a LayerCtx<'a>,
    pub out: Vec<Member>,
    /// Sheets of drawn details.
    pub panels: Vec<Panel>,
}

impl<'a> Builder<'a> {
    pub(crate) fn new(ctx: &'a LayerCtx<'a>) -> Self {
        Self {
            ctx,
            out: Vec::new(),
            panels: Vec::new(),
        }
    }

    /// Adds the box `lo..hi` in wall coordinates. Vertical roles run along the height with their
    /// width along the wall; all others run along the wall with their width across it.
    pub(crate) fn add(
        &mut self,
        key: String,
        role: MemberRole,
        lo: DVec3,
        hi: DVec3,
        opening: Option<OpeningId>,
    ) -> Result<()> {
        if (hi - lo).min_element() < EPS {
            return Ok(());
        }
        let (length, width) = if role.is_vertical() {
            (Axis::H, Axis::U)
        } else {
            (Axis::U, Axis::T)
        };
        let placed = place_box(self.ctx.geo, lo, hi, length, width)?;
        let corner = DVec2::new;
        let shape = vec![
            corner(lo.x, lo.z),
            corner(hi.x, lo.z),
            corner(hi.x, hi.z),
            corner(lo.x, hi.z),
        ];
        let t = (lo.y, hi.y);
        self.push(key, role, placed, Slab { shape, t }, Vec::new(), opening)
    }

    /// Adds a convex slab that runs along `axis`. It is cut from a square-ended blank; the cuts at its
    /// ends lie against the `plates` with these keys, the one it stands on and the one over it.
    pub(crate) fn add_slab(
        &mut self,
        key: String,
        role: MemberRole,
        slab: Slab,
        axis: DVec2,
        opening: Option<OpeningId>,
        plates: [Option<&str>; 2],
    ) -> Result<()> {
        let mut slab = slab;
        let c = self.ctx;
        if !c.wall.cross.is_empty()
            && matches!(role, MemberRole::TopPlate | MemberRole::BottomPlate)
        {
            let top = role == MemberRole::TopPlate;
            let (lo, hi) = c.wall.across_layer(c.layer, top);
            if hi - lo > 1.0 {
                for p in &mut slab.shape {
                    let edge = if top {
                        c.edge.pieces().first().map(|piece| piece.at(p.x))
                    } else {
                        Some(c.foot.at(p.x))
                    };
                    if edge.is_some_and(|z| (z - p.y).abs() < EPS) {
                        p.y += if top { hi - lo } else { lo - hi };
                    }
                }
            }
        }
        let Slab { shape, t } = &slab;
        let ((u0, u1), (h0, h1)) = (extent(shape, DVec2::X), extent(shape, DVec2::Y));
        let on = |value: f64, (low, high): (f64, f64)| {
            (value - low).abs() < 1e-9 || (value - high).abs() < 1e-9
        };
        let is_box = |corner: &DVec2| on(corner.x, (u0, u1)) && on(corner.y, (h0, h1));
        if shape.len() == 4 && shape.iter().all(is_box) {
            let (lo, hi) = (DVec3::new(u0, t.0, h0), DVec3::new(u1, t.1, h1));
            return self.add(key, role, lo, hi, opening);
        }
        let ((a0, a1), (s0, s1)) = (extent(shape, axis), extent(shape, axis.perp()));
        if shape.len() < 3 || (a1 - a0).min(s1 - s0).min(t.1 - t.0) < EPS {
            return Ok(());
        }
        let placed = place_shape(self.ctx.geo, shape, *t, axis, role.is_vertical())?;
        let mut cuts = Vec::new();
        for (a, b) in shape.iter().zip(shape.iter().cycle().skip(1)) {
            // Points out of the shape, which runs anticlockwise.
            let normal = -(*b - *a).normalize_or_zero().perp();
            let along = normal.dot(axis);
            let is_whole = along.abs() < 1e-9 || along.abs() > 1.0 - 1e-12;
            if is_whole || a.distance(*b) < SLIVER {
                continue;
            }
            let [below, over] = plates;
            let (end, plate) = if along > 0.0 {
                (MemberEnd::End, over)
            } else {
                (MemberEnd::Start, below)
            };
            let origin = self.ctx.geo.world(DVec3::new(a.x, t.0, a.y));
            cuts.push(MemberCut {
                end,
                plane: Plane::new(origin, self.ctx.geo.along(normal))?,
                plate: plate.map(|key| self.ctx.key(key)),
            });
        }
        self.push(key, role, placed, slab, cuts, opening)
    }

    /// Adds members along the pieces of an edge that are no pockets. Where two pieces meet in a kink the
    /// members are mitred, elsewhere they end plumb. `free` says which stretches of a member are wanted.
    /// `key` gets the row, the number of the piece and that of the stretch.
    pub(crate) fn follow(
        &mut self,
        strips: &Strips,
        free: impl Fn(&[DVec2]) -> Vec<(f64, f64)>,
        key: impl Fn(u8, usize, usize) -> String,
    ) -> Result<()> {
        let Strips {
            edge,
            rows,
            upper,
            thick,
            ..
        } = *strips;
        let far = 1000.0 + 20.0 * f64::from(rows) * thick;
        let built = match upper {
            None => 0..rows,
            Some(false) => 0..rows.saturating_sub(1),
            Some(true) => rows.saturating_sub(1)..rows,
        };
        for row in built {
            for (number, strip) in edge.strips(rows - row - 1, thick) {
                let piece = &strip.piece;
                let along = piece.direction();
                let down = |lines: u8| along.perp() * (-f64::from(lines) * thick);
                let (low, high) = (down(rows - row), down(rows - row - 1));
                let (from, to) = (piece.from - along * far, piece.to + along * far);
                let shape = vec![from + low, to + low, to + high, from + high];
                let cuts = strip.cuts.iter();
                let shape = cuts.fold(shape, |shape, (on, normal)| clip(&shape, *on, *normal));
                let shape = strips.foot.above(&shape);
                if shape.is_empty() {
                    continue;
                }
                for (count, (from, to)) in free(&shape).into_iter().enumerate() {
                    let part = clip(&shape, DVec2::X * from, DVec2::NEG_X);
                    let slab = Slab {
                        shape: clip(&part, DVec2::X * to, DVec2::X),
                        t: strips.t,
                    };
                    let key = key(row, number, count);
                    self.add_slab(key, strips.role, slab, along, None, [None, None])?;
                }
            }
        }
        Ok(())
    }

    /// A member that lies on a foot that slopes, `thick` square to it, from end to end of the layer. It
    /// runs to the tip where the wall ends in one.
    pub(crate) fn on_slope(&self, foot: &Foot, thick: f64) -> Vec<DVec2> {
        let LayerCtx { edge, u0, u1, .. } = self.ctx;
        let top = foot.raised(thick);
        let corner = |u: f64, line: &Foot| DVec2::new(u, line.at(u));
        let mut shape = vec![
            corner(*u0, foot),
            corner(*u1, foot),
            corner(*u1, &top),
            corner(*u0, &top),
        ];
        for piece in edge.pieces() {
            let is_low = |point: DVec2| point.y < top.at(point.x) - EPS;
            if is_low(piece.from) || is_low(piece.to) {
                shape = clip(&shape, piece.from, piece.direction().perp());
            }
        }
        shape
    }

    /// Adds a part of a drawn detail as a box, a timber or a sheet.
    pub(crate) fn add_fit(
        &mut self,
        key: String,
        fit: &Fit,
        opening: Option<OpeningId>,
    ) -> Result<()> {
        let Fit { part, lo, hi, .. } = *fit;
        if !part.is_sheet {
            let role = if fit.is_upright() {
                MemberRole::DrawnUpright
            } else {
                MemberRole::Drawn
            };
            if part.runs != Direction::Across {
                self.add(key, role, lo, hi, opening)?;
            } else {
                let placed = place_box(self.ctx.geo, lo, hi, Axis::T, Axis::U)?;
                let corner = DVec2::new;
                let shape = vec![
                    corner(lo.x, lo.z),
                    corner(hi.x, lo.z),
                    corner(hi.x, hi.z),
                    corner(lo.x, hi.z),
                ];
                let t = (lo.y, hi.y);
                self.push(key, role, placed, Slab { shape, t }, Vec::new(), opening)?;
            }
            return self.call_last(fit);
        }
        if self.panels.len() >= MAX_MEMBERS_PER_WALL {
            return Err(self.too_many());
        }
        let (length, width) = match part.runs {
            Direction::Across => (Axis::U, Axis::H),
            Direction::Along => (Axis::T, Axis::H),
            Direction::Up => (Axis::U, Axis::T),
        };
        let placed = place_box(self.ctx.geo, lo, hi, length, width)?;
        self.panels.push(Panel {
            head: Vec::new(),
            key: self.ctx.key(&key),
            wall: self.ctx.wall.id,
            layer: self.ctx.layer,
            frame: placed.frame,
            outline: Region::rectangle(placed.length, placed.width)?,
            thickness: placed.height,
            bevels: Vec::new(),
            in_gable: self.ctx.in_gable,
            segment: Some(self.ctx.segment.index),
            material: part.material.clone(),
            name: part.name.clone(),
            wall_min: lo,
            wall_max: hi,
        });
        Ok(())
    }

    /// Gives the last member the name and the material that it was drawn with, and its wide side that of
    /// the place it fills.
    pub(crate) fn call_last(&mut self, fit: &Fit) -> Result<()> {
        let (along, across) = (fit.along(), fit.across());
        if fit.is_upright() && along.1 - along.0 > across.1 - across.0 + EPS {
            self.turn_last()?;
        }
        if let Some(last) = self.out.last_mut() {
            last.name.clone_from(&fit.part.name);
            if !fit.part.material.is_empty() {
                last.material.clone_from(&fit.part.material);
            }
        }
        Ok(())
    }

    fn too_many(&self) -> WallError {
        WallError::TooManyParts {
            wall: self.ctx.wall.id,
            limit: MAX_MEMBERS_PER_WALL,
        }
    }

    /// Lets the last member, which stands upright, turn its wide side along the wall. It fills the same
    /// place: a stud lying flat is the same timber as one that does not.
    pub(crate) fn turn_last(&mut self) -> Result<()> {
        if let Some(last) = self.out.last_mut() {
            let RectSection { width, height } = last.section;
            let (x, y, z) = (last.frame.x(), last.frame.y(), last.frame.z());
            last.frame = Frame::new(last.frame.origin() + y * width, x, z)?;
            last.section = RectSection {
                width: height,
                height: width,
            };
        }
        Ok(())
    }

    fn push(
        &mut self,
        key: String,
        role: MemberRole,
        placed: Placed,
        Slab { shape, t }: Slab,
        cuts: Vec<MemberCut>,
        opening: Option<OpeningId>,
    ) -> Result<()> {
        if self.out.len() >= MAX_MEMBERS_PER_WALL {
            return Err(self.too_many());
        }
        let ((u0, u1), (h0, h1)) = (extent(&shape, DVec2::X), extent(&shape, DVec2::Y));
        let material = self
            .ctx
            .wall
            .layers
            .get(self.ctx.layer)
            .map(|layer| layer.material.clone())
            .unwrap_or_default();
        self.out.push(Member {
            key: self.ctx.key(&key),
            wall: self.ctx.wall.id,
            layer: self.ctx.layer,
            role,
            opening,
            frame: placed.frame,
            section: RectSection {
                width: placed.width,
                height: placed.height,
            },
            length: placed.length,
            cuts,
            bevels: Vec::new(),
            in_gable: self.ctx.in_gable,
            segment: Some(self.ctx.segment.index),
            material,
            name: String::new(),
            wall_min: DVec3::new(u0, t.0, h0),
            wall_max: DVec3::new(u1, t.1, h1),
            shape,
        });
        Ok(())
    }
}

/// The parts of the intervals that are left when `x0..x1` is taken out.
pub(crate) fn cut_out(pieces: Vec<(f64, f64)>, x0: f64, x1: f64) -> Vec<(f64, f64)> {
    let mut out = Vec::with_capacity(pieces.len() + 1);
    for (a, z) in pieces {
        if x1 <= a + EPS || x0 >= z - EPS {
            out.push((a, z));
            continue;
        }
        if x0 > a + EPS {
            out.push((a, x0));
        }
        if x1 < z - EPS {
            out.push((x1, z));
        }
    }
    out
}
