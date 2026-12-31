//! End cuts at timbers that got another pitch. A foot that was cut plumb is cut plumb because it is a foot, not because
//! the rafter happened to rise by that angle: what was plumb or level stays so, and every other cut keeps its angle to the
//! timber.
//!
//! A cut near an end goes along with it as long as that is the same end: the same ridge, eaves or verge. What the roof itself
//! does to the end says which it is. Where a window, a chimney or a joined roof made a new end, the cut stays where it is on
//! the building.

use std::collections::{BTreeMap, BTreeSet};

use frato_geom::{Convex, Cut, DVec2, DVec3, Frame, Plane};

use crate::bound::Turned;
use crate::chamfer::Chamfer;
use crate::element::{Element, ElementId};
use crate::geometry::Beam;
use crate::joint::{
    End, EndCut, Face, Joint, JointId, JointParams, MAX_END_ANGLE, PlaneCut, RidgeCut, Trim,
};
use crate::model::Model;
use crate::part::Part;
use crate::settle::cut;
use crate::solve::end_normal;

/// A cut within 0.05 degrees of plumb or level is that.
pub(crate) const TRUE: f64 = 0.000_872_66;
/// A cut plane whose normal has a smaller share than this along the timber runs along it and ends nothing.
pub(crate) const ALONG: f64 = 0.1;
/// A point that is no further from a plane lies on it, in mm.
const ON_PLANE: f64 = 1e-3;
/// Directions that differ by less are the same.
pub(crate) const SAME: f64 = 1e-9;
/// Two directions in plan are square to each other, or opposite, within this.
const SQUARE: f64 = 1e-3;
/// Planes of two timbers that are no further apart are one, in mm.
pub(crate) const NEAR: f64 = 1.0;
/// So far beyond the ends of a rafter a purlin still lies under it, in mm.
const BESIDE: f64 = 500.0;
/// A rafter that moved further aside than this took the place of another one, in mm.
pub(crate) const ELSEWHERE: f64 = 500.0;

/// A cut at an end that keeps its angle to a timber with another pitch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeptCut {
    pub joint: JointId,
    pub element: ElementId,
    pub end: End,
    /// It was plumb or level, but at this pitch the timber cannot be cut that way.
    pub was_true: bool,
}

/// The side that goes, in the frame of the timber.
pub(crate) fn outward(params: &JointParams) -> Option<(ElementId, DVec3)> {
    match params {
        JointParams::EndCut(p) => Some((p.element, end_normal(p))),
        JointParams::PlaneCut(p) => {
            let normal = p.normal.try_normalize()?;
            let is_kept = normal.dot(p.keep - p.point) > 0.0;
            Some((p.element, if is_kept { -normal } else { normal }))
        }
        _ => None,
    }
}

/// What a plumb or level direction is after the timber turned from `was` to `is`. `None` for any other direction.
fn held(normal: DVec3, was: DVec3, is: DVec3) -> Option<DVec3> {
    let is_level = normal.truncate().length() <= TRUE;
    if !is_level && normal.z.abs() > TRUE {
        return None;
    }
    straightened(normal, is_level, (was, is))
}

/// A direction made level or plumb. A plumb cut turns in plan as its timber does from `was` to `is`.
pub(crate) fn straightened(
    normal: DVec3,
    is_level: bool,
    (was, is): (DVec3, DVec3),
) -> Option<DVec3> {
    if is_level {
        return Some(DVec3::Z * normal.z.signum());
    }
    let flat = normal.with_z(0.0).try_normalize()?;
    let plan = |along: DVec3| along.with_z(0.0).try_normalize();
    let Some((was, is)) = plan(was).zip(plan(is)) else {
        return Some(flat);
    };
    let (cos, sin) = (was.dot(is), was.cross(is).z);
    Some(DVec3::new(
        flat.x * cos - flat.y * sin,
        flat.x * sin + flat.y * cos,
        0.0,
    ))
}

