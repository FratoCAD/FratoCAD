//! Turns the finished timbers and their cuts into members and joints.

use frato_geom::{Convex, DVec2, DVec3, POINT_TOLERANCE, Plane};

use crate::error::{Note, Result};
use crate::framing::{Connection, CutReason, End, Face, Framing, Member, Role, TrimmerEnd, What};
use crate::rules::Section;
use crate::spread::eaves_direction;
use crate::stick::{Link, Stick, StickCut, boxes_meet, polygon_area};
use crate::timbers::{Builder, LEAST_NOTCH};

/// A joint may ask for this much more length than the shortest blank has.
const REACH: f64 = 0.5;
/// The joints of the timber model refuse planes flatter to the axis than this (cosine).
const MIN_COS: f64 = 0.1;

pub(crate) fn finish(mut builder: Builder) -> Result<Framing> {
    let shortest = builder.rules.shortest;
    let mut ranges: Vec<Option<(f64, f64)>> = builder.sticks.iter().map(Stick::range).collect();
    let mut count = 0;
    for rafter in &builder.rafters {
        if let Some(range) = ranges.get_mut(rafter.stick) {
            let stick = builder.stick(rafter.stick)?;
            if range.is_none() || stick.middle_length() < shortest {
                count += 1;
                *range = None;
            }
        }
    }
    count += builder.short;
    for stick in builder.left_out.iter().chain(&builder.gone) {
        if let Some(range) = ranges.get_mut(*stick) {
            *range = None;
        }
    }
    if count > 0 {
        let limit = shortest;
        builder.notes.push(Note::ShortRafters { count, limit });
    }
    let sites = builder.finish_stations(&mut ranges);
    let mut next = 0..;
    let numbers = ranges.iter().map(|range| range.and_then(|_| next.next()));
    let numbers: Vec<Option<usize>> = numbers.collect();
    let mut framing = Framing {
        tie_level: builder.tie_level,
        tie_sites: sites,
        ..Framing::default()
    };
    for (stick, range) in builder.sticks.iter().zip(&ranges) {
        if let Some((from, to)) = range {
            framing.members.push(Member {
                key: stick.key,
                role: stick.role,
                frame: stick.frame.moved(stick.frame.x() * *from)?,
                section: stick.section,
                length: to - from,
                surface: stick.surfaces.0,
                other_surface: stick.surfaces.1,
            });
        }
    }
    let joints = Joints {
        builder: &builder,
        ranges,
        numbers,
    };
    let mut out = Vec::new();
    joints.laps(&mut out)?;
    for index in 0..builder.sticks.len() {
        joints.cuts(index, &mut out, &mut framing.trimmer_ends)?;
    }
    let (off_purlin, deep) = joints.birdsmouths(&mut out)?;
    joints.notches(&mut out)?;
    let hits = joints.ties_hit_purlin();
    framing.connections = out;
    framing.notes = builder.notes;
    if off_purlin {
        framing.notes.push(Note::RafterOffPurlin);
    }
    if deep > 0 {
        framing.notes.push(Note::DeepNotch { count: deep });
    }
    if hits {
        framing.notes.push(Note::CollarHitsPurlin);
    }
    Ok(framing)
}

struct Joints<'a> {
    builder: &'a Builder<'a>,
    /// The shortest blank of every stick; none for those left out.
    ranges: Vec<Option<(f64, f64)>>,
    numbers: Vec<Option<usize>>,
}

/// A stick that became a member.
#[derive(Clone, Copy)]
struct Used<'a> {
    stick: &'a Stick,
    range: (f64, f64),
    number: usize,
}

