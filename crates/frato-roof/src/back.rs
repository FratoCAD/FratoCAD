//! The gable over the header behind a dormer with a ridge that is lined inside: it closes the hollow between the main rafters
//! and the roof of the dormer, and the lining is nailed to it. Specification: `docs/specs/dormers.md`, section 10.

use frato_geom::{DVec2, DVec3, Frame, Plane};

use crate::dormer_roofs::{BACK, DormerRoof};
use crate::error::Result;
use crate::faces::{Face, Solid, solids};
use crate::framing::{BackPart, Connection, CutReason, Framing, Key, Member, Role, What};
use crate::plan::Side;
use crate::rules::Section;
use crate::stick::clip;

/// How thick its timbers are at least and at most, seen along the dormer, and the steps.
const DEPTHS: std::ops::RangeInclusive<f64> = 40.0..=60.0;
const STEP: f64 = 10.0;
/// How high the sill is at the back, where the header rises most.
const SILL: f64 = 40.0;
/// Of the plates under the rafters, square to these.
const PLATE: f64 = 60.0;
const STUD: f64 = 60.0;
/// From middle to middle of the studs, at most.
const SPACING: f64 = 625.0;
/// Shorter studs are not made, and no shorter sill.
const SHORTEST: f64 = 100.0;
/// Over a smaller hollow there is no gable.
const LEAST_HOLLOW: f64 = 60.0;
/// Heights that differ by less are the same.
const SAME: f64 = 0.1;

/// The gable stands on the header, which is this wide seen from above.
pub(crate) fn back_depth(header: f64) -> f64 {
    let whole = (header / STEP + 1e-6).floor() * STEP;
    whole.clamp(*DEPTHS.start(), *DEPTHS.end())
}

/// Where it stands, and the rafters over it.
struct Back {
    /// The middle of its foot, at the upper edge of the header.
    foot: DVec3,
    /// Level along it, to the left as seen from outside, and level into the roof.
    along: DVec3,
    uphill: DVec3,
    depth: f64,
    /// How steep the main surface is and the roof of the dormer (tangents).
    steep: f64,
    flat: f64,
    /// Between the inner faces of the cheeks, half of it.
    inner: f64,
    /// The underside of the rafters over the cheeks where they meet in the middle, over the foot.
    top: f64,
    /// Of the rafters over a hipped front. Behind the ridge they would be higher than the others.
    front: Option<f64>,
}

impl Back {
    /// Whether it stands between the hips.
    fn is_low(&self) -> bool {
        self.front.is_some_and(|front| front < self.top)
    }

    /// How high it goes: below what crosses it between the hips, their rafters among it.
    fn level(&self, framing: &Framing) -> f64 {
        let Some(front) = self.front.filter(|_| self.is_low()) else {
            return self.top;
        };
        let hips = framing.members.iter();
        let hips = hips.filter(|member| member.role == Role::HipRafter);
        let lowest = hips.flat_map(|hip| {
            [0.0, hip.section.width].map(|y| {
                let from = hip.frame.point_to_world(DVec3::Y * y) - self.foot;
                let (way, x) = (hip.frame.x(), hip.frame.x().dot(self.uphill));
                let along = -from.dot(self.uphill) / x;
                (0.0..=hip.length)
                    .contains(&along)
                    .then(|| (from + way * along).z)
            })
        });
        lowest.flatten().fold(front, f64::min)
    }

    /// How high the sill is.
    fn sill(&self) -> f64 {
        self.steep * self.depth + SILL
    }

    /// How far from the middle that is this high.
    fn aside(&self, height: f64) -> f64 {
        (self.top - height) / self.flat
    }

    fn cos(&self) -> f64 {
        (1.0 + self.flat * self.flat).sqrt().recip()
    }

    fn at(&self, aside: f64, up: f64) -> DVec3 {
        self.foot + self.along * aside + DVec3::Z * up
    }
}

impl DormerRoof {
    fn back(&self) -> Option<Back> {
        let (depth, abutment) = (self.back?, &self.abutment);
        let corners = &self.plan.outline.corners;
        let (right, left) = (corners.get(BACK)?, corners.get(BACK + 1)?);
        // Of a cheek, whose surface goes up to the ridge.
        let Side::Eaves(eaves) = self.plan.outline.sides.get(BACK + 1)? else {
            return None;
        };
        let (flat, cos) = (eaves.pitch.tan(), eaves.pitch.cos());
        let half = right.distance(*left) / 2.0;
        let middle = right.midpoint(*left);
        let foot = middle.extend(abutment.foot.z);
        let uphill = abutment.uphill.extend(0.0);
        let under =
            |inside: f64| eaves.height + inside * flat - self.rules.rafter.height / cos - foot.z;
        let top = under(half);
        let front = match (self.plan.outline.sides.first()?, corners.first()?) {
            (Side::Eaves(_), corner) => Some(under((middle - *corner).dot(abutment.uphill))),
            _ => None,
        };
        let back = Back {
            foot,
            along: DVec3::Z.cross(uphill),
            uphill,
            depth,
            steep: abutment.pitch.tan(),
            flat,
            inner: half - self.rules.plate.map_or(0.0, |plate| plate.width),
            top,
            front,
        };
        (back.top > LEAST_HOLLOW).then_some(back)
    }