/// The point of a cut face that lies furthest out along the timber. There a foot cut plumb and level keeps its corner, and
/// a single cut the length that is to be sawn.
fn furthest(beam: &Beam<'_>, part: &Part, own: JointId, plane: &Plane) -> Option<DVec3> {
    let (start, end) = part.extension;
    let blank = Convex::block(DVec3::new(-start, 0.0, 0.0), beam.size() + DVec3::X * end)?;
    let others = part.cuts.iter().filter(|cut| cut.joint != own);
    let body = others.fold(blank, |body, cut| match &cut.cut {
        Cut::Trim(other) => body.behind(other).unwrap_or(body),
        Cut::Remove(_) => body,
    });
    let body = body.behind(plane)?;
    let out = plane.normal().x.signum();
    let face = body.corners().iter().copied();
    let face = face.filter(|corner| plane.signed_distance(*corner).abs() < 1e-6);
    face.max_by(|a, b| (a.x * out).total_cmp(&(b.x * out)))
}

/// The plane with which a joint cuts an end off.
fn plane_of(part: &Part, joint: JointId) -> Option<&Plane> {
    let mut own = part.cuts.iter().filter(|cut| cut.joint == joint);
    own.find_map(|cut| match &cut.cut {
        Cut::Trim(plane) => Some(plane),
        Cut::Remove(_) => None,
    })
}

/// Where that point lay before the change, in the timber as it is now. The other cuts of the end may be at the new pitch
/// already, so the corner that two of them have is only known from before.
fn kept_corner(
    (was, is): (&Element, &Element),
    part: &Part,
    joint: JointId,
    end: End,
) -> Option<DVec3> {
    let beam = Beam::of(was)?;
    let at = furthest(&beam, part, joint, plane_of(part, joint)?)?;
    let longer = match end {
        End::Start => 0.0,
        End::End => is.length() - was.length(),
    };
    (was.section() == is.section()).then_some(at + DVec3::X * longer)
}

/// The planes with which the roof itself cuts an end plumb.
pub(crate) struct OwnPlumb<'a> {
    planes: Vec<&'a Plane>,
    /// 1 at the head and -1 at the foot.
    out: f64,
}

