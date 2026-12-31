//! Turns one joint into the blank growth and the cuts of one element, in that element's frame.

use std::collections::BTreeMap;

use frato_geom::{Cut, DVec2, DVec3, Frame, Plane, Region, Shape};

use crate::bridle::bridle;
use crate::dovetail::dovetail;
use crate::element::{Element, ElementId, Section};
use crate::fastener::{self, Bodies};
use crate::geometry::{
    Beam, MAX_END_GAP, MEET_TOLERANCE, MIN_COS, OVERSHOOT, Solve, blank_corners, clip_polygon,
    host_plane, line_closest, plane_line, plane_local, rect_corners, reframe, reshape,
    section_frame, wedge,
};
use crate::joint::{
    Birdsmouth, Drilling, End, EndCut, Face, HalfLap, Joint, JointParams, Notch, PlaneCut,
    RidgeCut, Trim,
};
use crate::model::Model;
use crate::part::{CutPlace, IssueKind};
use crate::pieces::United;
use crate::recess::Recess;
use crate::spans::{Line, through_part};
use crate::splice::splice;
use crate::steel;
use crate::step::step;
use crate::tenon::tenon;

/// What one joint does to one element.
#[derive(Debug, Default)]
pub(crate) struct Contribution {
    pub ext_start: f64,
    pub ext_end: f64,
    pub cuts: Vec<Cut>,
    /// The places of those cuts that do not count on from the one before, by their index.
    pub places: BTreeMap<usize, CutPlace>,
    /// Problems that leave the cut in place.
    pub warnings: Vec<IssueKind>,
}

impl Contribution {
    /// The place of the cut with this index.
    pub fn place(&self, index: usize) -> CutPlace {
        let known = self.places.range(..=index).next_back();
        let (from, place) = known.map_or((0, CutPlace::default()), |(at, own)| (*at, *own));
        let on = u32::try_from(index - from).unwrap_or(u32::MAX);
        CutPlace {
            role: place.role.saturating_add(on),
            ..place
        }
    }

    /// The next cut has this place.
    pub fn next_at(&mut self, place: CutPlace) {
        self.places.insert(self.cuts.len(), place);
    }

    /// Here a cut is missing that the joint makes at other times. The next one has the same number as then.
    pub fn leave_out(&mut self) {
        let mut next = self.place(self.cuts.len());
        next.role = next.role.saturating_add(1);
        self.next_at(next);
    }

    pub fn extend(&mut self, end: End, by: f64) {
        match end {
            End::Start => self.ext_start = self.ext_start.max(by),
            End::End => self.ext_end = self.ext_end.max(by),
        }
    }

    /// Lets the blank end square, `beyond` its drawn end: it grows, or what is too long goes.
    pub fn end_at(&mut self, beam: &Beam, end: End, beyond: f64, range: (f64, f64)) -> Solve<()> {
        let u = Beam::outward(end);
        let tip = beam.end_x(end) + u.x * beyond;
        self.extend(end, beyond);
        let last = match end {
            End::Start => range.0,
            End::End => range.1,
        };
        if (last - tip) * u.x > 1e-9 {
            self.cuts.push(Cut::Trim(Plane::new(beam.centre(tip), u)?));
        } else {
            self.leave_out();
        }
        Ok(())
    }

    /// Takes away what lies beyond the shoulder and outside of `sides`, each an outward normal and
    /// a point; what stays between them is the tenon. A side without wood beside it is `None`, so that the others
    /// keep their places. `centre` is the middle of the shoulder.
    pub fn cut_beside(
        &mut self,
        beam: &Beam,
        shoulder: &Plane,
        centre: DVec3,
        sides: &[Option<(DVec3, DVec3)>],
        range: (f64, f64),
    ) -> Solve<()> {
        let radius = beam.farthest(centre, range) + OVERSHOOT;
        for side in sides {
            let Some((normal, point)) = side else {
                self.leave_out();
                continue;
            };
            let side = Plane::new(*point, *normal)?;
            self.cuts
                .push(Cut::Remove(wedge(shoulder, &side, centre, radius)?));
        }
        Ok(())
    }
}

