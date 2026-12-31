//! Dormers: where their parts lie, the timbers that the roof has for them, and the rafters of shed dormers. Those
//! with a ridge have a roof of their own (`dormer_roofs.rs`). The front and the cheeks are walls, which this crate
//! does not know. Specification: `docs/specs/dormers.md`.

use frato_floor::laying::without;
use frato_geom::{DVec2, DVec3, Frame, Plane};
use serde::{Deserialize, Serialize};

use crate::error::{Gap, Measure, Note, Result, RoofError};
use crate::framing::{CutReason, End, Face, OpeningPart, Role, Row, What};
use crate::openings::{Hole, TOUCH, square};
use crate::plan::MIN_PITCH;
use crate::roof::{Line, LineKind, Roof, Surface, inside};
use crate::rules::{FramingRules, OwnSection, Section, Spacing};
use crate::spread::eaves_direction;
use crate::stick::{Link, Outline, Stick, StickCut};
use crate::timbers::Builder;

/// The roof of a dormer is flatter than the one it stands on by at least this much, in radians. Otherwise
/// both would hardly meet, and the ends of the rafters beside the cheeks would be needles.
pub const LEAST_BEND: f64 = 6.0 * std::f64::consts::PI / 180.0;
const WIDTHS: std::ops::RangeInclusive<f64> = 500.0..=10_000.0;
const FRONTS: std::ops::RangeInclusive<f64> = 300.0..=5_000.0;
const OVERHANGS: std::ops::RangeInclusive<f64> = 0.0..=2_000.0;
const STUDS: std::ops::RangeInclusive<f64> = 20.0..=500.0;
/// What is on them, on each side.
const ON_STUDS: std::ops::RangeInclusive<f64> = 0.0..=1_000.0;
/// Of the studs of the front, between those of the cheeks.
const LEAST_FRONT: f64 = 200.0;
/// A header below the front that is lower than this does not hang between the edges of the rafters beside
/// it any more: it gets their height.
const LEAST_HEADER: f64 = 100.0;

/// The widest packing beside a rafter under a cheek. Where that is not enough there is one more rafter.
const WIDEST_PACKING: f64 = 120.0;
/// The narrowest one that is laid if there is room for more, and the steps of its width.
const LEAST_PACKING: f64 = 30.0;
const PACKING_STEP: f64 = 10.0;
/// How high it is.
const PACKING: f64 = 60.0;
/// A shorter piece is left out: up to there boards and battens may end free ([`crate::LONGEST_END`]).
const SHORTEST_PACKING: f64 = crate::LONGEST_END;

/// What roof a dormer has.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DormerKind {
    /// One surface, flatter than the main roof.
    #[default]
    Shed,
    /// A ridge from the gable over the front to the main roof.
    Gable,
    /// The same, with a third surface over the front.
    Hip,
}

/// A dormer: a hole in a roof surface, and over it a roof that rises from an upright front to where it meets
/// that surface. It lies with the eaves of the surface.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Dormer {
    /// Its number in the roof.
    pub id: u32,
    pub kind: DormerKind,
    /// Seen from above: the middle of the front, on the outer faces of its studs.
    pub place: DVec2,
    /// Over the outer faces of the studs of both cheeks.
    pub width: f64,
    /// Over the front: from the roof surface up to that of the dormer, with a ridge over the outside of the cheeks.
    pub front: f64,
    /// Of its own roof, in radians.
    pub pitch: f64,
    /// Of its rafters beyond the front, level.
    pub overhang: f64,
    /// Of a dormer with a ridge beyond the cheeks. It covers at least what is on them.
    pub side_overhang: f64,
    /// How thick the front and the cheeks are without what is on their studs.
    pub studs: f64,
    /// What is on the inside of the studs, and on their outside. The layers of both roofs end there.
    pub lining: f64,
    pub cladding: f64,
    /// A measure that nobody gave is that of the rafters of the roof, the height under a shed only as much as fits against
    /// the header.
    pub rafter: OwnSection,
    /// Two rafters of the roof side by side under each cheek.
    pub double_trimmers: bool,
    /// How high the layers of its roof are, all together.
    pub layers: f64,
    /// So much timber has to lie beside what is on the outside of the cheeks, since boards and battens end there
    /// ([`crate::RoofLayers::beside_cheeks`]).
    pub strip: f64,
    /// Its roof is insulated or lined inside. With a ridge it gets a gable over the header behind it then.
    pub lined: bool,
}