impl<'a> OwnPlumb<'a> {
    pub fn of(
        (element, part): (&Element, &'a Part),
        end: End,
        is_meant: impl Fn(&Plane, JointId) -> bool,
    ) -> Self {
        let out = Beam::outward(end).x;
        let planes = part.cuts.iter().filter_map(|cut| match &cut.cut {
            Cut::Trim(plane) if is_meant(plane, cut.joint) => Some(plane),
            _ => None,
        });
        let planes = planes.filter(|plane| {
            let world = element.frame.vector_to_world(plane.normal());
            world.z.abs() <= TRUE && plane.normal().x * out > ALONG
        });
        Self {
            planes: planes.collect(),
            out,
        }
    }

    /// Where along the timber they end it at this side and height: the one that lies furthest in counts.
    fn place(&self, y: f64, z: f64) -> Option<f64> {
        let at = DVec3::new(0.0, y, z);
        let places = self
            .planes
            .iter()
            .map(|plane| -plane.signed_distance(at) / plane.normal().x);
        places.min_by(|a, b| (a * self.out).total_cmp(&(b * self.out)))
    }

    /// The furthest corner that they leave at this height. At a hip rafter two of them meet there.
    pub fn tip(&self, width: f64, z: f64) -> Option<DVec3> {
        let slope = |plane: &Plane| -plane.normal().y / plane.normal().x;
        let start = |plane: &Plane| -plane.signed_distance(DVec3::Z * z) / plane.normal().x;
        let pairs = self.planes.iter().enumerate().flat_map(|(at, a)| {
            let others = self.planes.iter().skip(at + 1);
            others.map(|b| (start(b) - start(a)) / (slope(a) - slope(b)))
        });
        let sides = pairs.filter(|y| y.is_finite() && (0.0..=width).contains(y));
        let corners = sides.chain([0.0, width]);
        let corners = corners.filter_map(|y| Some(DVec3::new(self.place(y, z)?, y, z)));
        corners.max_by(|a, b| (a.x * self.out).total_cmp(&(b.x * self.out)))
    }
}

/// A point of a plumb or level cut by hand where the roof's own plumb cut makes the corner with it, or lies further in at the new
/// pitch. The roof lays its cut anew through the edge of the timber, and the one by hand stays as high over that. `corner` is that of
/// before in the timber as it is now. `None` if the cuts made by hand keep it.
fn sawn_corner(
    (was, old_part): (&Element, &Part),
    (is, part): (&Element, &Part),
    (plane, corner, end): (&Plane, DVec3, End),
    is_own: impl Fn(JointId) -> bool,
) -> Option<DVec3> {
    let up = |element: &Element| element.frame.vector_to_local(DVec3::Z);
    let normal = was.frame.vector_to_world(plane.normal());
    let is_level = normal.z.abs() > 0.5;
    // Beside a plumb cut only one that runs the same way makes the same corner all across the timber.
    let counts = |element: &Element, other: &Plane, joint: JointId| {
        let other = element.frame.vector_to_world(other.normal());
        is_own(joint) && (is_level || other.dot(normal) > 1.0 - SQUARE)
    };
    let before = OwnPlumb::of((was, old_part), end, |plane, id| counts(was, plane, id));
    let after = OwnPlumb::of((is, part), end, |plane, id| counts(is, plane, id));
    let out = before.out;
    let longer = match end {
        End::Start => 0.0,
        End::End => is.length() - was.length(),
    };
    let section = is.section()?;
    let (width, height) = (section.width(), section.height());
    // Asked all across the timber, so that it is answered alike on the way back.
    let was_at = before.tip(width, corner.z)?.x + longer;
    let is_at = after.tip(width, corner.z)?.x;
    if (corner.x - was_at) * out < -ON_PLANE && (corner.x - is_at) * out <= ON_PLANE {
        return None;
    }
    // The edge on the side that a level cut takes off.
    let edge = if is_level && normal.z > 0.0 {
        height
    } else {
        0.0
    };
    let (old_tip, tip) = (before.tip(width, edge)?, after.tip(width, edge)?);
    if !is_level {
        return Some(tip);
    }
    let old = corner - DVec3::X * longer;
    Some(tip + up(is) * up(was).dot(old - old_tip))
}

/// `mitre` and `plumb` of an end cut whose normal out of the timber is this one, if there can be such a cut.
pub(crate) fn angles(end: End, normal: DVec3) -> Option<(f64, f64)> {
    let n = normal * Beam::outward(end).x;
    let (mitre, plumb) = (n.y.clamp(-1.0, 1.0).asin(), (0.0 - n.z).atan2(n.x));
    (n.x > 0.0 && mitre.abs().max(plumb.abs()) <= MAX_END_ANGLE).then_some((mitre, plumb))
}

/// The same cut through a point with another direction, if a cut of this kind can have it.
pub(crate) fn turned(
    old: &JointParams,
    beam: &Beam<'_>,
    at: DVec3,
    normal: DVec3,
) -> Option<JointParams> {
    match old {
        JointParams::EndCut(p) => {
            let (mitre, plumb) = angles(p.end, normal)?;
            let inset = beam.support_min(beam.end_x(p.end), normal) - normal.dot(at);
            if inset < -1e-6 {
                // An end cut cannot lie beyond the corner of the timber as drawn. Where another cut took that corner, this one
                // still goes through the one that both have, so it is kept as a plane.
                // The point that says which side stays lies behind the whole timber, wherever in it the cut is moved to.
                let behind = 2.0 * beam.size().length();
                return Some(JointParams::PlaneCut(PlaneCut {
                    element: p.element,
                    point: at,
                    normal,
                    keep: at - normal * behind,
                }));
            }
            Some(JointParams::EndCut(EndCut {
                mitre,
                plumb,
                inset: if inset > 1e-6 { inset } else { 0.0 },
                ..*p
            }))
        }
        JointParams::PlaneCut(p) => {
            let (_, was) = outward(old)?;
            let deep = was.dot(p.keep - p.point);
            (was.x * normal.x > 0.0).then_some(JointParams::PlaneCut(PlaneCut {
                point: at,
                normal,
                keep: at + normal * deep,
                ..*p
            }))
        }
        _ => None,
    }
}

impl Model {
    // A cut already transferred to a different blank needs only its angle held.
    pub(crate) fn transferred(&self, joint: JointId, id: ElementId) -> bool {
        self.joint(joint)
            .and_then(|j| outward(&j.params))
            .is_some_and(|(owner, _)| owner != id)
    }