/// `range` is the span of the target's blank along X, with all extensions.
pub(crate) fn solve(
    bodies: &Bodies<'_>,
    joint: &Joint,
    target: ElementId,
    range: (f64, f64),
) -> Solve<Contribution> {
    let model = bodies.model;
    if !joint.pieces.is_empty() {
        return United::of(model, joint)?.solve(joint, model.element(target), target, range);
    }
    match &joint.params {
        JointParams::EndCut(p) => {
            let beam = beam(model, p.element)?;
            if p.element == target {
                end_cut(&beam, p, range)
            } else {
                Ok(Contribution::default())
            }
        }
        JointParams::Trim(p) => trim(model, p, target, range),
        JointParams::Tenon(p) => tenon(model, p, target, range),
        JointParams::HalfLap(p) => half_lap(model, p, target, range),
        JointParams::Birdsmouth(p) => birdsmouth(model, p, target, range),
        JointParams::RidgeCut(RidgeCut::Pair {
            first,
            first_end,
            second,
            second_end,
            gap,
        }) => ridge_pair(
            model,
            (*first, *first_end),
            (*second, *second_end),
            *gap,
            target,
            range,
        ),
        JointParams::RidgeCut(RidgeCut::Plumb { element, end }) => {
            let beam = beam(model, *element)?;
            if *element == target {
                ridge_plumb(&beam, *end, range)
            } else {
                Ok(Contribution::default())
            }
        }
        JointParams::Drilling(_) if joint.waiting(model) => Err(IssueKind::BoreMisses(target)),
        JointParams::Drilling(p) => drilling(bodies, p, target, range),
        JointParams::PlaneCut(p) => plane_cut(model, p, target, range),
        JointParams::Notch(p) => notch(bodies, p, target, joint.sawn_guests),
        JointParams::Recess(p) if p.element == target => {
            let beam = element(model, target)?;
            if joint.waiting(model) || crate::line::waits(joint, p, beam.length()) {
                return Err(IssueKind::RecessMissesPart);
            }
            p.solve(beam, range)
        }
        JointParams::Recess(_) => Ok(Contribution::default()),
        JointParams::Head(p) if p.element == target => p.solve(model, joint.id, range),
        JointParams::Head(_) => Ok(Contribution::default()),
        JointParams::EdgeProfile(p) if p.element == target => {
            p.solve(element(model, target)?, range)
        }
        JointParams::EdgeProfile(_) => Ok(Contribution::default()),
        JointParams::Step(p) => step(model, p, target, range),
        JointParams::Dovetail(p) => dovetail(model, p, target, range),
        JointParams::Splice(p) => splice(model, p, target, range),
        JointParams::Bridle(p) => bridle(model, p, target, range),
        JointParams::Fastener(p) => fastener::contribution(bodies, joint.id, p, target),
        JointParams::Hanger(p) => steel::hanger(bodies, p, target),
        JointParams::Bracket(p) => steel::bracket(bodies, p, target),
    }
}

fn element(model: &Model, id: ElementId) -> Solve<&Element> {
    model.element(id).ok_or(IssueKind::MissingElement(id))
}

pub(crate) fn beam(model: &Model, id: ElementId) -> Solve<Beam<'_>> {
    Beam::of(element(model, id)?).ok_or(IssueKind::NotABeam(id))
}

pub(crate) fn rect_beam(model: &Model, id: ElementId) -> Solve<Beam<'_>> {
    let beam = beam(model, id)?;
    match beam.section {
        Section::Rect { .. } => Ok(beam),
        Section::Round { .. } => Err(IssueKind::UnsupportedSection),
    }
}

fn rotate_z(v: DVec3, angle: f64) -> DVec3 {
    let (s, c) = angle.sin_cos();
    DVec3::new(v.x * c - v.y * s, v.x * s + v.y * c, v.z)
}

fn rotate_y(v: DVec3, angle: f64) -> DVec3 {
    let (s, c) = angle.sin_cos();
    DVec3::new(v.x * c + v.z * s, v.y, -v.x * s + v.z * c)
}

/// Cuts `end` with `plane`, whose normal points to the side that goes. The blank grows until its
/// end face reaches the plane, so that only a wedge is removed; a plane that is square to the
/// beam and met by the end face exactly needs no cut.
pub(crate) fn end_plane_cut(
    beam: &Beam,
    end: End,
    plane: &Plane,
    range: (f64, f64),
) -> Solve<Contribution> {
    let n = plane.normal();
    let along = n.dot(Beam::outward(end));
    if along < MIN_COS {
        return Err(IssueKind::AngleTooSteep);
    }
    let c = n.dot(plane.origin());
    let grow = ((c - beam.support_min(beam.end_x(end), n)) / along).max(0.0);
    if grow > MAX_END_GAP {
        return Err(IssueKind::FarFromEnd);
    }
    if beam.support_max(beam.end_x(end.opposite()), n) >= c - 1e-9 {
        return Err(IssueKind::CutsAwayPart);
    }
    let mut out = Contribution::default();
    out.extend(end, grow);
    let final_x = match end {
        End::Start => range.0,
        End::End => range.1,
    };
    if beam.support_max(final_x, n) > c + 1e-9 {
        out.cuts.push(Cut::Trim(*plane));
    } else {
        out.leave_out();
    }
    Ok(out)
}

/// Square to the plane of an end cut, out of the timber.
pub(crate) fn end_normal(p: &EndCut) -> DVec3 {
    rotate_y(rotate_z(Beam::outward(p.end), p.mitre), p.plumb)
}