impl Used<'_> {
    /// A notch removes only the plates themselves. At a blunt corner the hip can be
    /// steeper than usual and leave a spur below both plates, in their support.
    fn hip_foot(&self, purlins: &[Self]) -> Result<Option<Connection>> {
        let (first, Some(second)) = self.stick.surfaces else {
            return Ok(None);
        };
        let plate = |surface| {
            purlins
                .iter()
                .find(|p| p.stick.role == Role::WallPlate && p.stick.surfaces.0 == surface)
        };
        let (Some(a), Some(b)) = (plate(first), plate(second)) else {
            return Ok(None);
        };
        // The two outer lower edges must actually end together.
        let ends =
            |p: &Self| [p.range.0, p.range.1].map(|x| p.stick.frame.point_to_world(DVec3::X * x));
        let Some(corner) = ends(a)
            .into_iter()
            .find(|p| ends(b).iter().any(|q| p.distance(*q) < POINT_TOLERANCE))
        else {
            return Ok(None);
        };
        let (from, to) = self.range;
        let frame = self.stick.frame;
        let point = frame.point_to_local(corner) - DVec3::X * from;
        let side = |n| Plane::new(point, frame.vector_to_local(n));
        let sides = [
            side(a.stick.frame.y())?,
            side(b.stick.frame.y())?,
            side(DVec3::NEG_Z)?,
        ];
        let Section { width, height } = self.stick.section;
        let mut wood = Convex::block(DVec3::ZERO, DVec3::new(to - from, width, height));
        for plane in &sides {
            wood = wood.and_then(|body| body.in_front(plane));
        }
        for cut in &self.stick.cuts {
            let Some(body) = wood else { return Ok(None) };
            let (normal, offset) = self.stick.local(&cut.plane);
            let origin = normal * (offset - from * normal.x);
            wood = body.behind(&Plane::new(origin, normal)?);
        }
        Ok(wood.map(|_| Connection::HipFoot {
            member: self.number,
            sides,
        }))
    }

    fn meets(&self, other: &Self) -> bool {
        boxes_meet((self.stick, self.range), (other.stick, other.range))
    }

    /// True if the plane alone ends the blank, so that a linked joint need not make it longer, and
    /// leaves the other end whole.
    fn ends_with(&self, cut: &StickCut) -> bool {
        let (normal, value) = self.stick.local(&cut.plane);
        let (x, other, out) = match cut.end {
            End::Start => (self.range.0, self.range.1, -1.0),
            End::End => (self.range.1, self.range.0, 1.0),
        };
        let along = normal.x * out;
        let Section { width, height } = self.stick.section;
        let corners = [(0.0, 0.0), (width, 0.0), (width, height), (0.0, height)];
        let places = |x: f64| corners.map(|(y, z)| normal.dot(DVec3::new(x, y, z)));
        let least = places(x).into_iter().fold(f64::MAX, f64::min);
        let furthest = places(other).into_iter().fold(f64::MIN, f64::max);
        along >= MIN_COS && value - least <= REACH * along && furthest < value - 1e-3
    }

    /// The plane of a cut, given by its point nearest the end of the axis.
    fn near_end(&self, cut: &StickCut) -> Result<Plane> {
        let x = match cut.end {
            End::Start => self.range.0,
            End::End => self.range.1,
        };
        let Section { width, height } = self.stick.section;
        let local = DVec3::new(x, width / 2.0, height / 2.0);
        let end = self.stick.frame.point_to_world(local);
        let normal = cut.plane.normal();
        let off = cut.plane.signed_distance(end);
        Ok(Plane::new(end - normal * off, normal)?)
    }
}

