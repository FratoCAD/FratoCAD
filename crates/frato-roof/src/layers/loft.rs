//! The bend is the locus of equal signed distances to the two finished faces.
//! Keep patches in the axes of the ceiling; one layout spans hips and dormers.

use super::{ALL, Covering, HashMap, Key, LaidOn, Laying, LineNumbers, Member, RoofLayers, SAME};
use crate::error::{Note, Result, RoofError};
use crate::faces::{Face, solids};
use crate::framing::{Framing, Role};
use crate::roof::{LineKind, Roof};
use crate::rules::FramingRules;
use frato_floor::laying::{Field, Lines};
use frato_geom::{DVec2, DVec3, Frame, Plane};

type Rings = Vec<Vec<DVec2>>;

pub(crate) struct Loft {
    frame: Frame,
    h: f64,
    // At H plus this distance: the blank on the cold face and the measured mid-plane.
    levels: Vec<(f64, Rings, Rings)>,
    bevels: Vec<Plane>,
}

impl Loft {
    pub(super) fn new(
        roof: &Roof,
        layers: &RoofLayers,
        rules: &FramingRules,
        framing: &Framing,
    ) -> Result<Option<Self>> {
        let Some(choice) = layers.ceiling else {
            return Ok(None);
        };
        if matches!(choice, super::Ceiling::Level(_)) && rules.collar_ties.is_some() {
            return Err(RoofError::Ceiling);
        }
        let c = layers.finished(rules, framing).ok_or(RoofError::Ceiling)?;
        let b = layers.depth_below();
        let h = c + b;
        let depth = rules.rafter.height;
        let between: f64 = layers.between.iter().map(|l| l.thickness).sum();
        if !c.is_finite() || b + between <= 0.0 {
            return Err(RoofError::Ceiling);
        }
        let mut lowest = f64::INFINITY;
        for side in &roof.surfaces {
            for p in &side.polygon {
                lowest = lowest.min(p.z - (depth + b) / side.pitch.cos());
            }
        }
        if c <= lowest {
            return Err(RoofError::Ceiling);
        }
        let mut axis = None;
        let mut best = (false, 0.0, usize::MAX);
        for line in &roof.lines {
            if line.kind == LineKind::Break
                && let Some(a) = roof.surfaces.get(line.surface)
                && let Some(band) = line.other.and_then(|i| roof.surfaces.get(i))
            {
                // Both bands move by the same normal distance. Their common
                // edge moves along the bisector, not vertically under either one.
                let (n, m) = (a.normal(), band.normal());
                let drop = (n.z + m.z) / (1.0 + n.dot(m));
                let z = line.start.z;
                if c <= z - (depth + b) * drop && h + between >= z - (depth - between) * drop {
                    return Err(RoofError::CeilingBreak);
                }
            }
            let ridge = line.kind == LineKind::Ridge;
            if !ridge && line.kind != LineKind::Eaves {
                continue;
            }
            let delta = (line.end - line.start).truncate();
            let length = delta.length();
            let side = line
                .other
                .map_or(line.surface, |other| other.min(line.surface));
            // Surfaces are sorted by side, then band.
            let earlier = (length - best.1).abs() <= 0.01 && side < best.2;
            if (ridge && !best.0) || (ridge == best.0 && (length > best.1 + 0.01 || earlier)) {
                best = (ridge, length, side);
                axis = delta.try_normalize();
            }
        }
        let mut x = axis.ok_or(RoofError::Ceiling)?;
        if let Some(first) = roof.surfaces.get(best.2)
            && x.dot(first.uphill.perp()) > 0.0
        {
            x = -x;
        }
        let frame = Frame::new(DVec3::Z * (h + depth), x.extend(0.0), x.perp().extend(0.0))?;
        let mut levels = vec![(-b, Vec::new(), Vec::new())];
        for (stack, sign) in [(&layers.below, -1.0), (&layers.between, 1.0)] {
            let mut from = 0.0;
            for layer in stack {
                let to = from + sign * layer.thickness;
                levels.push((f64::midpoint(from, to), Vec::new(), Vec::new()));
                levels.push((from.max(to), Vec::new(), Vec::new()));
                from = to;
            }
        }
        Ok(Some(Self {
            frame,
            h,
            levels,
            bevels: Vec::new(),
        }))
    }

    pub(crate) fn height(&self) -> f64 {
        self.h
    }