    /// Makes cuts at the ends of timbers that got another pitch plumb or level again if they were so in `before`. The answer
    /// names the others, which keep their angle. Those in `done` are left out. Cuts kept as planes have to be at their ends already, see
    /// [`Self::settle`].
    pub(crate) fn hold_ends(
        &mut self,
        before: &Self,
        is_meant: impl Fn(&Joint) -> bool,
        done: &BTreeSet<JointId>,
    ) -> crate::Result<Vec<KeptCut>> {
        let mut kept = Vec::new();
        let mut next: Vec<(JointId, JointParams)> = Vec::new();
        let mut parts: BTreeMap<ElementId, Option<Part>> = BTreeMap::new();
        let mut old_parts: BTreeMap<ElementId, Option<Part>> = BTreeMap::new();
        let open = |joint: &&Joint| joint.enabled && !done.contains(&joint.id);
        for joint in self.joints().filter(open) {
            let Some((id, normal)) = outward(&joint.params).filter(|_| is_meant(joint)) else {
                continue;
            };
            let Some((owner, old)) = before.joint(joint.id).and_then(|j| outward(&j.params)) else {
                continue;
            };
            let Some((was, is)) = before.element(owner).zip(self.element(id)) else {
                continue;
            };
            let Some(beam) = Beam::of(is) else { continue };
            if !is_turned(was, is) || normal.x.abs() <= SAME {
                continue;
            }
            let end = if normal.x > 0.0 { End::End } else { End::Start };
            let mut keep = |was_true: bool| {
                if normal.x.abs() > ALONG {
                    kept.push(KeptCut {
                        joint: joint.id,
                        element: id,
                        end,
                        was_true,
                    });
                }
            };
            let world = was.frame.vector_to_world(old);
            let Some(world) = held(world, was.frame.x(), is.frame.x()) else {
                keep(false);
                continue;
            };
            let part = parts.entry(id).or_insert_with(|| self.part(id).ok());
            let found = part.as_ref().and_then(|part| {
                let plane = plane_of(part, joint.id)?;
                let old_part = old_parts
                    .entry(owner)
                    .or_insert_with(|| before.part(owner).ok());
                let corner = old_part
                    .as_ref()
                    .and_then(|old| kept_corner((was, is), old, joint.id, end))
                    .filter(|corner| plane.signed_distance(*corner).abs() < ON_PLANE);
                let sawn = corner
                    .zip(old_part.as_ref())
                    .and_then(|(corner, old_part)| {
                        // One that is gone now was made by the roof as well.
                        let own = |joint: JointId| self.joint(joint).is_none_or(|it| !is_meant(it));
                        sawn_corner((was, old_part), (is, part), (plane, corner, end), own)
                    });
                let at = sawn
                    .or(corner)
                    .or_else(|| furthest(&beam, part, joint.id, plane))
                    .unwrap_or(plane.origin());
                turned(&joint.params, &beam, at, is.frame.vector_to_local(world))
            });
            match found.filter(|params| params.validate().is_ok()) {
                Some(params) => next.push((joint.id, params)),
                None => keep(true),
            }
        }
        for (id, params) in next {
            self.replace_joint(id, params)?;
        }
        Ok(kept)
    }

