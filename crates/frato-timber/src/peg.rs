//! Pegs through tenons: the sides of a tenon that a peg goes through, and how much wood of it stays beside the hole.
//!
//! Pegs are ordinary dowels or bores that are limited to the timbers of a tenon. Whatever turns, moves or thins these
//! afterwards leaves the pegs where they are, so the wood beside them is measured anew after every change (`strain.rs`).

use frato_geom::{DVec3, Frame};

use crate::element::ElementId;
use crate::fastener::{Axes, Fastener, FastenerKind};
use crate::joint::{Joint, JointId, JointParams};
use crate::model::Model;
use crate::solve::segment_meets_box;
use crate::spans::Line;
use crate::tenon::TenonPlace;

const EPS: f64 = 1e-6;

/// The flat sides of a tenon, in the frame of its guest.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TenonFlat {
    /// Square to them: the way of a peg.
    pub normal: DVec3,
    /// Along the longer edge of the shoulder: pegs stand side by side in this direction.
    pub row: DVec3,
    pub thickness: f64,
    /// At the shoulder.
    pub breadth: f64,
    /// How far the heel comes in along `row` for each millimetre of depth, towards the toe: positive or negative. Zero if
    /// both edges run into the host side by side.
    pub slope: f64,
    /// The same along `normal`, for the two sides that a peg through heel and toe goes through.
    lean: f64,
}

impl TenonFlat {
    /// `grain` is the way of the timber with the mortise. If both sides are the same, a peg goes across it.
    pub fn of(place: &TenonPlace, grain: DVec3) -> Self {
        let (thickness, breadth) = (place.size.x, place.size.y);
        let is_across = if (breadth - thickness).abs() < EPS {
            grain.dot(place.across).abs() <= grain.dot(place.along).abs()
        } else {
            breadth > thickness
        };
        let [slope, lean] = [place.along, place.across].map(|side| {
            let comes_in = place.heel.dot(side);
            if comes_in.abs() < EPS { 0.0 } else { comes_in }
        });
        let flat = Self {
            normal: place.across,
            row: place.along,
            thickness,
            breadth,
            slope,
            lean,
        };
        if is_across { flat } else { flat.turned() }
    }

    /// The other two sides.
    fn turned(&self) -> Self {
        Self {
            normal: self.row,
            row: self.normal,
            thickness: self.breadth,
            breadth: self.thickness,
            slope: self.lean,
            lean: self.slope,
        }
    }

    /// Of the angle between the heel and the shoulder.
    pub fn sin(&self) -> f64 {
        1.0 / self.slope.hypot(1.0)
    }

    /// How far a place stays away from the nearer one of both edges; `along` is where it is along `row`.
    fn to_edge(self, along: f64, deep: f64) -> f64 {
        if self.slope == 0.0 {
            return self.breadth / 2.0 - along.abs();
        }
        let along = along * self.slope.signum();
        let heel = self.breadth / 2.0 + along - deep * self.slope.abs();
        (heel * self.sin()).min(self.breadth / 2.0 - along)
    }

    /// How much wood is left beside a hole around `at` that goes in at one of these sides and out at the other one, if it
    /// does. `length` is that of the tenon.
    fn left(&self, foot: DVec3, way: DVec3, length: f64, axes: &Axes, at: DVec3) -> Option<f64> {
        let direction = axes.direction.normalize_or_zero();
        let slope = direction.dot(self.normal);
        if slope.abs() < 0.1 {
            return None;
        }
        let from = at - foot;
        let middle = -from.dot(self.normal) / slope;
        let half = self.thickness / 2.0 / slope.abs();
        let mut ends = [middle - half, middle + half];
        if self.lean != 0.0 {
            // The heel is one of the two sides: the hole meets it sooner the deeper it is.
            let heel = self.normal - way * self.lean;
            let steep = direction.dot(heel);
            if steep.abs() < 0.1 {
                return None;
            }
            let at_heel = -(from.dot(heel) + self.lean.signum() * self.thickness / 2.0) / steep;
            let at_toe = middle + self.lean.signum() * self.thickness / 2.0 / slope;
            ends = [at_heel.min(at_toe), at_heel.max(at_toe)];
        }
        if ends[0] < -EPS || axes.reach.is_some_and(|reach| ends[1] > reach + EPS) {
            return None;
        }
        let beside = ends.map(|along| {
            let at = from + direction * along;
            let deep = at.dot(way);
            let across = self.to_edge(at.dot(self.row), deep);
            across.min(deep).min(length - deep)
        });
        // The edges of the tenon are nearest to a hole that goes through aslant.
        Some(beside[0].min(beside[1]) * slope.abs())
    }
}