    /// Adds its timbers.
    pub(crate) fn close_back(&self, framing: &mut Framing) -> Result<()> {
        let Some(back) = self.back() else {
            return Ok(());
        };
        let Back {
            along,
            uphill,
            depth,
            ..
        } = back;
        let level = back.level(framing);
        let is_low = back.is_low();
        let sill = back.sill();
        if level < sill {
            return Ok(());
        }
        // Too low for plates: the sill fills it.
        let is_filled = is_low && level - PLATE - sill < LEAST_HOLLOW / 2.0;
        let sill = if is_filled { level } else { sill };
        let half = back.aside(sill).min(back.inner);
        let half = half.min(beside_boards(&back, framing));
        if half < SHORTEST {
            return Ok(());
        }
        let key = |part| Key {
            what: What::Back(part),
            side: (BACK, 0),
            other: None,
            piece: 0,
            dormer: None,
        };
        let surface = framing.members.first().map_or(0, |first| first.surface);
        let mut add =
            |part, role, (frame, section, length): (Frame, Section, f64), cuts: Vec<Plane>| {
                let member = framing.members.len();
                framing.members.push(Member {
                    key: key(part),
                    role,
                    frame,
                    section,
                    length,
                    surface,
                    other_surface: None,
                });
                let cuts = cuts.into_iter().map(|plane| Connection::PlaneCut {
                    member,
                    plane,
                    reason: CutReason::Roof,
                });
                framing.connections.extend(cuts);
            };
        let section = |width, height| Section { width, height };

        // Level on top, below cut to the header and the rafters behind it.
        let frame = Frame::new(back.at(half, 0.0), -along, uphill)?;
        let main = -self.abutment.normal();
        add(
            BackPart::Sill,
            Role::BackSill,
            (frame, section(depth, sill), 2.0 * half),
            vec![Plane::new(back.foot, main)?],
        );

        if is_filled {
            return Ok(());
        }

        // Under the rafters, from the sill to the middle or up to a level one between the hips.
        let (cos, sin) = (back.cos(), back.cos() * back.flat);
        let ends = back.aside(sill);
        let start = ends.min(half);
        // How high the upper edge is over the ends of the sill, and how far a plumb end reaches past a square one.
        let above = (ends - start) * back.flat;
        let is_plumb = above > SAME;
        let longer = if is_plumb { PLATE * back.flat } else { 0.0 };
        let highest = if is_low { level - PLATE } else { back.top };
        // The level one may go from cheek to cheek.
        let is_sloping = sill + above + PLATE < highest;
        let sides = [(BackPart::PlateLeft, 1.0), (BackPart::PlateRight, -1.0)];
        for (part, side) in sides.into_iter().filter(|_| is_sloping) {
            let up = along * (-side * cos) + DVec3::Z * sin;
            let out = along * (side * sin) + DVec3::Z * cos;
            // Its upper edge meets the top of the sill here, and the lower one further in.
            let from = back.at(start * side, sill + above);
            let across = out.cross(up);
            let origin = from - out * PLATE - up * longer
                + uphill * if across.dot(uphill) > 0.0 { 0.0 } else { depth };
            let mut cuts = Vec::new();
            if is_plumb {
                cuts.push(Plane::new(from, along * side)?);
            }
            if PLATE / cos - above > SAME {
                cuts.push(Plane::new(back.at(0.0, sill), -DVec3::Z)?);
            }
            // The lower edge is the longer one where it ends below a level plate.
            let (length, end) = if is_low {
                let along = (highest - sill - above) / sin + PLATE * cos / sin;
                (along, Plane::new(back.at(0.0, highest), DVec3::Z)?)
            } else {
                (start / cos, Plane::new(back.foot, along * -side)?)
            };
            cuts.push(end);
            add(
                part,
                Role::BackPlate,
                (
                    Frame::new(origin, up, across)?,
                    section(depth, PLATE),
                    length + longer,
                ),
                cuts,
            );
        }
        let slope = |side: f64, height: f64| {
            let out = along * (side * sin) + DVec3::Z * cos;
            Plane::new(back.at(0.0, height), out)
        };
        if is_low {
            let half = back.aside(highest).min(back.inner);
            let frame = Frame::new(back.at(half, highest), -along, uphill)?;
            let cuts = if back.aside(level) + SAME < half {
                vec![slope(1.0, back.top)?, slope(-1.0, back.top)?]
            } else {
                Vec::new()
            };
            add(
                BackPart::PlateAbove,
                Role::BackPlate,
                (frame, section(depth, PLATE), 2.0 * half),
                cuts,
            );
        }

        let peak = back.top - PLATE / cos;
        let under = |aside: f64| (peak - aside * back.flat).min(highest);
        let count =
            (0..).take_while(|n| under(f64::from(*n) * SPACING + STUD / 2.0) - sill >= SHORTEST);
        let count = i32::try_from(count.take(100).count()).unwrap_or(0);
        for number in 1 - count..count {
            // From the left as seen from outside, which is where `along` points to.
            let aside = -f64::from(number) * SPACING;
            let near = (aside.abs() - STUD / 2.0).max(0.0);
            let length = under(near) - sill;
            let frame = Frame::new(back.at(aside + STUD / 2.0, sill), DVec3::Z, -along)?;
            let slopes = [1.0, -1.0].into_iter();
            let slopes = slopes.filter(|side| {
                let outer = aside * side + STUD / 2.0;
                outer > 0.0 && peak - outer * back.flat < highest
            });
            let cuts = slopes.map(|side| slope(side, peak));
            let number = u32::try_from(number + count).unwrap_or(0);
            add(
                BackPart::Stud(number),
                Role::BackStud,
                (frame, section(STUD, depth), length),
                cuts.collect::<std::result::Result<_, _>>()?,
            );
        }
        Ok(())
    }