    /// Lets the cuts and notches at ends follow where the timbers of a roof were worked out anew, not moved: they go with their
    /// end as long as it is the same one, else they stay where they are on the building. What was plumb or level in `before`
    /// stays so if the pitch changed. What was bound when somebody made it goes with that, see `bound.rs`; that needs the line
    /// of the wall of a rafter, before and after. An unbound hand cut on a resized wall plate
    /// (`plate_cut`) follows its own end only if that end still belongs to the same wall end,
    /// opening or joint. The two flags are for start and end respectively.
    pub fn turn_ends(
        &mut self,
        before: &Self,
        is_meant: impl Fn(JointId) -> bool,
        wall: impl Fn(ElementId) -> Option<[Frame; 2]>,
        plate_cut: impl Fn(JointId, ElementId) -> Option<[bool; 2]>,
    ) -> crate::Result<Turned> {
        let mut done = Turned::default();
        let followed = self.follow_bound(before, &is_meant, &wall, &mut done)?;
        let mut roofs: Option<(Roof<'_>, Roof<'_>)> = None;
        let mut moved: Vec<(JointId, JointParams)> = Vec::new();
        let open = |joint: &&Joint| is_meant(joint.id) && !followed.contains(&joint.id);
        for joint in self.joints().filter(open) {
            let id = match &joint.params {
                JointParams::PlaneCut(p) => p.element,
                JointParams::Recess(p) => p.element,
                _ => continue,
            };
            if before.transferred(joint.id, id) {
                continue;
            }
            let Some(pair) = before.element(id).zip(self.element(id)) else {
                continue;
            };
            if !pair.1.has_free_length() || pair.0.kind == pair.1.kind {
                continue;
            }
            if let JointParams::Recess(old) = &joint.params
                && let Some(next) = Chamfer::kept(old, pair.0, pair.1)
            {
                moved.push((joint.id, JointParams::Recess(next)));
                continue;
            }
            if joint.bound.is_none()
                && let Some(same) = plate_cut(joint.id, id)
            {
                let next = follow_plate(&joint.params, pair, same);
                if joint.enabled {
                    // Report what the solver finds on the final plate, including a cut that
                    // would now take away the whole timber and is therefore not applied.
                    done.off.push((joint.id, id));
                    if let JointParams::Recess(old) = &joint.params
                        && old.end(pair.0).is_some()
                        && let JointParams::Recess(now) = next.as_ref().unwrap_or(&joint.params)
                        && now
                            .reach(pair.1)
                            .is_some_and(|(from, to)| from > SAME && to < pair.1.length() - SAME)
                    {
                        done.grooves.push((joint.id, id));
                    }
                }
                moved.extend(next.map(|next| (joint.id, next)));
                continue;
            }
            let (was, is) = roofs.get_or_insert_with(|| {
                // A joint that is gone now was one of the roof.
                let is_gone = |id| self.joint(id).is_none();
                let was = Roof::new(before, |id| is_gone(id) || !is_meant(id));
                (was, Roof::new(self, |id| !is_meant(id)))
            });
            let mut next = if is_turned(pair.0, pair.1) {
                follow_turned(&joint.params, pair, (was, is))
            } else {
                follow_straight(&joint.params, pair, (was, is))
            };
            // With another section it is as deep as before from the side that it is open to.
            if let JointParams::Recess(old) = &joint.params
                && let Some([across, up]) = old.beside(pair.0, pair.1)
            {
                let by = DVec3::new(0.0, across.unwrap_or(0.0), up.unwrap_or(0.0));
                let along = next.as_ref().unwrap_or(&joint.params);
                if let JointParams::Recess(p) = along
                    && by != DVec3::ZERO
                {
                    next = Some(JointParams::Recess(p.shifted(by)));
                }
            }
            moved.extend(next.map(|next| (joint.id, next)));
        }
        for (id, params) in moved {
            self.replace_joint(id, params)?;
        }
        let kept = self.hold_ends(before, |joint| is_meant(joint.id), &followed)?;
        done.kept.extend(kept);
        Ok(done)
    }
}

impl JointParams {
    /// Which end a plane or end cut takes off, by its waste side.
    pub fn cut_end(&self, model: &Model) -> Option<(ElementId, End)> {
        let (id, out) = outward(self)?;
        let end = end_towards(out)?;
        if let Self::PlaneCut(p) = self {
            let beam = Beam::of(model.element(id)?)?;
            let at = out.dot(p.point);
            if at < beam.support_min(beam.end_x(end.opposite()), out)
                || at > beam.support_max(beam.end_x(end), out)
            {
                return None;
            }
        }
        Some((id, end))
    }