fn end_cut(beam: &Beam, p: &EndCut, range: (f64, f64)) -> Solve<Contribution> {
    let n = end_normal(p);
    let x = beam.end_x(p.end);
    let level = beam.support_min(x, n) - p.inset;
    let centre = beam.centre(x);
    let plane = Plane::new(centre + n * (level - n.dot(centre)), n)?;
    end_plane_cut(beam, p.end, &plane, range)
}

/// Where the guest axis meets the host face plane: the distance beyond the guest's end, at most 1000 mm to either side.
pub(crate) fn axis_hit(
    guest: &Beam,
    end: End,
    host: &Beam,
    face: Face,
    plane: &Plane,
) -> Solve<f64> {
    let reach = axis_reach(guest, end, plane)?;
    if reach.abs() > MAX_END_GAP {
        return Err(IssueKind::FarFromEnd);
    }
    lies_on_face(guest, end, host, face, reach)
}

/// The same without a limit, for finding out what a timber runs into.
pub(crate) fn axis_crossing(
    guest: &Beam,
    end: End,
    host: &Beam,
    face: Face,
    plane: &Plane,
) -> Solve<f64> {
    lies_on_face(guest, end, host, face, axis_reach(guest, end, plane)?)
}

fn axis_reach(guest: &Beam, end: End, plane: &Plane) -> Solve<f64> {
    let along = plane.normal().dot(Beam::outward(end));
    if along < MIN_COS {
        return Err(IssueKind::AngleTooSteep);
    }
    let from = guest.centre(guest.end_x(end));
    Ok(plane.normal().dot(plane.origin() - from) / along)
}

/// `reach` again, if the axis goes through the face of the host there and not past it.
fn lies_on_face(guest: &Beam, end: End, host: &Beam, face: Face, reach: f64) -> Solve<f64> {
    let from = guest.centre(guest.end_x(end));
    let hit = host.frame.point_to_local(
        guest
            .frame
            .point_to_world(from + Beam::outward(end) * reach),
    );
    let (first, second) = match face {
        Face::XMin | Face::XMax => ((hit.y, host.width()), (hit.z, host.height())),
        Face::YMin | Face::YMax => ((hit.x, host.length), (hit.z, host.height())),
        Face::ZMin | Face::ZMax => ((hit.x, host.length), (hit.y, host.width())),
    };
    let tol = MEET_TOLERANCE;
    let within = |(value, size): (f64, f64)| value >= -tol && value <= size + tol;
    let inside = within(first) && within(second);
    if inside {
        Ok(reach)
    } else {
        Err(IssueKind::DoNotMeet)
    }
}

fn trim(model: &Model, p: &Trim, target: ElementId, range: (f64, f64)) -> Solve<Contribution> {
    let guest = beam(model, p.guest)?;
    let host = rect_beam(model, p.host)?;
    let plane = host_plane(guest.frame, &host, p.host_face)?;
    axis_hit(&guest, p.guest_end, &host, p.host_face, &plane)?;
    if target == p.guest {
        end_plane_cut(&guest, p.guest_end, &plane, range)
    } else {
        Ok(Contribution::default())
    }
}

/// How far an end that is cut by `plane` reaches beyond the place where its axis meets the plane.
pub(crate) fn shoulder_toe(beam: &Beam, plane: &Plane) -> f64 {
    let n = plane.normal();
    let across = match beam.section {
        Section::Rect { width, height } => (n.y.abs() * width + n.z.abs() * height) / 2.0,
        Section::Round { diameter } => DVec2::new(n.y, n.z).length() * diameter / 2.0,
    };
    across / n.x.abs().max(MIN_COS)
}