    /// The plane in which its timbers end at the back, with what the lining covers: from the header up to the lining under the
    /// rafters, which is `below` thick, and to that of the cheeks, `inside` of the outline. And the hip rafters, which go through
    /// the lining.
    pub(crate) fn back_face(
        &self,
        framing: &Framing,
        inside: f64,
        below: f64,
    ) -> Result<Option<(Face, Vec<Solid>)>> {
        let Some(back) = self.back() else {
            return Ok(None);
        };
        if back.level(framing) < back.sill() {
            return Ok(None);
        }
        let top = back.top - below / back.cos();
        let studs = self.rules.plate.map_or(0.0, |plate| plate.width);
        let wide = back.inner - (inside - studs);
        if top <= 0.0 || wide <= 0.0 {
            return Ok(None);
        }
        let frame = Frame::new(
            back.at(0.0, 0.0) + back.uphill * back.depth,
            back.along,
            DVec3::Z,
        )?;
        let room = [(-wide, 0.0), (wide, 0.0), (wide, top), (-wide, top)];
        let room = room.map(DVec2::from).to_vec();
        let peak = DVec2::new(0.0, top);
        let room = [1.0, -1.0].into_iter().fold(room, |room, side| {
            clip(&room, peak, DVec2::new(side * back.flat, 1.0))
        });
        // The lining under the rafters over the front is lowest at the inner face of this one.
        let room = match back.front {
            Some(front) => {
                let level = front - below / back.cos() - below * back.flat;
                clip(&room, DVec2::new(0.0, level), DVec2::Y)
            }
            None => room,
        };
        if room.len() < 3 {
            return Ok(None);
        }
        let hips = solids(framing, |member| member.role == Role::HipRafter);
        Ok(Some((Face::upright((BACK, 0), frame, &room), hips)))
    }
}

/// How far from the middle the valley boards begin that lie beside the foot of the gable.
fn beside_boards(back: &Back, framing: &Framing) -> f64 {
    let boards = framing.members.iter();
    let boards = boards.filter(|member| member.role == Role::ValleyBoard);
    let edges = boards.flat_map(|board| {
        let Section { width, height } = board.section;
        let corners = [(0.0, 0.0), (0.0, height), (width, 0.0), (width, height)];
        corners.map(|(y, z)| {
            let from = board.frame.point_to_world(DVec3::new(0.0, y, z)) - back.foot;
            let (way, x) = (board.frame.x(), board.frame.x().dot(back.uphill));
            [0.0, back.depth].map(|up| {
                let along = (up - from.dot(back.uphill)) / x;
                (from + way * along).dot(back.along).abs()
            })
        })
    });
    edges.flatten().fold(f64::MAX, f64::min)
}