    /// The same cut in world space on a different piece of a straight plate.
    /// Only transfer a complete cut, never a guess at which piece owns a slant.
    pub fn on_plate(&self, was: &Element, target: ElementId, is: &Element) -> Option<Self> {
        let by = is.frame.point_to_local(was.frame.origin());
        if was.section() != is.section()
            || was.frame.x().distance(is.frame.x()) > SAME
            || was.frame.y().distance(is.frame.y()) > SAME
            || by.y.abs() > ON_PLANE
            || by.z.abs() > ON_PLANE
        {
            return None;
        }
        let inside = |x: f64| x > ON_PLANE && x < is.length() - ON_PLANE;
        match self {
            Self::PlaneCut(p) => {
                let (_, out) = outward(self)?;
                end_towards(out)?;
                let beam = Beam::of(is)?;
                let point = p.point + by;
                let at = |side: f64| (out.dot(point) - side) / out.x;
                if !inside(at(beam.support_min(0.0, out)))
                    || !inside(at(beam.support_max(0.0, out)))
                {
                    return None;
                }
                Some(Self::PlaneCut(PlaneCut {
                    element: target,
                    point,
                    keep: p.keep + by,
                    ..*p
                }))
            }
            Self::Recess(p) => {
                let (from, to) = p.whole_reach(was)?;
                if !inside(from + by.x) || !inside(to + by.x) || p.plate_end(was).is_some() {
                    return None;
                }
                let mut next = p.shifted(by);
                next.element = target;
                Some(Self::Recess(next))
            }
            _ => None,
        }
    }
}

/// A groove between the ends stays on the building even if both ends moved.
fn follow_plate(
    old: &JointParams,
    pair: (&Element, &Element),
    [start, end]: [bool; 2],
) -> Option<JointParams> {
    let side = match old {
        JointParams::PlaneCut(_) => end_towards(outward(old)?.1),
        JointParams::Recess(p) => p.plate_end(pair.0),
        _ => return None,
    };
    if !matches!(
        (side, start, end),
        (Some(End::Start), true, _) | (Some(End::End), _, true)
    ) {
        return shifted_cut(old, -went_along(pair.0, pair.1)?);
    }
    cut(old, pair, None)
}

/// A cut or a notch at a timber that got another pitch.
fn follow_turned(
    old: &JointParams,
    (was, is): (&Element, &Element),
    roofs: (&Roof<'_>, &Roof<'_>),
) -> Option<JointParams> {
    match old {
        JointParams::Recess(p)
            if p.end(was) == Some(End::End) && is_same_end(p.element, End::End, roofs) =>
        {
            let by = DVec3::X * (is.length() - was.length());
            Some(JointParams::Recess(p.shifted(by)))
        }
        JointParams::PlaneCut(_) => cut(old, (was, is), None),
        _ => None,
    }
}

/// A cut or a notch at a timber that keeps its pitch, but begins or ends elsewhere.
fn follow_straight(
    old: &JointParams,
    (was, is): (&Element, &Element),
    roofs: (&Roof<'_>, &Roof<'_>),
) -> Option<JointParams> {
    let end = match old {
        JointParams::PlaneCut(_) => {
            let (_, out) = outward(old)?;
            Some(end_towards(out)?)
        }
        JointParams::Recess(p) => p.end(was),
        _ => return None,
    };
    let id = *old.elements().first()?;
    let mut ends = [End::Start, End::End].into_iter();
    if is_level(was) && !ends.any(|end| roofs.0.is_at_verge(id, end)) {
        return None;
    }
    let is_same = end.is_some_and(|end| is_same_end(id, end, roofs));
    let by = match end {
        Some(End::Start) if is_same => 0.0,
        Some(End::End) if is_same && was.section() == is.section() => is.length() - was.length(),
        _ => -went_along(was, is)?,
    };
    shifted_cut(old, by)
}

fn shifted_cut(old: &JointParams, by: f64) -> Option<JointParams> {
    if by.abs() <= SAME {
        return None;
    }
    let by = DVec3::X * by;
    Some(match old {
        JointParams::PlaneCut(p) => JointParams::PlaneCut(PlaneCut {
            point: p.point + by,
            keep: p.keep + by,
            ..*p
        }),
        JointParams::Recess(p) => JointParams::Recess(p.shifted(by)),
        _ => return None,
    })
}

/// The end that a cut takes off whose waste lies there.
pub(crate) fn end_towards(out: DVec3) -> Option<End> {
    (out.x.abs() > ALONG).then_some(if out.x > 0.0 { End::End } else { End::Start })
}

fn is_level(element: &Element) -> bool {
    element.frame.x().z.abs() <= SAME
}

/// Whether it rises like a rafter. The studs of a wall do not: a plate ends flush with one at a door as well.
pub(crate) fn is_sloping(element: &Element) -> bool {
    !is_level(element) && element.frame.x().truncate().length() > ALONG
}

/// How far the start of a timber went along it, measured in plan at its upper side: that one lies in the surface of the roof,
/// whatever the section, and a roof that is lifted moves nothing in plan. `None` if the timber runs another way now or lies
/// elsewhere beside its old line, so that there is no place on the building to stay at.
fn went_along(was: &Element, is: &Element) -> Option<f64> {
    let along = was.frame.x();
    let plan = along.truncate();
    if along.distance(is.frame.x()) > SAME || plan.length() <= ALONG {
        return None;
    }
    let top = |element: &Element| {
        let height = element.section()?.height();
        Some(element.frame.point_to_world(DVec3::Z * height).truncate())
    };
    let went = top(is)? - top(was)?;
    let aside = went.perp_dot(plan) / plan.length();
    (aside.abs() <= ELSEWHERE).then(|| went.dot(plan) / plan.length_squared())
}

/// Whether an end of a timber is the same ridge, eaves or verge before and after.
fn is_same_end(id: ElementId, end: End, (before, after): (&Roof<'_>, &Roof<'_>)) -> bool {
    let is_level = before.model.element(id).is_some_and(is_level);
    if is_level && before.is_at_verge(id, end) {
        return after.is_at_verge(id, end);
    }
    let (was, is) = (before.stops(id, end), after.stops(id, end));
    if was.at_ridge || is.at_ridge {
        return was.at_ridge && is.at_ridge;
    }
    let is_same = was.cuts == is.cuts && !was.at_timber && !is.at_timber;
    // Rafters begin at the eaves, mostly with a cut there. Up the slope, a line across the timber is the high edge of the roof
    // and a slanting one that of another roof.
    is_same && (end == End::Start || (!is.cuts.is_empty() && !was.is_askew && !is.is_askew))
}

/// What a roof does to an end of one of its timbers.
#[derive(Default)]
pub(crate) struct Stops {
    pub at_ridge: bool,
    /// It ends at the side of another timber, such as a trimmer or a hip rafter.
    pub at_timber: bool,
    /// The plane cuts there. Each stays the same joint as long as the roof makes it for the same reason.
    pub cuts: BTreeSet<JointId>,
    /// One of them does not run square across the timber in plan.
    is_askew: bool,
    /// The same for those that slant to the one side and to the other.
    slants: [bool; 2],
}

impl Stops {
    /// Whether the end lies at a line across the timber, or at a corner as that of a hip rafter. At a valley or a hip it
    /// slants to one side.
    pub fn is_across(&self) -> bool {
        let [one, other] = self.slants;
        one == other
    }
}

/// The timbers with the joints that a roof made for itself.
pub(crate) struct Roof<'a> {
    pub model: &'a Model,
    /// Two rafters that lean against each other.
    paired: BTreeSet<ElementId>,
    trims: Vec<&'a Trim>,
    cuts: Vec<OwnCut>,
}