fn half_lap(
    model: &Model,
    p: &HalfLap,
    target: ElementId,
    range: (f64, f64),
) -> Solve<Contribution> {
    let a = rect_beam(model, p.first)?;
    let b = rect_beam(model, p.second)?;
    let (da, db) = (a.frame.x(), b.frame.x());
    let cross = da.cross(db);
    if cross.length() < 1e-3 {
        return Err(IssueKind::ParallelAxes);
    }
    let pa = a.frame.point_to_world(a.centre(0.0));
    let pb = b.frame.point_to_world(b.centre(0.0));
    let (t, s) = line_closest(pa, da, pb, db).ok_or(IssueKind::ParallelAxes)?;
    let slack = |other: &Beam| other.width().max(other.height());
    if t < -slack(&b) || t > a.length + slack(&b) || s < -slack(&a) || s > b.length + slack(&a) {
        return Err(IssueKind::DoNotMeet);
    }
    let (qa, qb) = (pa + da * t, pb + db * s);
    let mut n = cross.normalize();
    let above = n.dot(qb - qa);
    if above < -1e-9 || (above <= 1e-9 && p.opposite) {
        n = -n;
    }
    let reach = |beam: &Beam| {
        let (y, z) = (beam.frame.y().dot(n).abs(), beam.frame.z().dot(n).abs());
        (y * beam.width() + z * beam.height()) / 2.0
    };
    let (ca, cb) = (n.dot(qa), n.dot(qb));
    let low = (ca - reach(&a)).max(cb - reach(&b));
    let high = (ca + reach(&a)).min(cb + reach(&b));
    if high - low < 1e-6 {
        return Err(IssueKind::NoOverlap);
    }
    // Where each beam ends if it ends at the other one, and how far along itself.
    let (end_a, end_b) = match p.back_cut {
        Some(back_cut) => (
            flush_end(&a, t, &b, qb, n, back_cut)?,
            flush_end(&b, s, &a, qa, n, back_cut)?,
        ),
        None => (None, None),
    };
    let depth = high - low + p.clearance;
    let ((cut, own), (source, other), split, sign, takes) = if target == p.first {
        let split = high - p.ratio * depth;
        ((a, end_a), (b, end_b), split, 1.0, p.ratio > 0.0)
    } else if target == p.second {
        let split = low + (1.0 - p.ratio) * depth;
        ((b, end_b), (a, end_a), split, -1.0, p.ratio < 1.0)
    } else {
        return Ok(Contribution::default());
    };
    let mut out = match &own {
        Some(own) => {
            let plane = plane_local(cut.frame, own.point, own.normal)?;
            end_plane_cut(&cut, own.end, &plane, range)?
        }
        None => {
            let mut square = Contribution::default();
            square.leave_out();
            square
        }
    };
    if takes {
        let side = p.side_clearance.unwrap_or(p.clearance);
        let reach = reach_of(&source, other.as_ref(), side);
        let room = (p.clearance, side);
        if let Some(tool) = lap_tool(&cut, &source, n, (split, sign), room, reach, range)? {
            out.cuts.push(Cut::Remove(tool));
        }
    }
    Ok(out)
}

/// The end of a beam that stops at the beam it is lapped with, in world coordinates.
struct FlushEnd {
    end: End,
    /// On the far side of the other beam, or before it by the back cut, and out of this one.
    point: DVec3,
    normal: DVec3,
    /// How far this beam reaches along itself: to its longest corner, and past everything if it ends flush.
    x: f64,
}

/// `None` if the beam goes on past the other one by half of its width or more: then it crosses. `x` is where it does, `at` the
/// same place on the axis of the other one and `n` the way in which both lie on each other.
fn flush_end(
    beam: &Beam,
    x: f64,
    other: &Beam,
    at: DVec3,
    n: DVec3,
    back_cut: f64,
) -> Solve<Option<FlushEnd>> {
    let across = other.frame.x().cross(n).normalize();
    let half = (across.dot(other.frame.y()).abs() * other.width()
        + across.dot(other.frame.z()).abs() * other.height())
        / 2.0;
    let slant = across.dot(beam.frame.x());
    if slant.abs() < MIN_COS {
        return Err(IssueKind::AngleTooSteep);
    }
    let past = |end: End| (beam.end_x(end) - x) * Beam::outward(end).x;
    let end = if past(End::Start) < past(End::End) {
        End::Start
    } else {
        End::End
    };
    if past(end) >= 2.0 * half / slant.abs() {
        return Ok(None);
    }
    if back_cut >= 2.0 * half {
        return Err(IssueKind::TooDeep {
            depth: back_cut,
            limit: 2.0 * half,
        });
    }
    let out = Beam::outward(end).x;
    let normal = across * slant.signum() * out;
    let point = at + normal * (half - back_cut);
    let plane = plane_local(beam.frame, point, normal)?;
    let tip = x + out * ((half - back_cut) / slant.abs() + shoulder_toe(beam, &plane));
    Ok(Some(FlushEnd {
        end,
        point,
        normal,
        x: if back_cut > 0.0 {
            tip
        } else {
            out * f64::INFINITY
        },
    }))
}

/// From where to where a beam needs a notch in the other one, along itself.
fn reach_of(beam: &Beam, flush: Option<&FlushEnd>, side: f64) -> (f64, f64) {
    let end = |end: End| match flush {
        Some(flush) if flush.end == end => flush.x,
        _ => beam.end_x(end),
    };
    (end(End::Start) - side, end(End::End) + side)
}