/// Where the parts of a dormer lie. Heights count from `foot`, distances up the slope from the front.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DormerShape {
    /// The middle of the front on the roof surface.
    pub foot: DVec3,
    /// Level along the front, to the right as one sees it from outside.
    pub right: DVec2,
    /// Level, into the roof.
    pub uphill: DVec2,
    /// Of the roof surface.
    pub slope: f64,
    /// Level, from the front to where the roof of the dormer meets the main surface, over the outside of the cheeks.
    pub depth: f64,
    /// Level, from the front to the header behind the opening.
    pub opening: f64,
    /// Level, from the front to the furthest point of its roof.
    pub top: f64,
    pub rafter: Section,
    /// The underside of the rafters over the front.
    pub underside: f64,
    /// The top of the plate on the front. The rafters are notched over it, or the foot purlin lies on it.
    pub plate: f64,
}

impl Dormer {
    pub(crate) fn gap(&self) -> Gap {
        Gap::Dormer(self.id)
    }

    /// The surface it stands in, and where its parts lie. Whether it fits in there is not said.
    pub(crate) fn on(&self, roof: &Roof, rules: &FramingRules) -> Result<(usize, DormerShape)> {
        let opening = self.gap();
        let fits = WIDTHS.contains(&self.width)
            && FRONTS.contains(&self.front)
            && [self.overhang, self.side_overhang]
                .iter()
                .all(|by| OVERHANGS.contains(by))
            && STUDS.contains(&self.studs)
            && [self.lining, self.cladding]
                .iter()
                .all(|by| ON_STUDS.contains(by))
            && self.width - 2.0 * self.studs >= LEAST_FRONT
            && self.place.is_finite();
        if !fits {
            return Err(RoofError::DormerSize { dormer: self.id });
        }
        let mut surfaces = roof.surfaces.iter().enumerate();
        let found = surfaces.find(|(_, surface)| inside(&surface.polygon, self.place));
        let (index, surface) = found.ok_or(RoofError::OpeningOutside { opening })?;
        if self.kind != DormerKind::Shed {
            return Ok((index, self.ridged_shape(surface, rules)?));
        }
        let steepest = surface.pitch - LEAST_BEND;
        if self.pitch.is_nan() || self.pitch < MIN_PITCH || self.pitch > steepest + 1e-9 {
            return Err(RoofError::DormerPitch {
                dormer: self.id,
                steepest,
            });
        }
        let main = rules.rafter;
        // Its end lies askew against the header.
        let fits = main.height * (surface.pitch - self.pitch).cos();
        let whole = (fits / 20.0).floor() * 20.0;
        let rafter = self.rafter.or(Section {
            width: main.width,
            height: if whole > 0.0 { whole } else { fits },
        });
        // At least two side by side, and something of the front under them.
        let is_sound =
            rafter.width > 0.0 && rafter.height > 0.0 && 2.0 * rafter.width <= self.width;
        if !is_sound {
            return Err(RoofError::Measure(Measure::Section));
        }
        let least = rafter.height / self.pitch.cos();
        if self.front <= least {
            let dormer = self.id;
            return Err(RoofError::DormerTooLow { dormer, least });
        }
        let underside = self.front - rafter.height / self.pitch.cos();
        // The whole plate carries, unless the notch would take more than a third of the rafter.
        let notch = (self.studs * self.pitch.tan()).min(rafter.height / 3.0 / self.pitch.cos());
        let depth = self.front / (surface.pitch.tan() - self.pitch.tan());
        let shape = DormerShape {
            foot: self.place.extend(surface.height_at(self.place)),
            right: eaves_direction(surface),
            uphill: surface.uphill,
            slope: surface.pitch,
            depth,
            opening: depth,
            top: depth,
            rafter,
            underside,
            plate: underside + notch,
        };
        Ok((index, shape))
    }