/// How a peg sits in a tenon.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Peg {
    /// The wood of the tenon beside the hole that has the least; `None` if one of them does not lie wholly in the tenon.
    pub left: Option<f64>,
    /// As much as the peg is thick should be left.
    pub needed: f64,
}

impl Peg {
    /// What is left where it is too little; nothing if the hole is not wholly in the tenon.
    pub fn too_little(&self, drawn: Option<f64>) -> Option<Option<f64>> {
        let least = drawn.map_or(self.needed, |drawn| drawn.min(self.needed));
        let fits = self.left.is_some_and(|left| left >= least - 0.05);
        (!fits).then_some(self.left)
    }
}

/// A fastener that can be a peg: a dowel or a hole that is limited to its timbers.
pub(crate) fn peg_of(joint: &Joint) -> Option<&Fastener> {
    match &joint.params {
        JointParams::Fastener(fastener)
            if fastener.limited
                && matches!(
                    fastener.parts.kind,
                    FastenerKind::Dowel | FastenerKind::Peg | FastenerKind::Bore
                ) =>
        {
            Some(fastener)
        }
        _ => None,
    }
}

/// Whether a timber of a tenon, or a piece that it was split into, is among these.
fn is_among(joint: &Joint, id: ElementId, elements: &[ElementId]) -> bool {
    let mut pieces = joint.pieces.iter();
    elements.contains(&id) || pieces.any(|piece| piece.of == id && elements.contains(&piece.id))
}

/// The tenons that go through a mortise between timbers of a peg. An edited row of pegs can miss the timber with the tenon
/// altogether, so `is_lost` asks for one of its two timbers only.
pub(crate) fn tenons_of<'a>(
    tenons: &[&'a Joint],
    fastener: &Fastener,
    is_lost: bool,
) -> Vec<&'a Joint> {
    let among = |joint: &Joint, least: usize| match &joint.params {
        JointParams::Tenon(tenon) => {
            let own = [tenon.guest, tenon.host].into_iter();
            own.filter(|id| is_among(joint, *id, &fastener.elements))
                .count()
                >= least
        }
        _ => false,
    };
    let with = |least: usize| {
        let own = tenons.iter().filter(|joint| among(joint, least));
        own.copied().collect::<Vec<_>>()
    };
    let both = with(2);
    if both.is_empty() && is_lost {
        with(1)
    } else {
        both
    }
}

impl Model {
    /// The joints with a tenon, whether they are switched on or not.
    pub(crate) fn tenons(&self) -> Vec<&Joint> {
        let all = self.joints();
        all.filter(|joint| matches!(joint.params, JointParams::Tenon(_)))
            .collect()
    }

    /// Takes pegs as they lie, as if they had just been drawn: what is left beside them now is what was meant, and only
    /// less than that is too little.
    pub fn take_pegs_as_drawn(&mut self, pegs: &[JointId]) {
        let tenons = self.tenons();
        let drawn = pegs.iter().filter_map(|id| {
            let peg = peg_of(self.joint(*id)?)?;
            let now = self.peg_in(peg, &tenons_of(&tenons, peg, false))?;
            let left = now.too_little(None);
            Some((*id, left.map(|left| left.unwrap_or(0.0))))
        });
        for (id, left) in drawn.collect::<Vec<_>>() {
            self.mark_strained(id, false);
            self.set_drawn_left(id, left);
        }
    }