    pub(super) fn turn(&mut self, laying: &mut Laying<'_>) -> Result<()> {
        let face = &laying.face;
        let frame = face.frame;
        let z = self.h;
        let n = frame.z();
        let u = (z - frame.origin().z + laying.rafters * n.z) / frame.y().z;
        let line = frame.point_to_world(DVec3::new(0.0, u, -laying.rafters));
        let bevel = Plane::new(line, DVec3::Z - n)?;
        laying.bend = Some(bevel);
        let mut reaches = false;
        for (offset, outlines, dormers) in &mut self.levels {
            let height = *offset - laying.rafters;
            let at = (height, height);
            let above = face.before(&bevel, height);
            let mut patch = face.field(at, false).within(&[above]);
            let openings = laying
                .holes
                .iter()
                .filter(|hole| matches!(hole.in_layers(), [(_, true), _]));
            let holes: Vec<_> = openings.map(|hole| face.hole(hole, at)).collect();
            patch = patch.without(&holes);
            patch = laying.within_house(patch, at);
            for ring in patch.rings() {
                let mut projected = Vec::with_capacity(ring.len());
                for p in ring {
                    let world = frame.point_to_world(p.extend(height));
                    reaches |= bevel.signed_distance(world).abs() < 0.01;
                    projected.push(self.frame.point_to_local(world).truncate());
                }
                if laying.is_mitred || matches!(laying.on, LaidOn::Dormer(..)) {
                    dormers.push(projected.clone());
                }
                outlines.push(projected);
            }
        }
        if reaches {
            self.bevels.push(Plane::new(line, n - DVec3::Z)?);
        }
        Ok(())
    }

    pub(super) fn field(&self, offset: f64) -> Field {
        let at = self
            .levels
            .iter()
            .find(|(d, ..)| (*d - offset).abs() < 1e-5);
        at.map_or_else(|| Field::new(&[]), |(_, rings, _)| Field::new(rings))
    }

    // One blank cannot have a bevel along only part of its length. Put a
    // joint at the dormer so a plane may cut the main part without cutting
    // away the extension. Keep the same partition on the measuring face.
    pub(super) fn patches(&self, field: Field, offset: f64) -> [Field; 2] {
        let at = self
            .levels
            .iter()
            .find(|(d, ..)| (*d - offset).abs() < 1e-5);
        if let Some((_, _, dormers)) = at
            && !dormers.is_empty()
        {
            [field.without(dormers), field.within(dormers)]
        } else {
            [field, Field::default()]
        }
    }

    fn ties(
        &self,
        framing: &Framing,
        original: &Framing,
        changed: &HashMap<Key, Vec<Member>>,
    ) -> (Lines, LineNumbers) {
        let span = |tie: &Member| {
            if tie.role != Role::CollarTie || tie.frame.x().dot(self.frame.y()).abs() < 0.99999 {
                return None;
            }
            let point = |x| {
                self.frame
                    .point_to_local(tie.frame.point_to_world(DVec3::new(
                        x,
                        tie.section.width / 2.0,
                        0.0,
                    )))
            };
            let (a, b) = (point(0.0), point(tie.length));
            ((a.z - b.z).abs() <= SAME).then_some((a, b))
        };
        let mut lines = Vec::new();
        for (a, b) in framing.members.iter().filter_map(&span) {
            let [low, high] = ALL;
            let gaps = vec![[low, a.y.min(b.y)], [a.y.max(b.y), high]];
            lines.push((a.x, gaps));
        }
        lines.sort_by(|a, b| a.0.total_cmp(&b.0));
        let numbers = LineNumbers::of(|m| Some(span(m)?.0.x), original, changed, &lines);
        (lines, numbers)
    }

    pub(super) fn lay(
        &self,
        (original, changed): (&Framing, &HashMap<Key, Vec<Member>>),
        framing: &Framing,
        rules: &FramingRules,
        layers: &RoofLayers,
        out: &mut Covering,
    ) -> Result<()> {
        let warm = self.field(-layers.depth_below());
        if self.bevels.is_empty() || warm.area() <= 0.01 {
            return Err(RoofError::Ceiling);
        }
        let timbers = solids(framing, |_| true);
        let face = Face::level(self.frame);
        let (lines, numbers) = self.ties(framing, original, changed);
        let mut last = warm.low.x;
        let mut widest = 0.0_f64;
        for (x, _) in &lines {
            if *x < warm.low.x || *x > warm.high.x {
                continue;
            }
            widest = widest.max(x - last);
            last = *x;
        }
        widest = widest.max(warm.high.x - last);
        if lines.is_empty() || widest > 1000.0 + SAME {
            out.notes.push(Note::CeilingSpan { widest });
        }
        let mut laying = Laying {
            on: LaidOn::Ceiling,
            face,
            cells: vec![None],
            holes: Vec::new(),
            lines,
            numbers,
            timbers: &timbers,
            rafters: rules.rafter.height,
            layers,
            house: None,
            ends: &[],
            is_mitred: false,
            bend: None,
            level: Some(self),
            out,
        };
        laying.between()?;
        laying.below()
    }

    // Only edges that bound this patch may cut it. A plane from a remote wing
    // must not cut across a whole sheet on the other side of a valley.
    pub(super) fn cuts(&self, field: &Field, high: f64) -> Vec<Plane> {
        let rings = field.rings();
        let corners = || {
            rings
                .iter()
                .flatten()
                .map(|p| self.frame.point_to_world(p.extend(high)))
        };
        self.bevels
            .iter()
            .filter(|plane| {
                let mut touches = false;
                for p in corners() {
                    let distance = plane.signed_distance(p);
                    if distance > 0.01 {
                        return false;
                    }
                    touches |= distance.abs() < 0.01;
                }
                touches
            })
            .copied()
            .collect()
    }
}
