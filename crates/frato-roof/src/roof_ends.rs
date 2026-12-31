//! The timbers where two roofs meet: those of the side roof end on the main roof, on boards along the
//! valleys, and the rafters of the main roof end at the wall where the house of the side roof stands before
//! it. Specification: `docs/specs/roof.md`, section 7.

use frato_geom::{DVec2, DVec3, Frame, Plane};

use crate::error::{Note, Result};
use crate::framing::{CutReason, End, Role, What};
use crate::meeting::{Abutment, CLADDING, Cover, edges_of, flat};
use crate::openings::TOUCH;
use crate::rules::Section;
use crate::spread::{SAME, eaves_direction};
use crate::stick::{Link, Stick};
use crate::timbers::Builder;

/// Valley boards without a width of their own come in steps of this.
const BOARD_STEP: f64 = 20.0;
/// A rafter of the main roof counts as one without a tail if the side roof lies lower than the main one
/// this far beside it.
const BARE: f64 = 150.0;

/// Where to look for what a valley board ends at.
struct BoardEnd {
    surface: usize,
    node: DVec3,
    end: End,
}

impl Builder<'_> {
    /// Ends the rafters of the main roof at the wall where the house of a side roof stands before it.
    pub fn end_at_houses(&mut self, covers: &[Cover]) -> Result<()> {
        let near = CLADDING + self.rules.rafter.width / 2.0;
        let mut bare = 0;
        for cover in covers {
            let Some(house) = cover.house else {
                continue;
            };
            for rafter in self.rafters.clone() {
                let surface = self.surface(rafter.surface)?;
                if !cover.lies_on(surface) {
                    continue;
                }
                let (eaves, uphill) = (eaves_direction(surface), surface.uphill);
                let [a, b] = house.map(|point| eaves.dot(point));
                let (from, to) = (a.min(b), a.max(b));
                let at = self.place_of(&rafter)?;
                let wall = uphill.dot(house[0]);
                if at < from - near || at > to + near || rafter.chord.from > wall - TOUCH {
                    continue;
                }
                let inwards = BARE.copysign((from + to) / 2.0 - at);
                let before = eaves * (at + inwards) + uphill * (wall - 10.0);
                bare += usize::from(at > from && at < to && !cover.is_over(before));
                let plane = Plane::new(house[0].extend(0.0), (-uphill).extend(0.0))?;
                self.end_at_wall(rafter.stick, plane);
            }
        }
        if bare > 0 {
            self.notes.push(Note::NoTails { count: bare });
        }
        Ok(())
    }

    /// Cuts the tail of a rafter off at the wall.
    fn end_at_wall(&mut self, index: usize, plane: Plane) {
        if let Some(stick) = self.sticks.get_mut(index) {
            stick.cuts.retain(|cut| cut.reason != CutReason::Eaves);
        }
        self.cut(index, plane, End::Start, Link::None, CutReason::Wall);
    }

    /// Ends all timbers of a side roof at the main roof and lays the valley boards they stand on.
    pub fn end_at_roof(&mut self, abutment: &Abutment) -> Result<()> {
        self.keep_off_layers(abutment)?;
        let up = abutment.normal();
        let thick = abutment.board.thickness;
        let raised = Plane::new(abutment.foot + up * thick, -up)?;
        let bare = Plane::new(abutment.foot, -up)?;
        let face = Plane::new(abutment.foot, abutment.uphill.extend(0.0))?;
        // A level timber that is this high goes over the wall.
        let over_wall = abutment.foot.z + thick / abutment.pitch.cos();
        let (mut ridge, mut middle) = (0, 0);
        for index in 0..self.sticks.len() {
            if self.left_out.contains(&index) || self.gone.contains(&index) {
                continue;
            }
            let stick = self.stick(index)?;
            let Some(range) = stick.range() else {
                continue;
            };
            let outline = stick.plan().outline;
            let places = outline.iter().map(|corner| abutment.behind(*corner));
            let far = places.fold(f64::MIN, f64::max);
            if far <= TOUCH - abutment.overhang {
                continue;
            }
            let (role, x, low) = (stick.role, stick.frame.x(), stick.frame.origin().z);
            let end = |plane: &Plane| {
                if plane.normal().dot(x) > 0.0 {
                    End::End
                } else {
                    End::Start
                }
            };
            let corners = stick.box_corners(range);
            let touches = |plane: &Plane| corners.iter().any(|c| plane.signed_distance(*c) > 1e-3);
            let mut is_on_roof = false;
            if role == Role::CollarTie {
                if touches(&raised) {
                    self.gone.push(index);
                }
                continue;
            } else if x.z.abs() < 1e-9 && abutment.at_opening {
                // The foot purlins lie on the rafters under the cheeks, the ridge board on those behind the opening.
                let plane = if role == Role::WallPlate {
                    bare
                } else {
                    raised
                };
                if touches(&plane) {
                    self.cut(index, plane, end(&plane), Link::None, CutReason::Roof);
                }
            } else if x.z.abs() < 1e-9 {
                if far <= TOUCH {
                    continue;
                }
                if low < over_wall {
                    let cladding = abutment.cladding.filter(|cladding| low < cladding.top);
                    let before = cladding.map_or(0.0, |cladding| cladding.thickness);
                    let place = abutment.foot - (abutment.uphill * before).extend(0.0);
                    let face = Plane::new(place, face.normal())?;
                    self.cut(index, face, end(&face), Link::None, CutReason::Wall);
                } else if touches(&raised) {
                    self.cut(index, raised, end(&raised), Link::None, CutReason::Roof);
                    ridge += usize::from(role == Role::RidgePurlin);
                    middle += usize::from(role == Role::MiddlePurlin);
                }
            } else if far > 1.0 {
                is_on_roof = touches(&raised);
                if is_on_roof {
                    self.cut(index, raised, end(&raised), Link::None, CutReason::Roof);
                }
            } else {
                // Over the eaves of the main roof the end lies on the rafters there, beside a dormer as high as the
                // valley boards behind it, so that the boards of the main roof go on below. Where that took the
                // bearing on the wall plate too, it stops at the wall.
                let (plane, more) = if abutment.at_opening {
                    (raised, thick / abutment.pitch.cos())
                } else {
                    (bare, 0.0)
                };
                if touches(&plane) {
                    let top = abutment.foot.z + far * abutment.pitch.tan() + more;
                    match self.wall_under(index)? {
                        Some((wall, underside)) if top > underside => self.end_at_wall(index, wall),
                        _ => self.cut(index, plane, end(&plane), Link::None, CutReason::Roof),
                    }
                }
            }
            if self.stick(index)?.range().is_none() {
                self.gone.push(index);
                self.rafters.retain(|rafter| rafter.stick != index);
                continue;
            }
            let mut rafters = self.rafters.iter_mut();
            if let Some(rafter) = rafters.find(|rafter| rafter.stick == index) {
                rafter.on_roof |= is_on_roof;
            }
        }
        if ridge + middle > 0 {
            self.notes.push(Note::PurlinOnRoof { ridge, middle });
        }
        if thick > 0.0 {
            self.lay_valley_boards(abutment)?;
        }
        Ok(())
    }

    /// Leaves out the rafters that would stand in the outer layers of the wall: the plates end before those. One that
    /// carries a header stays.
    fn keep_off_layers(&mut self, abutment: &Abutment) -> Result<()> {
        let Some(cladding) = abutment.cladding else {
            return Ok(());
        };
        // From where to where a timber lies, seen from the wall.
        let reach = |stick: &Stick| {
            let outline = stick.plan().outline;
            let places = outline.iter().map(|corner| abutment.behind(*corner));
            places.fold((f64::MAX, f64::MIN), |(near, far), at| {
                (near.min(at), far.max(at))
            })
        };
        let mut out = Vec::new();
        let mut kept = 0usize;
        for rafter in &self.rafters {
            let stick = self.stick(rafter.stick)?;
            let Some(range) = stick.range() else {
                continue;
            };
            let corners = stick.box_corners(range);
            let low = corners.iter().map(|c| c.z).fold(f64::MAX, f64::min);
            let (near, far) = reach(stick);
            let is_in = far > TOUCH - cladding.thickness && far <= 1.0 && low < cladding.top;
            let around = self.around_openings.iter();
            let mut around = around.filter_map(|index| self.sticks.get(*index));
            let has_header = around.any(|header| {
                let (from, to) = reach(header);
                header.surfaces.0 == stick.surfaces.0 && from < far + 1.0 && to > near - 1.0
            });
            if is_in {
                if has_header {
                    kept += 1;
                } else {
                    out.push(rafter.stick);
                }
            }
        }
        if kept > 0 {
            self.notes.push(Note::HeaderInLayers { count: kept });
        }
        if out.is_empty() {
            return Ok(());
        }
        self.rafters.retain(|rafter| !out.contains(&rafter.stick));
        let count = out.len();
        self.notes.push(Note::InLayers { count });
        // Its collar tie hangs on nothing then.
        let ties = self.ties.iter().copied().filter(|tie| {
            let cuts = self.sticks.get(*tie).map(|tie| tie.cuts.as_slice());
            cuts.unwrap_or_default()
                .iter()
                .any(|cut| matches!(cut.link, Link::Side { host, .. } if out.contains(&host)))
        });
        let ties: Vec<usize> = ties.collect();
        self.gone.extend(out.into_iter().chain(ties));
        Ok(())
    }

    /// The outer face of the wall under a rafter that starts at the eaves, and the height of its underside
    /// there.
    fn wall_under(&self, index: usize) -> Result<Option<(Plane, f64)>> {
        let stick = self.stick(index)?;
        let surface = self.surface(stick.surfaces.0)?;
        let is_rafter = self.rafters.iter().any(|rafter| rafter.stick == index);
        let mut walls = self.roof.walls.iter();
        let wall = walls.find(|wall| surface.sides.contains(&wall.side));
        let Some(wall) = wall.filter(|_| is_rafter && surface.band == 0) else {
            return Ok(None);
        };
        let plane = Plane::new(wall.from.extend(0.0), (-surface.uphill).extend(0.0))?;
        let depth = stick.section.height / surface.pitch.cos();
        Ok(Some((plane, surface.height_at(wall.from) - depth)))
    }

    /// Lays a board along every valley, from the wall under the main surface to the tip.
    fn lay_valley_boards(&mut self, abutment: &Abutment) -> Result<()> {
        let up = abutment.normal();
        let thick = abutment.board.thickness;
        let mut valleys: Vec<(usize, [DVec3; 2])> = Vec::new();
        for (index, surface) in self.roof.surfaces.iter().enumerate() {
            let own = abutment.valleys(surface, 0.0).into_iter();
            valleys.extend(own.map(|ends| (index, ends)));
        }
        for (place, (index, [low, high])) in valleys.iter().enumerate() {
            let own = self.surface(*index)?.normal();
            let x = (*high - *low).normalize_or_zero();
            let y = up.cross(x);
            // Square to the valley on the main surface, in under the side roof.
            let inward = if y.dot(own) < 0.0 { y } else { -y };
            let sharp = -inward.dot(own);
            if sharp < 1e-3 {
                continue;
            }
            // The upper edge lies in the surface of the side roof, and the cuts of its rafters all on the board.
            let needed = self.rules.rafter.height / sharp;
            let needed = (needed / BOARD_STEP - 1e-6).ceil() * BOARD_STEP;
            let width = abutment.board.width.unwrap_or(needed);
            let edge = thick * up.dot(own) / sharp;
            let near = if inward.dot(y) > 0.0 {
                edge
            } else {
                edge + width
            };
            let stick = self.add(Stick {
                key: self.key(What::ValleyBoard, *index, None)?,
                role: Role::ValleyBoard,
                section: Section {
                    width,
                    height: thick,
                },
                surfaces: (*index, None),
                frame: Frame::new(*low + inward * near, x, y)?,
                cuts: Vec::new(),
            })?;
            if abutment.at_opening {
                // With hardly any roof over the cheeks the valley begins behind the header, but not all of the board.
                let header = Plane::new(abutment.foot, (-abutment.uphill).extend(0.0))?;
                self.cut(stick, header, End::Start, Link::None, CutReason::Wall);
            }
            for (end, node, back) in [(End::Start, *low, x), (End::End, *high, -x)] {
                let others = valleys.iter().enumerate();
                let others = others.filter(|(other, _)| *other != place);
                let others = others.flat_map(|(_, (_, [a, b]))| [(*a, *b - *a), (*b, *a - *b)]);
                let mut others = others.filter(|(other, _)| other.distance(node) < SAME);
                let (normal, reason) = if let Some((_, way)) = others.next() {
                    (way.normalize_or_zero() - back, CutReason::Mitre)
                } else {
                    let surface = *index;
                    self.edge_of_board(abutment, &BoardEnd { surface, node, end })?
                };
                self.cut(stick, Plane::new(node, normal)?, end, Link::None, reason);
            }
        }
        Ok(())
    }

    /// Which way a valley board ends that meets no other one there.
    fn edge_of_board(
        &self,
        abutment: &Abutment,
        BoardEnd { surface, node, end }: &BoardEnd,
    ) -> Result<(DVec3, CutReason)> {
        let place = node.truncate();
        if *end == End::Start && abutment.behind(place).abs() < SAME {
            return Ok(((-abutment.uphill).extend(0.0), CutReason::Wall));
        }
        // Along the edge there, of the side roof or of the main one. Of two that meet at the tip it is the
        // one that runs up the main roof.
        let own = flat(&self.surface(*surface)?.polygon);
        let edges = edges_of(&own).chain(edges_of(&abutment.outline));
        let edges = edges.filter_map(|(a, b)| {
            let along = (b - a).normalize_or_zero();
            let share = along.dot(place - a) / a.distance(b).max(1e-9);
            let is_there =
                along.perp_dot(place - a).abs() < SAME && (-1e-3..1.001).contains(&share);
            is_there.then_some(along)
        });
        let climbs = |dir: &DVec2| dir.dot(abutment.uphill).abs();
        let along = edges.max_by(|a, b| climbs(a).total_cmp(&climbs(b)));
        // Outlines run anticlockwise: their outside lies on the right.
        let outward = -along.unwrap_or(abutment.uphill.perp()).perp();
        Ok((outward.extend(0.0), CutReason::Verge))
    }
}