    /// How far its parts reach from its middle along the eaves: the rafters under a cheek with others beside
    /// them, and what is on the outside of the cheek or hangs over it.
    pub(crate) fn reach(&self, rules: &FramingRules, others: f64) -> f64 {
        let width = rules.rafter.width;
        let rafters = self.outer(width) + others * width - self.studs;
        self.width / 2.0 + rafters.max(self.over_sides())
    }

    /// From the inner face of the studs to the outer edge of the rafters under a cheek: one or two side by side, and one
    /// more where what is on the outside of the cheek would leave boards and battens beside it without wood.
    fn outer(&self, width: f64) -> f64 {
        let own = if self.double_trimmers { 2.0 } else { 1.0 } * width;
        if self.needed() - own > WIDEST_PACKING {
            self.needed().max(own + width)
        } else {
            own
        }
    }

    /// From the inner face of the studs as far as there has to be wood; 0 without layers.
    fn needed(&self) -> f64 {
        if self.strip > 0.0 {
            self.studs + self.cladding + self.strip
        } else {
            0.0
        }
    }

    /// The same with the layers of its roof. They end square to that at the eaves over the cheeks.
    pub(crate) fn reach_with_layers(&self, rules: &FramingRules) -> f64 {
        let eaves = match self.kind {
            DormerKind::Shed => 0.0,
            DormerKind::Gable | DormerKind::Hip => {
                self.over_sides() + self.layers * self.pitch.sin()
            }
        };
        self.reach(rules, 0.0).max(self.width / 2.0 + eaves)
    }

    /// The roof of a shed dormer, which covers what is on its cheeks as well.
    pub(crate) fn roof(&self, shape: &DormerShape) -> Roof {
        let half = self.width / 2.0 + self.cladding;
        let corner = |aside: f64, up: f64| {
            let level = shape.right * aside + shape.uphill * up;
            shape.foot + level.extend(self.front + up * self.pitch.tan())
        };
        let [a, b, c, d] = [
            corner(-half, -self.overhang),
            corner(half, -self.overhang),
            corner(half, shape.depth),
            corner(-half, shape.depth),
        ];
        let line = |kind, start, end| Line {
            kind,
            start,
            end,
            surface: 0,
            other: None,
            plumb_side: None,
        };
        Roof {
            surfaces: vec![Surface {
                sides: vec![0],
                band: 0,
                pitch: self.pitch,
                polygon: vec![a, b, c, d],
                uphill: shape.uphill,
            }],
            lines: vec![
                line(LineKind::Eaves, a, b),
                line(LineKind::Verge, b, c),
                line(LineKind::Verge, a, d),
                line(LineKind::Valley, d, c),
            ],
            notes: Vec::new(),
            edges: Vec::new(),
            walls: Vec::new(),
        }
    }

    /// What stands on the roof surface: front and cheeks with what is on their outside, up to the end of the
    /// roof, seen from above.
    pub(crate) fn body(&self, shape: &DormerShape) -> Outline {
        self.between(shape, self.cladding, (-self.cladding, shape.top))
    }

    /// The room between front and cheeks, seen from above, and far enough behind them.
    pub(crate) fn room(&self, shape: &DormerShape) -> Outline {
        let thick = self.studs + self.lining;
        self.between(shape, -thick, (thick, shape.depth + 10_000.0))
    }

    fn between(&self, shape: &DormerShape, wider: f64, (from, to): (f64, f64)) -> Outline {
        let half = self.width / 2.0 + wider;
        let place = |aside: f64, up: f64| self.place + shape.right * aside + shape.uphill * up;
        vec![
            place(-half, from),
            place(half, from),
            place(half, to),
            place(-half, to),
        ]
    }

    /// The face of the header above that looks into the dormer; the normal points up the roof.
    pub(crate) fn header(&self, shape: &DormerShape) -> Result<Plane> {
        let (sin, cos) = shape.slope.sin_cos();
        let up = shape.uphill * shape.depth;
        let at = shape.foot + up.extend(shape.depth * shape.slope.tan());
        Ok(Plane::new(at, (shape.uphill * cos).extend(sin))?)
    }