/// The material of `cut` that lies inside `source` and on the side of the split plane where
/// `sign * (n . p - split)` is positive. The tool is `source`'s section, larger by the clearances along `n`
/// and at the sides and clipped, as a prism along its axis from where to where `reach` says.
fn lap_tool(
    cut: &Beam,
    source: &Beam,
    n: DVec3,
    (split, sign): (f64, f64),
    (clearance, side): (f64, f64),
    reach: (f64, f64),
    range: (f64, f64),
) -> Solve<Option<Shape>> {
    let (ny, nz) = (n.dot(source.frame.y()), n.dot(source.frame.z()));
    let base = n.dot(source.frame.origin());
    let level = |p: DVec2| sign * (base + ny * p.x + nz * p.y - split);
    // Of a section that lies askew each side takes its share of both.
    let grown = DVec2::new(ny, nz).map(|to_n| side + (clearance - side) * to_n * to_n);
    let (width, height) = (source.width(), source.height());
    let section =
        rect_corners(width + 2.0 * grown.x, height + 2.0 * grown.y).map(|corner| corner - grown);
    let mut polygon = clip_polygon(&section, level);
    if polygon.len() < 3 {
        return Ok(None);
    }
    let corners: Vec<DVec3> = cut
        .corners(range)
        .iter()
        .map(|c| cut.frame.point_to_world(*c))
        .collect();
    let top = corners
        .iter()
        .map(|c| sign * n.dot(*c))
        .fold(f64::MIN, f64::max);
    let outwards = DVec2::new(sign * ny, sign * nz);
    // What ends level with the face of the cut beam, or beyond it by the clearance, goes past it.
    for p in &mut polygon {
        let above = level(*p) + sign * split - top;
        if (-1e-6..=clearance.max(side) + 1e-6).contains(&above) {
            *p += outwards * OVERSHOOT;
        }
    }
    let along: Vec<f64> = corners
        .iter()
        .map(|c| source.frame.point_to_local(*c).x)
        .collect();
    let low = along.iter().copied().fold(f64::MAX, f64::min) - OVERSHOOT;
    let high = along.iter().copied().fold(f64::MIN, f64::max) + OVERSHOOT;
    let (start, stop) = (low.max(reach.0), high.min(reach.1));
    if stop - start < 1e-9 {
        return Err(IssueKind::NoOverlap);
    }
    let Ok(region) = Region::new(polygon, Vec::new()) else {
        return Ok(None);
    };
    let frame = reframe(source.frame, &section_frame(start)?, cut.frame)?;
    Ok(Some(Shape::prism(frame, region, stop - start)?))
}

/// Where a rafter sits on its purlin, in the frame of the rafter.
pub(crate) struct Seat {
    seat: Plane,
    heel: Plane,
    /// The side of the purlin opposite the heel, where the notch ends at the latest.
    far: Plane,
    /// On the line in which both planes meet, nearest to the rafter's axis.
    pub place: DVec3,
    /// Of the notch, square to the side of the rafter that lies on the purlin.
    pub depth: f64,
    /// From that side of the rafter to the one behind it.
    pub thickness: f64,
}

/// The notch as the purlin gives it, whether the rafter gets there or not.
pub(crate) fn birdsmouth_seat(model: &Model, p: &Birdsmouth) -> Solve<Seat> {
    let rafter = rect_beam(model, p.rafter)?;
    let purlin = rect_beam(model, p.purlin)?;
    let seat = host_plane(rafter.frame, &purlin, p.seat)?;
    let heel = host_plane(rafter.frame, &purlin, p.heel)?;
    let far = host_plane(rafter.frame, &purlin, p.heel.opposite())?;
    let middle = rafter.centre(rafter.length / 2.0);
    let (apex, line, _) = plane_line(&seat, &heel, middle)?;
    let (_, s) =
        line_closest(rafter.centre(0.0), DVec3::X, apex, line).ok_or(IssueKind::ParallelAxes)?;
    let place = apex + line * s;
    let towards = seat.normal() + heel.normal();
    let (w, h) = (rafter.width(), rafter.height());
    let underside = (DVec3::NEG_Z, DVec3::ZERO);
    let others = [
        (DVec3::Z, DVec3::new(0.0, 0.0, h)),
        (DVec3::NEG_Y, DVec3::ZERO),
        (DVec3::Y, DVec3::new(0.0, w, 0.0)),
    ];
    let (normal, point) = others.iter().fold(underside, |best, f| {
        if f.0.dot(towards) > best.0.dot(towards) + 1e-12 {
            *f
        } else {
            best
        }
    });
    Ok(Seat {
        seat,
        heel,
        far,
        place,
        depth: -normal.dot(place - point),
        thickness: normal.abs().dot(DVec3::new(0.0, w, h)),
    })
}

/// The same where the notch reaches the rafter.
pub(crate) fn birdsmouth_in_reach(model: &Model, p: &Birdsmouth) -> Solve<Seat> {
    let (rafter, purlin) = (rect_beam(model, p.rafter)?, rect_beam(model, p.purlin)?);
    let found = birdsmouth_seat(model, p)?;
    let slack = purlin.width().max(purlin.height());
    if found.place.x < -slack || found.place.x > rafter.length + slack {
        return Err(IssueKind::DoNotMeet);
    }
    if found.depth <= 1e-6 {
        return Err(IssueKind::NoContact);
    }
    Ok(found)
}