impl<'a> Joints<'a> {
    fn used(&self, stick: usize) -> Option<Used<'a>> {
        Some(Used {
            stick: self.builder.sticks.get(stick)?,
            range: (*self.ranges.get(stick)?)?,
            number: (*self.numbers.get(stick)?)?,
        })
    }

    fn laps(&self, out: &mut Vec<Connection>) -> Result<()> {
        for (first, second) in &self.builder.laps {
            let used = |purlin: usize| self.used(self.builder.purlins.get(purlin)?.stick);
            if let (Some(first), Some(second)) = (used(*first), used(*second))
                && first.meets(&second)
            {
                out.push(Connection::Lap {
                    first: first.number,
                    second: second.number,
                });
            }
        }
        Ok(())
    }

    /// Keep a contact even if its plane takes nothing off the blank. Only the
    /// opening planes count: an eave, verge or edge of a cheek is not a joint.
    fn trimmer_end(&self, guest: Used<'_>, cut: &StickCut) -> Option<TrimmerEnd> {
        if cut.reason != CutReason::Opening || !guest.ends_with(cut) {
            return None;
        }
        let timber = guest.stick;
        let header = timber.role == Role::Header;
        if timber.role == Role::DormerRafter && !matches!(cut.link, Link::Side { .. }) {
            return None;
        }
        let n = cut.plane.normal();
        let axis = timber.frame.x();
        let centre = timber.frame.point_to_world(DVec3::new(
            0.0,
            timber.section.width / 2.0,
            timber.section.height / 2.0,
        ));
        let hit = centre - axis * (cut.plane.signed_distance(centre) / axis.dot(n));
        let rafter = |role| {
            matches!(
                role,
                Role::Rafter | Role::HipJack | Role::ValleyJack | Role::CrippleJack
            )
        };
        if !(header
            || rafter(timber.role)
            || matches!(timber.role, Role::SideRafter | Role::DormerRafter))
        {
            return None;
        }
        self.builder
            .sticks
            .iter()
            .enumerate()
            .find_map(|(i, other)| {
                let carries = if header {
                    rafter(other.role)
                } else {
                    other.role == Role::Header
                };
                if !carries || other.surfaces.0 != timber.surfaces.0 {
                    return None;
                }
                let host = self.used(i)?;
                let What::Opening(gap, _) = (if header {
                    timber.key.what
                } else {
                    other.key.what
                }) else {
                    return None;
                };
                let p = other.frame.point_to_local(hit);
                let dot = n.dot(other.frame.y());
                let (face, y) = if dot > 0.0 {
                    (Face::YMin, 0.0)
                } else {
                    (Face::YMax, other.section.width)
                };
                // A plumb cut can meet a low header even when its centre
                // misses. Keep the end so a breakout can be reported.
                let on_face = |v: DVec3| {
                    (v - axis * (n.dot(v) / axis.dot(n)))
                        .dot(other.frame.z())
                        .abs()
                };
                let reach = (on_face(timber.frame.y()) * timber.section.width
                    + on_face(timber.frame.z()) * timber.section.height)
                    / 2.0;
                if dot.abs() < 1.0 - 1e-9
                    || (p.y - y).abs() > 1e-5
                    || p.x < host.range.0 - 1e-5
                    || p.x > host.range.1 + 1e-5
                    || p.z + reach <= 1e-5
                    || p.z - reach >= other.section.height - 1e-5
                {
                    return None;
                }
                Some(TrimmerEnd {
                    guest: guest.number,
                    end: cut.end,
                    host: host.number,
                    face,
                    gap,
                })
            })
    }

    /// The cuts of one timber that take something off its blank.
    fn cuts(
        &self,
        index: usize,
        out: &mut Vec<Connection>,
        ends: &mut Vec<TrimmerEnd>,
    ) -> Result<()> {
        let Some(own) = self.used(index) else {
            return Ok(());
        };
        let corners = own.stick.box_corners(own.range);
        for cut in &own.stick.cuts {
            if let Some(site) = self.trimmer_end(own, cut)
                && !ends
                    .iter()
                    .rev()
                    .take_while(|e| e.guest == site.guest)
                    .any(|e| e.end == site.end)
            {
                ends.push(site);
            }
            if !corners.iter().any(|c| cut.plane.signed_distance(*c) > 1e-3) {
                continue;
            }
            match cut.link {
                Link::Side { host, face } => {
                    if let Some(host) = self.used(host)
                        && Self::trims(&own, cut, &host, face)
                    {
                        out.push(Connection::Trim {
                            guest: own.number,
                            guest_end: cut.end,
                            host: host.number,
                            host_face: face,
                        });
                        continue;
                    }
                }
                Link::Pair { other } => {
                    if let Some(second) = self.used(other)
                        && Self::leans(&own, cut, &second)
                    {
                        if index < other {
                            out.push(Connection::RidgePair {
                                first: own.number,
                                first_end: End::End,
                                second: second.number,
                                second_end: End::End,
                            });
                        }
                        continue;
                    }
                }
                Link::None => {}
            }
            out.push(Connection::PlaneCut {
                member: own.number,
                plane: own.near_end(cut)?,
                reason: cut.reason,
            });
        }
        Ok(())
    }

    /// True if the timber model can link this end to a side of the host: the axis has to meet it.
    fn trims(own: &Used, cut: &StickCut, host: &Used, face: Face) -> bool {
        if !own.ends_with(cut) {
            return false;
        }
        let (normal, value) = own.stick.local(&cut.plane);
        let Section { width, height } = own.stick.section;
        let axis = DVec3::new(0.0, width / 2.0, height / 2.0);
        let hit = axis + DVec3::X * ((value - normal.dot(axis)) / normal.x);
        let hit = own.stick.frame.point_to_world(hit);
        let hit = host.stick.frame.point_to_local(hit);
        let (across, limit) = match face {
            Face::YMin | Face::YMax => (hit.z, host.stick.section.height),
            Face::ZMin | Face::ZMax => (hit.y, host.stick.section.width),
        };
        (host.range.0..=host.range.1).contains(&hit.x) && (0.0..=limit).contains(&across)
    }

    /// True if two rafters can be joined as a pair without growing.
    fn leans(own: &Used, cut: &StickCut, other: &Used) -> bool {
        let mut cuts = other.stick.cuts.iter();
        let facing = cuts.find(|cut| matches!(cut.link, Link::Pair { .. }));
        facing.is_some_and(|facing| own.ends_with(cut) && other.ends_with(facing))
    }

    /// Every rafter on every purlin it lies on; a purlin of another surface in its way is notched into
    /// it. Returns true if one passes over its purlin.
    fn birdsmouths(&self, out: &mut Vec<Connection>) -> Result<(bool, usize)> {
        let mut off_purlin = false;
        let mut deep = 0;
        let span = |plan: &[DVec2], dir: DVec2| {
            plan.iter().fold((f64::MAX, f64::MIN), |(l, h), p| {
                (l.min(dir.dot(*p)), h.max(dir.dot(*p)))
            })
        };
        let common = |a: (f64, f64), b: (f64, f64)| a.1.min(b.1) - a.0.max(b.0) > 1.0;
        let purlins = self.builder.purlins.iter().enumerate();
        let purlins: Vec<_> = purlins
            .filter_map(|(index, purlin)| Some((index, purlin, self.used(purlin.stick)?)))
            .map(|(index, purlin, used)| (index, purlin, used, used.stick.plan()))
            .collect();
        for rafter in &self.builder.rafters {
            let Some(own) = self.used(rafter.stick) else {
                continue;
            };
            let surface = self.builder.surface(rafter.surface)?;
            let (eaves, up) = (eaves_direction(surface), surface.uphill);
            let plan = own.stick.plan();
            let (width, length) = (span(&plan.outline, eaves), span(&plan.outline, up));
            let thick = self.builder.rules.rafter.height;
            // How far a top at this height and place goes into the rafter, square to it.
            let depth = |place: DVec2, top: f64| {
                thick - (surface.height_at(place) - top) * surface.pitch.cos()
            };
            let (mut seats, mut guests) = (Vec::new(), Vec::new());
            for (index, purlin, used, under) in &purlins {
                let Some(place) = plan.shared(under) else {
                    continue;
                };
                let mut carries = purlin.carries.iter();
                let carries = carries.find(|carries| {
                    carries.surface == rafter.surface
                        && common(width, span(&under.outline, eaves))
                        && common(length, (carries.at, carries.at + carries.width))
                });
                if let Some(carries) = carries {
                    let depth = depth(up * carries.at, purlin.top);
                    if depth > LEAST_NOTCH && rests(own.stick, up, carries.at, purlin.top)? {
                        out.push(Connection::Birdsmouth {
                            rafter: own.number,
                            purlin: used.number,
                            seat: Face::ZMax,
                            heel: carries.heel,
                            depth,
                        });
                        seats.push(*index);
                    } else {
                        // A corner that just reaches over it does not count, and what begins at a header
                        // over the purlin hangs in that.
                        let across = self.builder.rules.rafter.width * carries.width;
                        off_purlin |= !rafter.is_piece() && polygon_area(&place) > across / 2.0;
                    }
                } else if own.meets(used) && own.stick.overlaps(used.stick) {
                    let middle = place.iter().sum::<DVec2>() / place.len() as f64;
                    guests.push((*index, used.number, depth(middle, purlin.top)));
                }
            }
            // The end of a lapped purlin lies in the seat on the other one.
            let lapped = |a: usize, b: &usize| self.builder.laps.contains(&(a.min(*b), a.max(*b)));
            guests.retain(|(index, ..)| !seats.iter().any(|seat| lapped(*index, seat)));
            deep += usize::from(guests.iter().any(|(_, _, depth)| *depth > thick / 2.0));
            if !guests.is_empty() {
                let guests = guests.into_iter().map(|(_, number, _)| number).collect();
                let host = own.number;
                out.push(Connection::Notch { host, guests });
            }
        }
        Ok((off_purlin, deep))
    }

    /// Hip and valley rafters over the purlins they cross, and what lies around an opening.
    fn notches(&self, out: &mut Vec<Connection>) -> Result<()> {
        let purlins = self.builder.purlins.iter();
        let purlins: Vec<Used> = purlins.filter_map(|p| self.used(p.stick)).collect();
        let hips = self.builder.hips.iter().map(|hip| hip.stick);
        let hosts = hips.chain(self.builder.around_openings.iter().copied());
        for host in hosts.filter_map(|stick| self.used(stick)) {
            let meets = |purlin: &&Used| host.meets(purlin) && host.stick.overlaps(purlin.stick);
            let guests: Vec<_> = purlins.iter().filter(meets).map(|p| p.number).collect();
            if !guests.is_empty() {
                out.push(Connection::Notch {
                    host: host.number,
                    guests,
                });
            }
            if host.stick.role == Role::HipRafter
                && let Some(foot) = host.hip_foot(&purlins)?
            {
                out.push(foot);
            }
        }
        Ok(())
    }

    fn ties_hit_purlin(&self) -> bool {
        let mut ties = self.builder.ties.iter().filter_map(|tie| self.used(*tie));
        ties.any(|tie| {
            let purlins = self.builder.purlins.iter();
            let mut purlins = purlins.filter_map(|p| self.used(p.stick));
            purlins.any(|purlin| tie.meets(&purlin))
        })
    }
}

/// True if a rafter, cut as it is, has wood over a purlin below its top: with a square end over a
/// wall without an overhang it may start behind the seat.
fn rests(rafter: &Stick, up: DVec2, heel: f64, top: f64) -> Result<bool> {
    let mut wedge = rafter.clone();
    for (origin, normal) in [
        (DVec3::Z * top, DVec3::Z),
        ((up * heel).extend(top), (-up).extend(0.0)),
    ] {
        wedge.cuts.push(StickCut {
            plane: Plane::new(origin, normal)?,
            end: End::Start,
            link: Link::None,
            reason: CutReason::Eaves,
        });
    }
    Ok(wedge.range().is_some())
}