    /// The places of the rafters under its cheeks, by their middles along the eaves. The inner ones end
    /// with the inner faces of the studs.
    pub(crate) fn trimmers(&self, sides: (f64, f64), width: f64) -> Vec<(OpeningPart, f64)> {
        let mut out = vec![
            (OpeningPart::TrimmerLeft, sides.0 - width / 2.0),
            (OpeningPart::TrimmerRight, sides.1 + width / 2.0),
        ];
        if self.double_trimmers {
            out.push((OpeningPart::SecondLeft, sides.0 - width * 1.5));
            out.push((OpeningPart::SecondRight, sides.1 + width * 1.5));
        }
        let outer = self.outer(width);
        if outer > width * out.len() as f64 / 2.0 + TOUCH {
            out.push((OpeningPart::ThirdLeft, sides.0 - outer + width / 2.0));
            out.push((OpeningPart::ThirdRight, sides.1 + outer - width / 2.0));
        }
        out
    }
}

/// Where the parts of a dormer lie on a roof.
pub fn dormer_shape(roof: &Roof, rules: &FramingRules, dormer: &Dormer) -> Result<DormerShape> {
    dormer.on(roof, rules).map(|(_, shape)| shape)
}

impl Builder<'_> {
    /// Where the rafters of a surface go that are to stand at these places along its eaves. One that
    /// needs the place of a rafter under a cheek is left out. So is the next one beside those, where the
    /// field is no wider than allowed without it. If it is, but the rafter stands closer beside the cheek than
    /// half of the usual distance, it moves to the middle of the field.
    ///
    /// Where one was left out the field may be wider than allowed. Then the next one moves to the middle between
    /// the cheek and the one after it, or, if that is not enough or it has to stay, the one that was left out
    /// comes back in the middle of the field.
    pub fn around_dormers(
        &self,
        surface: usize,
        places: &[(f64, Row)],
    ) -> Result<Vec<Option<f64>>> {
        let width = self.rules.rafter.width;
        let mut under = Vec::new();
        for hole in self.holes.iter().filter(|hole| hole.surface == surface) {
            let trimmers = hole.dormer.iter();
            let trimmers = trimmers.flat_map(|(dormer, _)| dormer.trimmers(hole.sides, width));
            under.extend(trimmers.map(|(_, place)| (place, hole.id)));
        }
        let mut out = Vec::new();
        for (at, row) in places {
            let mut near = under
                .iter()
                .filter(|(place, _)| collide(*place, *at, width));
            match near.next() {
                Some((_, opening)) if matches!(row, Row::Verge(_)) => {
                    return Err(RoofError::OpeningOutside { opening: *opening });
                }
                near => out.push(near.is_none().then_some(*at)),
            }
        }
        let has_pairs = self.rules.has_pairs();
        let (Spacing::Even { largest }
        | Spacing::Fixed {
            distance: largest, ..
        }) = self.rules.spacing;
        for (from, _) in &under {
            for side in [1.0, -1.0] {
                let ahead = |place: f64| Some((place - from) * side).filter(|by| *by > TOUCH);
                let rafters = out.iter().enumerate();
                let rafters = rafters.filter_map(|(index, at)| Some((ahead((*at)?)?, Some(index))));
                let others = under.iter().filter_map(|(at, _)| Some((ahead(*at)?, None)));
                let mut next: Vec<(f64, Option<usize>)> = rafters.chain(others).collect();
                next.sort_by(|a, b| a.0.total_cmp(&b.0));
                let is_free = |index: usize| {
                    !has_pairs && matches!(places.get(index), Some((_, Row::Between(..))))
                };
                if let Some((near, first)) = next.first()
                    && *near > largest + TOUCH
                {
                    let after = next.get(1).map(|(far, _)| far / 2.0);
                    let moved = first
                        .filter(|index| is_free(*index))
                        .zip(after.filter(|middle| *middle <= largest + TOUCH));
                    let gone = places.iter().zip(&out).position(|((at, _), now)| {
                        now.is_none()
                            && collide(*from, *at, width)
                            && under
                                .iter()
                                .all(|(place, _)| !collide(*place, from + side * near / 2.0, width))
                    });
                    let back = gone.map(|index| (index, near / 2.0));
                    if let Some((index, by)) = moved.or(back)
                        && let Some(slot) = out.get_mut(index)
                    {
                        *slot = Some(from + side * by);
                    }
                    continue;
                }
                let [(near, Some(index)), (far, beyond), ..] = next.as_slice() else {
                    continue;
                };
                let is_free = is_free(*index);
                let usual = beyond.map_or(largest, |_| far - near);
                let is_wide = *far > largest + TOUCH;
                if is_free
                    && (!is_wide || 2.0 * near < usual)
                    && let Some(slot) = out.get_mut(*index)
                {
                    *slot = is_wide.then_some(from + side * far / 2.0);
                }
            }
        }
        Ok(out)
    }

    /// Lays the rafters under the cheeks of all dormers, where none stands there already.
    pub fn lay_under_cheeks(&mut self) -> Result<()> {
        let width = self.rules.rafter.width;
        for hole in self.holes.clone() {
            let Some((dormer, _)) = hole.dormer else {
                continue;
            };
            for (part, at) in dormer.trimmers(hole.sides, width) {
                let mut is_there = false;
                for rafter in self.rafters.iter().filter(|r| r.surface == hole.surface) {
                    let place = self.place_of(rafter)?;
                    is_there |= (place - at).abs() < TOUCH;
                    // All that is left so close belongs to another dormer.
                    if collide(place, at, width)
                        && let What::Opening(other, _) = self.stick(rafter.stick)?.key.what
                    {
                        return Err(RoofError::meeting(other, hole.id));
                    }
                }
                if !is_there {
                    self.lay_row(hole.surface, (at, What::Opening(hole.id, part)), None)?;
                }
            }
        }
        Ok(())
    }

    /// Lays timbers beside the rafters under the cheeks where these do not reach out far enough under what is on the
    /// cheeks to carry the ends of boards and battens there. Another rafter that is near does the same, and so do the
    /// headers of an opening beside the dormer: between those the timber lies in pieces.
    pub fn pack_beside_cheeks(&mut self) -> Result<()> {
        let Section { width, height } = self.rules.rafter;
        let high = PACKING.min(height);
        let mut laid: Vec<(usize, Taken)> = Vec::new();
        for hole in self.holes.clone() {
            let Some((dormer, shape)) = hole.dormer else {
                continue;
            };
            let outer = dormer.outer(width);
            let missing = dormer.needed() - outer;
            if missing < TOUCH {
                continue;
            }
            let missing = (missing / PACKING_STEP - 1e-6).ceil() * PACKING_STEP;
            let wanted = missing.max(LEAST_PACKING);
            let up = [hole.outer.0 - dormer.cladding, hole.clear.1];
            let (sin, cos) = shape.slope.sin_cos();
            let x = (shape.uphill * cos).extend(sin);
            let (headers, mut others) = self.beside_cheeks(&hole, x)?;
            others.extend(
                laid.iter()
                    .filter(|own| own.0 == hole.surface)
                    .map(|own| own.1),
            );
            for (part, from, side) in [
                (OpeningPart::PackingLeft, hole.sides.0 - outer, -1.0),
                (OpeningPart::PackingRight, hole.sides.1 + outer, 1.0),
            ] {
                // How wide it can be over this stretch.
                let room = |up: [f64; 2]| {
                    let others = others.iter().filter(|own| own.is_at(up));
                    others.fold(wanted, |room, own| {
                        let [a, b] = own.along.map(|at| (at - from) * side);
                        if a.max(b) > TOUCH {
                            room.min(a.min(b).max(0.0))
                        } else {
                            room
                        }
                    })
                };
                let mut stretches = vec![up];
                for header in &headers {
                    let [a, b] = header.along.map(|at| (at - from) * side);
                    if a.max(b) > TOUCH && a.min(b) < room(header.up) - TOUCH {
                        stretches = without(&stretches, header.up);
                    }
                }
                for up in stretches {
                    let room = room(up);
                    if room < PACKING_STEP || up[1] - up[0] < SHORTEST_PACKING * cos {
                        continue;
                    }
                    let along = [from.min(from + room * side), from.max(from + room * side)];
                    let surface = self.surface(hole.surface)?;
                    let point = |up: f64| {
                        let point = shape.right * along[1] + shape.uphill * up;
                        point.extend(surface.height_at(point))
                    };
                    let origin = point(up[0]) - surface.normal() * high;
                    let stick = Stick {
                        key: self.key(What::Opening(hole.id, part), hole.surface, None)?,
                        role: Role::Packing,
                        section: Section {
                            width: room,
                            height: high,
                        },
                        surfaces: (hole.surface, None),
                        frame: Frame::new(origin, x, (-shape.right).extend(0.0))?,
                        cuts: vec![
                            square(point(up[0]), -x, End::Start)?,
                            square(point(up[1]), x, End::End)?,
                        ],
                    };
                    let mut hips = self.hips.iter();
                    let is_in_way = |under: &crate::timbers::Under| {
                        let other = self.sticks.get(under.stick);
                        other.is_some_and(|other| stick.overlaps(other))
                    };
                    if !hips.any(is_in_way) {
                        laid.push((hole.surface, Taken { along, up }));
                        self.add(stick)?;
                    }
                }
            }
        }
        Ok(())
    }

    /// The headers of the other openings in the surface of a dormer, and what else may stand beside its cheeks there:
    /// rafters, the short ones beside openings, and the openings themselves. `x` runs up the slope.
    fn beside_cheeks(&self, hole: &Hole, x: DVec3) -> Result<(Vec<Taken>, Vec<Taken>)> {
        let half = self.rules.rafter.width / 2.0;
        let surface = self.surface(hole.surface)?;
        let eaves = eaves_direction(surface);
        let cos = x.truncate().length();
        // Where the surface is at 0 up the slope, measured along it.
        let start = x.z * surface.height_at(DVec2::ZERO);
        let (mut headers, mut others) = (Vec::new(), Vec::new());
        for rafter in self.rafters.iter().filter(|r| r.surface == hole.surface) {
            let at = self.place_of(rafter)?;
            others.push(Taken {
                along: [at - half, at + half],
                up: [f64::MIN, f64::MAX],
            });
        }
        for other in self.holes.iter().filter(|own| own.surface == hole.surface) {
            others.push(Taken {
                along: other.sides.into(),
                up: other.clear.into(),
            });
        }
        for index in &self.around_openings {
            let stick = self.stick(*index)?;
            let is_own = matches!(stick.key.what, What::Opening(id, _) if id == hole.id);
            let Some(range) = stick
                .range()
                .filter(|_| !is_own && stick.surfaces.0 == hole.surface)
            else {
                continue;
            };
            let corners = stick.box_corners(range);
            let span = |place: &dyn Fn(&DVec3) -> f64| {
                let places = corners.iter().map(place);
                places.fold([f64::MAX, f64::MIN], |[low, high], at| {
                    [low.min(at), high.max(at)]
                })
            };
            let taken = Taken {
                along: span(&|corner| eaves.dot(corner.truncate())),
                up: span(&|corner| (x.dot(*corner) - start) * cos),
            };
            if stick.role == Role::Header {
                headers.push(taken);
            } else {
                others.push(taken);
            }
        }
        Ok((headers, others))
    }

    /// The header below the front. It stands upright and carries the front as a whole: level on top, as
    /// thick as the studs, and as high as fits between the edges of the rafters beside it.
    pub(crate) fn header_under_front(&self, hole: &Hole, shape: &DormerShape) -> Result<Stick> {
        let studs = hole.clear.0 - hole.outer.0;
        let height = self.rules.rafter.height;
        let fits = (height - studs * shape.slope.sin()) / shape.slope.cos();
        let whole = (fits / 10.0).floor() * 10.0;
        let height = if whole < LEAST_HEADER {
            height
        } else {
            whole.min(height)
        };
        let point = |along: f64| {
            let middle = shape.right.dot(shape.foot.truncate());
            shape.foot + (shape.right * (along - middle)).extend(0.0)
        };
        let across = shape.right.extend(0.0);
        let origin = point(hole.sides.0) - DVec3::Z * height;
        Ok(Stick {
            key: self.key(
                What::Opening(hole.id, OpeningPart::HeaderBelow),
                hole.surface,
                None,
            )?,
            role: Role::Header,
            section: Section {
                width: studs,
                height,
            },
            surfaces: (hole.surface, None),
            frame: Frame::new(origin, across, shape.uphill.extend(0.0))?,
            cuts: vec![
                square(point(hole.sides.0), -across, End::Start)?,
                square(point(hole.sides.1), across, End::End)?,
            ],
        })
    }

    /// The rafters of a shed dormer. Those over the cheeks run out on the rafters of the roof, the ones between
    /// them end at the header.
    pub(crate) fn lay_dormer_rafters(
        &mut self,
        hole: &Hole,
        (dormer, shape): (&Dormer, &DormerShape),
        header: usize,
    ) -> Result<()> {
        let section = shape.rafter;
        let (right, uphill) = (shape.right.extend(0.0), shape.uphill.extend(0.0));
        let (sin, cos) = dormer.pitch.sin_cos();
        let (x, normal) = (uphill * cos + DVec3::Z * sin, DVec3::Z * cos - uphill * sin);
        let (main_sin, main_cos) = shape.slope.sin_cos();
        let main_x = uphill * main_cos + DVec3::Z * main_sin;
        let main_normal = DVec3::Z * main_cos - uphill * main_sin;
        let (Spacing::Even { largest: distance } | Spacing::Fixed { distance, .. }) =
            self.rules.spacing;
        let span = dormer.width - section.width;
        let most = (span / section.width).floor();
        let fields = (span / distance - 1e-9).ceil().min(most).max(1.0);
        let room = dormer.width / 2.0 - dormer.studs - section.width / 2.0 + TOUCH;
        for number in 0..=fields as u32 {
            let aside = span * (f64::from(number) / fields - 0.5);
            let middle = shape.foot + right * aside;
            let top = middle + DVec3::Z * dormer.front;
            let origin = top + right * (section.width / 2.0) - normal * section.height;
            let head = if aside.abs() <= room {
                let meet = shape.depth;
                StickCut {
                    link: Link::Side {
                        host: header,
                        face: Face::YMin,
                    },
                    ..square(
                        middle + uphill * meet + DVec3::Z * (meet * shape.slope.tan()),
                        main_x,
                        End::End,
                    )?
                }
            } else {
                square(middle, -main_normal, End::End)?
            };
            let foot = StickCut {
                reason: CutReason::Eaves,
                ..square(middle - uphill * dormer.overhang, -uphill, End::Start)?
            };
            let what = What::Opening(hole.id, OpeningPart::Rafter(number + 1));
            self.add(Stick {
                key: self.key(what, hole.surface, None)?,
                role: Role::DormerRafter,
                section,
                surfaces: (hole.surface, None),
                frame: Frame::new(origin, x, -right)?,
                cuts: vec![foot, head],
            })?;
        }
        Ok(())
    }

    /// Says which dormers stand in front of the wall, where nothing carries their front.
    pub fn look_at_fronts(&mut self) {
        for hole in &self.holes {
            let (Some((dormer, _)), Some(surface)) =
                (hole.dormer, self.roof.surfaces.get(hole.surface))
            else {
                continue;
            };
            let mut walls = self.roof.walls.iter();
            let wall = walls.find(|wall| surface.sides.contains(&wall.side));
            let by = wall.map_or(0.0, |wall| (wall.from - dormer.place).dot(wall.normal));
            if by > TOUCH {
                let dormer = dormer.id;
                self.notes.push(Note::DormerBeforeWall { dormer, by });
            }
        }
    }
}

/// What a timber or an opening takes of a surface: from where to where along the eaves and up the slope, seen from above.
#[derive(Debug, Clone, Copy)]
struct Taken {
    along: [f64; 2],
    up: [f64; 2],
}

impl Taken {
    fn is_at(&self, up: [f64; 2]) -> bool {
        self.up[0] < up[1] - TOUCH && up[0] < self.up[1] - TOUCH
    }
}

/// Whether two rafters with these middles need the same place without being the same.
fn collide(a: f64, b: f64, width: f64) -> bool {
    (TOUCH..width - TOUCH).contains(&(a - b).abs())
}