fn birdsmouth(
    model: &Model,
    p: &Birdsmouth,
    target: ElementId,
    range: (f64, f64),
) -> Solve<Contribution> {
    let rafter = rect_beam(model, p.rafter)?;
    let Seat {
        seat,
        heel,
        far,
        depth,
        ..
    } = birdsmouth_in_reach(model, p)?;
    if target != p.rafter {
        return Ok(Contribution::default());
    }
    let element = (p.rafter, element(model, p.rafter)?);
    let tool = match Recess::up_to_far_side(element, [&seat, &heel, &far], range)? {
        Some(tool) => tool,
        None => {
            let centre = rafter.centre((range.0 + range.1) / 2.0);
            let radius = rafter.farthest(centre, range) + OVERSHOOT;
            wedge(&seat, &heel, centre, radius)?
        }
    };
    let mut out = Contribution::default();
    out.cuts.push(Cut::Remove(tool));
    if let Some(limit) = p.max_depth.filter(|limit| depth > limit + 1e-9) {
        out.warnings
            .push(IssueKind::DepthLimitExceeded { depth, limit });
    }
    Ok(out)
}

/// Where the upper edges of two rafters come nearest to each other, a point on each.
pub(crate) fn ridge_apex(first: (&Beam, End), second: (&Beam, End)) -> (DVec3, DVec3) {
    let ((a, end_a), (b, end_b)) = (first, second);
    let ua = a.frame.vector_to_world(Beam::outward(end_a));
    let ub = b.frame.vector_to_world(Beam::outward(end_b));
    let mut up = ua + ub;
    if up.length() < 1e-9 {
        up = a.frame.z();
    }
    let ea = a.upper_point(end_a, up);
    let eb = b.upper_point(end_b, up);
    match line_closest(ea, a.frame.x(), eb, b.frame.x()) {
        Some((t, s)) => (ea + a.frame.x() * t, eb + b.frame.x() * s),
        None => {
            let middle = (ea + eb) / 2.0;
            (middle, middle)
        }
    }
}

fn ridge_pair(
    model: &Model,
    first: (ElementId, End),
    second: (ElementId, End),
    gap: f64,
    target: ElementId,
    range: (f64, f64),
) -> Solve<Contribution> {
    let a = beam(model, first.0)?;
    let b = beam(model, second.0)?;
    let ua = a.frame.vector_to_world(Beam::outward(first.1));
    let ub = b.frame.vector_to_world(Beam::outward(second.1));
    if (ua - ub).length() < 1e-6 {
        return Err(IssueKind::ParallelAxes);
    }
    let (pa, pb) = ridge_apex((&a, first.1), (&b, second.1));
    if pa.distance(pb) > MEET_TOLERANCE {
        return Err(IssueKind::DoNotMeet);
    }
    let apex = (pa + pb) / 2.0;
    let n = (ua - ub).normalize();
    let plane_a = plane_local(a.frame, apex - n * (gap / 2.0), n)?;
    let plane_b = plane_local(b.frame, apex + n * (gap / 2.0), -n)?;
    let cut_a = end_plane_cut(
        &a,
        first.1,
        &plane_a,
        if target == first.0 {
            range
        } else {
            (0.0, a.length)
        },
    )?;
    let cut_b = end_plane_cut(
        &b,
        second.1,
        &plane_b,
        if target == second.0 {
            range
        } else {
            (0.0, b.length)
        },
    )?;
    if target == first.0 {
        Ok(cut_a)
    } else if target == second.0 {
        Ok(cut_b)
    } else {
        Ok(Contribution::default())
    }
}

fn ridge_plumb(beam: &Beam, end: End, range: (f64, f64)) -> Solve<Contribution> {
    let outward = beam.frame.vector_to_world(Beam::outward(end));
    let level = DVec3::new(outward.x, outward.y, 0.0);
    if level.length() < 1e-6 {
        return Err(IssueKind::AngleTooSteep);
    }
    let n = beam.frame.vector_to_local(level.normalize());
    let x = beam.end_x(end);
    let centre = beam.centre(x);
    let origin = centre + n * (beam.support_min(x, n) - n.dot(centre));
    end_plane_cut(beam, end, &Plane::new(origin, n)?, range)
}