    /// How a peg sits in the one of these tenons that holds it best.
    pub(crate) fn peg_in(&self, fastener: &Fastener, tenons: &[&Joint]) -> Option<Peg> {
        let pegs = tenons
            .iter()
            .filter_map(|joint| self.peg_through(fastener, joint));
        pegs.max_by(|a, b| {
            let left = |peg: &Peg| peg.left.unwrap_or(f64::MIN);
            left(a).total_cmp(&left(b))
        })
    }

    /// Two mortises in separate pieces can receive the same end of a
    /// post. Compare their shoulders in the frame of that post.
    pub fn same_tenon(&self, left: &Joint, right: &Joint) -> bool {
        let (JointParams::Tenon(a), JointParams::Tenon(b)) = (&left.params, &right.params) else {
            return false;
        };
        if a.guest != b.guest || a.guest_end != b.guest_end {
            return false;
        }
        let first = self.united(left).tenon_place(a);
        let other = self.united(right).tenon_place(b);
        first
            .zip(other)
            .is_some_and(|(a, b)| a.foot.distance(b.foot) < 1e-6)
    }

    /// Whether a hole of this radius goes across the tenon and touches it. One along the tenon holds nothing.
    pub(crate) fn crosses_tenon(
        &self,
        joint: &Joint,
        line: &Line,
        reach: (f64, f64),
        radius: f64,
    ) -> bool {
        let JointParams::Tenon(tenon) = &joint.params else {
            return false;
        };
        let whole = self.united(joint);
        let place = whole.tenon_place(tenon).zip(whole.element(tenon.guest));
        let place = place.and_then(|(place, guest)| {
            let own = Frame::new(place.foot, place.way, place.across).ok()?;
            Some((guest.frame.compose(&own).ok()?, place.size))
        });
        let Some((place, size)) = place else {
            return false;
        };
        // As large as it is at the shoulder. Where a heel comes in is wood of the host.
        let half = DVec3::new(0.0, size.x / 2.0, size.y / 2.0);
        let end = DVec3::X * tenon.length;
        let round = DVec3::splat(radius);
        let direction = place.vector_to_local(line.direction);
        direction.x.abs() < 0.5
            && segment_meets_box(
                place.point_to_local(line.origin),
                direction,
                reach,
                -half - round,
                half + end + round,
            )
    }

    fn peg_through(&self, fastener: &Fastener, joint: &Joint) -> Option<Peg> {
        let JointParams::Tenon(tenon) = &joint.params else {
            return None;
        };
        let whole = self.united(joint);
        let place = whole.tenon_place(tenon)?;
        let built = whole.built_tenon(tenon);
        let frame = whole.element(tenon.guest)?.frame;
        let grain = whole.element(tenon.host)?.frame.x();
        let flat = TenonFlat::of(&place, frame.vector_to_local(grain));
        let axes = fastener.world_axes(self)?.to_local(&frame);
        let radius = fastener.parts.diameter.max(fastener.parts.hole()) / 2.0;
        let own = [tenon.guest, tenon.host];
        let is_held = own
            .iter()
            .all(|id| is_among(joint, *id, &fastener.elements));
        let beside = |at: DVec3| {
            let sides = [flat, flat.turned()];
            let left = sides.map(|flat| flat.left(place.foot, place.way, built.length, &axes, at));
            let left = left.into_iter().flatten().fold(f64::MIN, f64::max) - radius;
            (is_held && left >= -EPS).then_some(left.max(0.0))
        };
        // A rectangular field fits in a rectangle if its four outermost pegs do.
        let last = axes.step * f64::from(axes.count.saturating_sub(1));
        let row = axes.row_step * f64::from(axes.rows.saturating_sub(1));
        let outer = [DVec3::ZERO, last, row, last + row].map(|by| beside(axes.start + by));
        let left = outer
            .into_iter()
            .try_fold(f64::MAX, |least, left| Some(least.min(left?)));
        Some(Peg {
            left,
            needed: fastener.parts.diameter,
        })
    }
}