/// A plane cut of the roof, in the world. The normal points to what goes.
struct OwnCut {
    joint: JointId,
    element: ElementId,
    end: End,
    point: DVec3,
    normal: DVec3,
}

impl<'a> Roof<'a> {
    pub fn new(model: &'a Model, is_own: impl Fn(JointId) -> bool) -> Self {
        let mut roof = Self {
            model,
            paired: BTreeSet::new(),
            trims: Vec::new(),
            cuts: Vec::new(),
        };
        for joint in model.joints().filter(|joint| joint.enabled) {
            if !is_own(joint.id) {
                continue;
            }
            match &joint.params {
                JointParams::RidgeCut(RidgeCut::Pair { first, second, .. }) => {
                    roof.paired.extend([*first, *second]);
                }
                JointParams::Trim(trim) => roof.trims.push(trim),
                JointParams::PlaneCut(p) => roof.cuts.extend(own_cut(model, joint, p)),
                _ => {}
            }
        }
        roof
    }

    pub fn stops(&self, id: ElementId, end: End) -> Stops {
        let mut stops = Stops::default();
        let is_upper = end == End::End;
        stops.at_ridge = is_upper && self.paired.contains(&id);
        let own = |trim: &&&Trim| trim.guest == id && trim.guest_end == end;
        for trim in self.trims.iter().filter(own) {
            stops.at_timber = true;
            stops.at_ridge |= is_upper && self.is_ridge_board(trim.host, trim.host_face);
        }
        let own = |cut: &&OwnCut| cut.element == id && cut.end == end;
        for cut in self.cuts.iter().filter(own) {
            stops.cuts.insert(cut.joint);
            stops.at_ridge |= is_upper && self.is_met(cut);
            let along = self.model.element(id).map(|element| element.frame.x());
            // A level cut has no direction in plan, only what the arithmetic leaves of it.
            let plan = |v: DVec3| {
                let flat = v.truncate();
                if flat.length() > TRUE {
                    flat.normalize()
                } else {
                    DVec2::ZERO
                }
            };
            let across = along.map(|along| plan(along).perp_dot(plan(cut.normal)));
            stops.is_askew |= across.is_none_or(|across| across.abs() > SQUARE);
            let across = across.unwrap_or_default();
            let [left, right] = &mut stops.slants;
            *left |= across > SQUARE;
            *right |= across < -SQUARE;
        }
        stops
    }