fn drilling(
    bodies: &Bodies<'_>,
    p: &Drilling,
    target: ElementId,
    range: (f64, f64),
) -> Solve<Contribution> {
    let model = bodies.model;
    for id in &p.elements {
        element(model, *id)?;
    }
    let mut out = Contribution::default();
    if !p.elements.contains(&target) {
        return Ok(out);
    }
    if !p.has_wood(bodies) {
        let first = p.anchor.as_ref().map(crate::anchor::Anchor::element);
        return Err(IssueKind::BoreMisses(first.unwrap_or(target)));
    }
    let (origin, direction) = p.place(bodies);
    let element = element(model, target)?;
    let frame = &element.frame;
    let direction = frame.vector_to_local(direction.normalize());
    let origin = frame.point_to_local(origin);
    let span = match p.depth {
        None => (f64::MIN, f64::MAX),
        Some(depth) => (0.0, depth),
    };
    let (low, high) = blank_corners(element, range).iter().fold(
        (DVec3::splat(f64::MAX), DVec3::splat(f64::MIN)),
        |(l, h), c| (l.min(*c), h.max(*c)),
    );
    let misses = IssueKind::BoreMisses(target);
    if !segment_meets_box(origin, direction, span, low, high) {
        return Err(misses);
    }
    let radius = p.diameter / 2.0;
    let (enter, leave) = round_in_box(origin, direction, radius, (low, high)).ok_or(misses)?;
    // A bore that begins at a face is open over its whole mouth: a slanting one has to begin where its whole
    // round is out of the wood, which can be more than the overshoot in front of the point on the face.
    let mut from = enter - OVERSHOOT;
    if p.depth.is_some() && enter < 0.0 {
        // Look at the shaped timber before holes and hardware, including notches.
        let body = bodies.body(target);
        let part = &body.as_ref().as_ref().map_err(Clone::clone)?.part;
        let cuts: Vec<_> = part.cuts.iter().map(|c| c.cut.clone()).collect();
        let wood = through_part(&part.blank, &cuts, &Line { origin, direction });
        // No approach through wood behind the mouth, even along a face or across
        // an internal gap. If only the rim catches, there is no entry to extend to.
        // Rounding three coordinates to hundredths moves the start by at most
        // sqrt(3) * 0.005 mm off the face. Along an axis at 10 degrees to that face
        // it is 0.05 mm, plus numerical noise. The floor stays where it was asked for.
        const AT_ENTRY: f64 = 0.05 + 1e-8;
        if wood.is_empty() || wood.iter().any(|s| s.from < -AT_ENTRY) {
            from = 0.0;
        }
    }
    let tool = (from, span.1.min(leave + OVERSHOOT));
    out.cuts.push(round_tool(origin, direction, tool, radius)?);
    Ok(out)
}

/// Removes a cylinder about the line `origin + t * direction`, `t` in `span`.
pub(crate) fn round_tool(
    origin: DVec3,
    direction: DVec3,
    (from, to): (f64, f64),
    radius: f64,
) -> Solve<Cut> {
    let across = if direction.x.abs() < 0.9 {
        DVec3::X
    } else {
        DVec3::Y
    };
    let x_axis = across.cross(direction).normalize();
    let tool = Frame::new(origin + direction * from, x_axis, direction.cross(x_axis))?;
    Ok(Cut::Remove(Shape::cylinder(tool, radius, to - from)?))
}

/// Does the segment `origin + t * direction`, `t` in `span`, touch the box (with a small margin)?
pub(crate) fn segment_meets_box(
    origin: DVec3,
    direction: DVec3,
    span: (f64, f64),
    low: DVec3,
    high: DVec3,
) -> bool {
    line_in_box(
        origin,
        direction,
        span,
        (low - MEET_TOLERANCE, high + MEET_TOLERANCE),
    )
    .is_some()
}

/// From where to where a round tool about the line can touch the box: past that its whole round is
/// out of the wood. Tools go on a little from there and no further, because long ones cost the
/// kernel accuracy (docs/dependencies.md, "Known faults of SolidCore").
pub(crate) fn round_in_box(
    origin: DVec3,
    direction: DVec3,
    radius: f64,
    (low, high): (DVec3, DVec3),
) -> Option<(f64, f64)> {
    let round = direction.map(|d| radius * (1.0 - d * d).max(0.0).sqrt());
    let all = (f64::MIN, f64::MAX);
    line_in_box(origin, direction, all, (low - round, high + round))
}

/// The part of `span` in which the line `origin + t * direction` is inside the box.
pub(crate) fn line_in_box(
    origin: DVec3,
    direction: DVec3,
    span: (f64, f64),
    (low, high): (DVec3, DVec3),
) -> Option<(f64, f64)> {
    let axes = origin
        .to_array()
        .into_iter()
        .zip(direction.to_array())
        .zip(low.to_array().into_iter().zip(high.to_array()));
    let mut window = span;
    for ((o, d), (lo, hi)) in axes {
        if d.abs() < 1e-12 {
            if o < lo || o > hi {
                return None;
            }
        } else {
            let (t0, t1) = ((lo - o) / d, (hi - o) / d);
            window = (window.0.max(t0.min(t1)), window.1.min(t0.max(t1)));
        }
    }
    (window.0 <= window.1).then_some(window)
}