    /// The ridge board at which a rafter ends with its head.
    pub fn board_of(&self, id: ElementId) -> Option<ElementId> {
        let mut own = self.trims.iter().filter(|trim| {
            trim.guest == id
                && trim.guest_end == End::End
                && self.is_ridge_board(trim.host, trim.host_face)
        });
        own.next().map(|trim| trim.host)
    }

    /// Whether rafters end with their heads at both sides of a level timber. At a trimmer they do so at one.
    fn is_ridge_board(&self, host: ElementId, face: Face) -> bool {
        let mut trims = self.trims.iter();
        self.model.element(host).is_some_and(is_level)
            && trims.any(|trim| {
                trim.host == host && trim.guest_end == End::End && trim.host_face != face
            })
    }

    /// Whether another rafter ends with its head in the same plumb plane from the other side, as under unequal pitches.
    fn is_met(&self, own: &OwnCut) -> bool {
        own.normal.z.abs() <= TRUE
            && self.cuts.iter().any(|cut| {
                cut.end == End::End
                    && cut.normal.dot(own.normal) < SQUARE - 1.0
                    && (cut.point - own.point).dot(own.normal).abs() <= NEAR
            })
    }

    /// Whether a level timber ends flush with the outer side of a rafter of its roof: that is the one at the verge.
    fn is_at_verge(&self, id: ElementId, end: End) -> bool {
        let Some((element, beam)) = self.model.element(id).and_then(|e| Some((e, Beam::of(e)?)))
        else {
            return false;
        };
        let group = &element.attributes.group;
        if !is_level(element) || group.is_empty() {
            return false;
        }
        let out = element.frame.vector_to_world(Beam::outward(end));
        let tip = element.frame.point_to_world(beam.centre(beam.end_x(end)));
        self.model.elements().any(|(_, other)| {
            if !is_sloping(other) || other.attributes.group != *group {
                return false;
            }
            let Some(rafter) = Beam::of(other) else {
                return false;
            };
            let across = other.frame.y().dot(out);
            let tip = other.frame.point_to_local(tip);
            let outer = if across > 0.0 { rafter.width() } else { 0.0 };
            across.abs() > 1.0 - SAME
                && (tip.y - outer).abs() <= NEAR
                && (-BESIDE..=rafter.size().x + BESIDE).contains(&tip.x)
        })
    }
}

fn own_cut(model: &Model, joint: &Joint, p: &PlaneCut) -> Option<OwnCut> {
    let (_, out) = outward(&joint.params)?;
    let frame = &model.element(p.element)?.frame;
    Some(OwnCut {
        joint: joint.id,
        element: p.element,
        end: end_towards(out)?,
        point: frame.point_to_world(p.point),
        normal: frame.vector_to_world(out),
    })
}

/// Whether a beam rises at another angle now.
fn is_turned(was: &Element, is: &Element) -> bool {
    is.has_free_length() && (was.frame.x().z - is.frame.x().z).abs() > SAME
}