fn plane_cut(
    model: &Model,
    p: &PlaneCut,
    target: ElementId,
    range: (f64, f64),
) -> Solve<Contribution> {
    let element = element(model, p.element)?;
    if p.element != target {
        return Ok(Contribution::default());
    }
    let mut n = p.normal.normalize();
    if n.dot(p.keep - p.point) > 0.0 {
        n = -n;
    }
    let level = n.dot(p.point);
    let spans = blank_corners(element, range).into_iter().map(|c| n.dot(c));
    let (low, high) = spans.fold((f64::MAX, f64::MIN), |(l, h), s| (l.min(s), h.max(s)));
    if low >= level - 1e-9 {
        return Err(IssueKind::CutsAwayPart);
    }
    if high <= level + 1e-9 {
        return Err(IssueKind::PlaneMissesPart);
    }
    let mut out = Contribution::default();
    out.cuts.push(Cut::Trim(Plane::new(p.point, n)?));
    Ok(out)
}

/// The shape of an element's blank in its own frame, larger by `clearance`.
fn blank_shape(element: &Element, clearance: f64) -> Solve<Shape> {
    let c = clearance;
    Ok(match &element.kind {
        crate::element::Kind::Beam { section, length } => match *section {
            Section::Rect { width, height } => Shape::block(
                Frame::new(DVec3::splat(-c), DVec3::X, DVec3::Y)?,
                DVec3::new(length + 2.0 * c, width + 2.0 * c, height + 2.0 * c),
            )?,
            Section::Round { diameter } => {
                let r = diameter / 2.0;
                Shape::cylinder(
                    Frame::new(DVec3::new(-c, r, r), DVec3::Y, DVec3::Z)?,
                    r + c,
                    length + 2.0 * c,
                )?
            }
        },
        crate::element::Kind::Panel { outline, thickness } => Shape::prism(
            Frame::new(DVec3::new(0.0, 0.0, -c), DVec3::X, DVec3::Y)?,
            outline.clone(),
            thickness + 2.0 * c,
        )?,
        crate::element::Kind::Body(body) => Shape::Body {
            frame: Frame::WORLD,
            brep: body.brep.clone(),
        },
    })
}

fn world_box(element: &Element) -> (DVec3, DVec3) {
    let length = match &element.kind {
        crate::element::Kind::Beam { length, .. } => *length,
        crate::element::Kind::Panel { .. } | crate::element::Kind::Body(_) => 0.0,
    };
    blank_corners(element, (0.0, length)).into_iter().fold(
        (DVec3::splat(f64::MAX), DVec3::splat(f64::MIN)),
        |(l, h), c| {
            let w = element.frame.point_to_world(c);
            (l.min(w), h.max(w))
        },
    )
}

/// The longest edge, not the axis: an oblique cut can leave wood beyond both
/// the centre of the cut and the drawn blank. End cuts never depend on notches.
pub(crate) fn sawn_guest(bodies: &Bodies<'_>, id: ElementId, guest: &Element) -> Option<Element> {
    let section = guest.section()?;
    let body = bodies.outside().body(id);
    let part = &body.as_ref().as_ref().ok()?.part;
    let wood = crate::Finished::of(part, &guest.frame, &guest.frame)?;
    let (a, b) = wood.reach(DVec3::X);
    if a.abs().max((b - guest.length()).abs()) < 1e-6 {
        return Some(guest.clone());
    }
    let frame = &guest.frame;
    let new = Frame::new(frame.point_to_world(DVec3::X * a), frame.x(), frame.y()).ok()?;
    Element::beam(new, section, b - a).ok()
}

fn notch(bodies: &Bodies<'_>, p: &Notch, target: ElementId, sawn: bool) -> Solve<Contribution> {
    let model = bodies.model;
    for id in p.hosts.iter().chain(&p.guests) {
        element(model, *id)?;
    }
    if !p.hosts.contains(&target) {
        return Ok(Contribution::default());
    }
    let host = element(model, target)?;
    let (host_low, host_high) = world_box(host);
    let reach = DVec3::splat(p.clearance + 1e-6);
    let mut out = Contribution::default();
    for id in p.guests.iter().filter(|g| **g != target) {
        let guest = element(model, *id)?;
        let cut = if sawn {
            sawn_guest(bodies, *id, guest)
        } else {
            None
        };
        let guest = cut.as_ref().unwrap_or(guest);
        let (low, high) = world_box(guest);
        if !(low - reach).cmple(host_high).all() || !host_low.cmple(high + reach).all() {
            continue;
        }
        if let crate::element::Kind::Body(body) = &guest.kind {
            if !body.is_solid() {
                return Err(IssueKind::NoSolid(*id));
            }
            if p.clearance > 0.0 {
                return Err(IssueKind::NoClearance(*id));
            }
        }
        let tool = reshape(&guest.frame, blank_shape(guest, p.clearance)?, &host.frame)?;
        out.next_at(CutPlace {
            partner: Some(*id),
            role: 0,
        });
        out.cuts.push(Cut::Remove(tool));
    }
    if out.cuts.is_empty() {
        return Err(IssueKind::DoNotMeet);
    }
    Ok(out)
}
