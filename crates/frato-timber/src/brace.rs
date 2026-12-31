//! Braces ("Kopfbänder"): a short timber across the inner corner where one timber ends at another.
//!
//! [`corners`] finds the corners of two timbers, [`Corner::brace`] gives the timber for one of them
//! with its joints at both ends. A brace is an ordinary element: the joints hold it to its post and its
//! rail, and nothing else knows that it is a brace. [`Model::keep_legs`] therefore tells one by how it lies.

use std::collections::{BTreeMap, BTreeSet};

use frato_geom::{Cut, DVec3, Frame, Shape};

use crate::element::{Element, ElementId, Section};
use crate::error::Result;
use crate::fastener::Bodies;
use crate::geometry::{Beam, Solve, face_plane, host_plane};
use crate::joint::{
    End, Face, Joint, JointId, JointParams, Tenon, TenonDirection, TenonShape, Trim,
};
use crate::model::Model;
use crate::part::{IssueKind, JointIssue};
use crate::place::{Around, gap, gap_along, joint_place};
use crate::solve::{axis_hit, rect_beam, solve};
use crate::spans::Line;
use crate::suggest::{tenon_width, usual_tenon_width};
use crate::tenon::too_deep;

/// An end this far (mm) from the side of the other timber still counts as standing against it.
const TOUCH: f64 = 5.0;
/// Two directions square to each other within this (cosine) are taken as square: 1 mm in a metre.
const SQUARE: f64 = 1e-3;
/// The common width of both timbers must be at least this (mm).
const LEAST_WIDTH: f64 = 1.0;
/// The angle between a brace and the rail, in radians: 10 to 80 degrees.
pub const BRACE_ANGLES: std::ops::RangeInclusive<f64> =
    std::f64::consts::PI / 18.0..=std::f64::consts::PI / 2.25;
/// A brace meets either timber at this angle or a steeper one (sine): 10 degrees.
const FLATTEST: f64 = 0.1736;
/// Wood that stays between two tenons in one timber, in millimetres.
const WOOD_BETWEEN: f64 = 10.0;
/// Shortened tenons have a length in whole steps of this, in millimetres.
const STEP: f64 = 5.0;
/// No tenon is shortened below this, in millimetres. A slanted one needs more, see [`Model::slant`].
const SHORTEST: f64 = 30.0;

/// The tenons at both ends of a brace.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BraceTenon {
    pub length: f64,
    pub thickness: f64,
    pub play: f64,
    pub direction: TenonDirection,
}

/// What a brace looks like.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BraceOptions {
    /// From the inner corner along the post to where the brace ends there.
    pub leg: f64,
    /// Between the brace and the rail, in radians.
    pub angle: f64,
    /// The leg ends at the axis of the brace and not at its outer edge.
    pub to_axis: bool,
    /// Across the plane of post and rail, and in it.
    pub section: (f64, f64),
    /// Without one, the ends are only cut to fit.
    pub tenon: Option<BraceTenon>,
}

/// An inner corner between two timbers of which one ends at the side of the other. The post is the
/// steeper one; of two that are equally steep, the one that ends there.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Corner {
    pub post: ElementId,
    pub rail: ElementId,
    /// The corner itself, in the middle of the width that both have in common.
    pub at: DVec3,
    /// Unit vectors from the corner along the post and along the rail.
    pub down: DVec3,
    pub along: DVec3,
    /// How far the post and the rail go on from the corner.
    pub room: (f64, f64),
    faces: (Face, Face),
}

/// A brace that is not in the model yet.
#[derive(Debug, Clone, PartialEq)]
pub struct Brace {
    pub element: Element,
    /// How much of the post and of the rail it takes, from the corner to its outer edge or to the nose of its tenon.
    pub needs: (f64, f64),
    corner: Corner,
    tenon: Option<BraceTenon>,
}

/// An end of a timber that stands at the side of another one.
struct Stand<'a> {
    guest: ElementId,
    end: End,
    host: ElementId,
    face: Face,
    params: &'a JointParams,
}

impl<'a> Stand<'a> {
    fn of(params: &'a JointParams) -> Option<Self> {
        let (guest, end, host, face) = match params {
            JointParams::Tenon(p) => (p.guest, p.guest_end, p.host, p.host_face),
            JointParams::Trim(p) => (p.guest, p.guest_end, p.host, p.host_face),
            JointParams::Step(p) => (p.guest, p.guest_end, p.host, p.host_face),
            JointParams::Dovetail(p) => (p.guest, p.guest_end, p.host, p.host_face),
            _ => return None,
        };
        Some(Self {
            guest,
            end,
            host,
            face,
            params,
        })
    }

    /// The side of the host in the world: a point on it and the direction out of it.
    fn side(&self, model: &Model) -> Option<(DVec3, DVec3)> {
        let host = rect_beam(model, self.host).ok()?;
        let (point, outward) = face_plane(&host, self.face);
        let outward = host.frame.vector_to_world(outward);
        Some((host.frame.point_to_world(point), outward))
    }

    /// How far that side went, along the direction out of it. `None` if it was turned.
    fn shift(&self, before: &Model, after: &Model) -> Option<(DVec3, f64)> {
        let ((was, normal), (is, now)) = (self.side(before)?, self.side(after)?);
        (normal.distance(now) < 1e-6).then(|| (normal, (is - was).dot(normal)))
    }
}

/// Why a brace does not go into a corner.
#[derive(Debug, Clone, PartialEq)]
pub enum BraceError {
    /// The angle leaves less than 10 degrees at one of its ends.
    TooFlat,
    /// The section is too high for legs so short; the leg would have to be longer than this.
    LegTooShort {
        least: f64,
    },
    /// The post or the rail ends too soon after the corner.
    NoRoom {
        timber: ElementId,
        there: f64,
        needed: f64,
        /// The brace itself has room, but its tenon would come out at the end of the timber.
        by_tenon: bool,
    },
    /// An end of the brace would not lie on this timber as a whole, as wood is cut away there.
    InAir {
        timber: ElementId,
    },
    Other(IssueKind),
}

/// The inner corners between two timbers: none if neither ends at the other, else up to two.
pub fn corners(model: &Model, a: ElementId, b: ElementId) -> Solve<Vec<Corner>> {
    let mut best: Option<(f64, ElementId, End, ElementId, Face)> = None;
    for (guest, host) in [(a, b), (b, a)] {
        if let Some((distance, end, face)) = standing(model, guest, host)?
            && best.is_none_or(|(least, ..)| distance < least - 1e-6)
        {
            best = Some((distance, guest, end, host, face));
        }
    }
    let Some((_, guest, end, host, face)) = best else {
        return Err(IssueKind::DoNotMeet);
    };
    let (g, h) = (rect_beam(model, guest)?, rect_beam(model, host)?);
    let mut found = Vec::new();
    for along_host in [h.frame.x(), -h.frame.x()] {
        found.extend(corner((guest, &g, end), (host, &h, face), along_host)?);
    }
    Ok(found)
}

/// The end of `guest` that stands against a side of `host` or reaches into it, that side, and how far
/// the end is from it.
fn standing(model: &Model, guest: ElementId, host: ElementId) -> Solve<Option<(f64, End, Face)>> {
    let (g, h) = (rect_beam(model, guest)?, rect_beam(model, host)?);
    let mut best: Option<(f64, End, Face)> = None;
    for end in [End::Start, End::End] {
        for (face, depth) in [
            (Face::YMin, h.width()),
            (Face::YMax, h.width()),
            (Face::ZMin, h.height()),
            (Face::ZMax, h.height()),
        ] {
            let plane = host_plane(g.frame, &h, face)?;
            let Ok(reach) = axis_hit(&g, end, &h, face, &plane) else {
                continue;
            };
            // Along the axis of the guest; a leaning one is longer in the host than that is thick.
            let depth = depth / plane.normal().dot(Beam::outward(end)).abs();
            if (-depth..=TOUCH).contains(&reach)
                && best.is_none_or(|(least, ..)| reach.abs() < least - 1e-9)
            {
                best = Some((reach.abs(), end, face));
            }
        }
    }
    Ok(best)
}

/// The corner on the side of the guest that looks along `along_host`. `None` if the host ends there.
fn corner(
    (guest, g, end): (ElementId, &Beam<'_>, End),
    (host, h, face): (ElementId, &Beam<'_>, Face),
    along_host: DVec3,
) -> Solve<Option<Corner>> {
    let away = -g.frame.vector_to_world(Beam::outward(end));
    let across = away.cross(along_host).normalize_or_zero();
    let side = |beam: &Beam<'_>, face: Face| {
        let (point, outward) = face_plane(beam, face);
        (
            beam.frame.point_to_world(point),
            beam.frame.vector_to_world(outward),
        )
    };
    let (on_host, out_of_host) = side(h, face);
    let sides = [Face::YMin, Face::YMax, Face::ZMin, Face::ZMax].map(|face| (face, side(g, face)));
    let (guest_face, (on_guest, out_of_guest)) = sides
        .into_iter()
        .max_by(|(_, a), (_, b)| a.1.dot(along_host).total_cmp(&b.1.dot(along_host)))
        .ok_or(IssueKind::DoNotMeet)?;
    if out_of_host.dot(across).abs() > SQUARE || out_of_guest.dot(across).abs() > SQUARE {
        return Err(IssueKind::Askew);
    }
    let width = |beam: &Beam<'_>| {
        let (y, z) = (beam.frame.y().dot(across), beam.frame.z().dot(across));
        let half = (y.abs() * beam.width() + z.abs() * beam.height()) / 2.0;
        let middle = beam.frame.point_to_world(beam.centre(0.0)).dot(across);
        (middle - half, middle + half)
    };
    let (a, b) = (width(g), width(h));
    let (low, high) = (a.0.max(b.0), a.1.min(b.1));
    if high - low < LEAST_WIDTH {
        return Err(IssueKind::DoNotMeet);
    }
    // Along the side of the host to the side of the guest, then to the middle of the common width.
    let by = (on_guest - on_host).dot(out_of_guest) / along_host.dot(out_of_guest);
    let at = on_host + along_host * by;
    let at = at + across * ((low + high) / 2.0 - at.dot(across));
    let far = |beam: &Beam<'_>, direction: DVec3| {
        let ends = [0.0, beam.length].map(|x| beam.frame.point_to_world(beam.centre(x)));
        let ends = ends.map(|end| (end - at).dot(direction));
        ends.into_iter().fold(f64::MIN, f64::max)
    };
    let (of_guest, of_host) = (far(g, away), far(h, along_host));
    if of_host < LEAST_WIDTH || of_guest < LEAST_WIDTH {
        return Ok(None);
    }
    let guest_is_post = away.z.abs() >= along_host.z.abs() - 1e-9;
    Ok(Some(if guest_is_post {
        Corner {
            post: guest,
            rail: host,
            at,
            down: away,
            along: along_host,
            room: (of_guest, of_host),
            faces: (guest_face, face),
        }
    } else {
        Corner {
            post: host,
            rail: guest,
            at,
            down: along_host,
            along: away,
            room: (of_host, of_guest),
            faces: (face, guest_face),
        }
    }))
}

impl Corner {
    /// The brace for this corner. The triangle of corner, post and rail is solved with the law of
    /// sines; the upper side of the brace looks to the corner.
    pub fn brace(&self, options: &BraceOptions) -> std::result::Result<Brace, BraceError> {
        let opening = self.down.angle_between(self.along);
        let at_rail = options.angle;
        let at_post = std::f64::consts::PI - opening - at_rail;
        let (sin_rail, sin_post) = (at_rail.sin(), at_post.sin());
        if at_rail <= 0.0 || at_post <= 0.0 || sin_rail.min(sin_post) < FLATTEST {
            return Err(BraceError::TooFlat);
        }
        let (width, height) = options.section;
        // What the leg is longer to the outer edge than to the axis.
        let to_edge = height / 2.0 / sin_post;
        let on_post = options.leg - if options.to_axis { 0.0 } else { to_edge };
        // The inner edge must not reach the corner.
        if on_post - to_edge < 1.0 {
            let least = to_edge * if options.to_axis { 1.0 } else { 2.0 };
            return Err(BraceError::LegTooShort { least: least + 1.0 });
        }
        let share = sin_post / sin_rail;
        let edges = (on_post + to_edge, (on_post + to_edge) * share);
        // The nose of a tenon along the brace is square to it, and the outer corner of that is the furthest. No other one goes
        // further along the timber than the brace itself.
        let nose = |axis: f64, angle: f64| {
            let tenon = options
                .tenon
                .filter(|tenon| tenon.direction == TenonDirection::Axis);
            tenon.map_or(0.0, |tenon| {
                let half = usual_tenon_width(height) / 2.0;
                axis + tenon.length * angle.cos() + half * angle.sin()
            })
        };
        let needs = (
            edges.0.max(nose(on_post, at_post)),
            edges.1.max(nose(on_post * share, at_rail)),
        );
        for (timber, there, edge, needed) in [
            (self.post, self.room.0, edges.0, needs.0),
            (self.rail, self.room.1, edges.1, needs.1),
        ] {
            if needed > there + 1e-6 {
                return Err(BraceError::NoRoom {
                    timber,
                    there,
                    needed,
                    by_tenon: edge <= there + 1e-6,
                });
            }
        }
        let foot = self.at + self.down * on_post;
        let head = self.at + self.along * (on_post * share);
        let other = |_| BraceError::Other(IssueKind::Degenerate);
        let x = (head - foot).normalize_or_zero();
        let z = (self.at - foot) - x * x.dot(self.at - foot);
        let y = z.cross(x).normalize_or_zero();
        let turned = Frame::new(foot, x, y).map_err(other)?;
        let origin = turned.point_to_world(DVec3::new(0.0, -width / 2.0, -height / 2.0));
        let frame = Frame::new(origin, x, y).map_err(other)?;
        let section = Section::Rect { width, height };
        let element = Element::beam(frame, section, head.distance(foot))
            .map_err(|_| BraceError::Other(IssueKind::Degenerate))?;
        Ok(Brace {
            element,
            needs,
            corner: *self,
            tenon: options.tenon,
        })
    }
}

/// How many points along each side of the end of a brace are looked at.
const PROBES: u32 = 5;
/// How far the outer ones are inside of its edges, and how far a face may be away from them, in millimetres.
const PROBE_INSET: f64 = 0.5;
/// A leg that would do is looked for in whole steps of this, in millimetres.
const LEG_STEP: f64 = 5.0;
/// At most so many legs are looked at, and so many tried with their joints.
const MOST_LEGS: usize = 2_000;
const MOST_TRIED: usize = 20;

/// How much wood is between two boxes in a timber with these axes. They stand askew in it, so how much is between two corners
/// shows only along the timber and across it.
fn between(axes: [DVec3; 3], a: &Around, b: &Around) -> f64 {
    let along = axes.iter().map(|axis| gap_along(a, b, *axis));
    along.fold(gap(a, b), f64::max)
}

impl Model {
    /// The brace for a corner of this model, if both its ends lie on the post and the rail as these are made.
    pub fn fit_brace(
        &self,
        corner: &Corner,
        options: &BraceOptions,
    ) -> std::result::Result<Brace, BraceError> {
        let brace = corner.brace(options)?;
        self.rests(&Bodies::new(self), &brace)?;
        Ok(brace)
    }

    /// The longest leg, not longer than the one of the options, with which a brace fits into the corner.
    pub fn longest_leg(&self, corner: &Corner, options: &BraceOptions) -> Option<f64> {
        let bodies = Bodies::new(self);
        let mut leg = (options.leg.min(corner.room.0) / LEG_STEP).floor() * LEG_STEP;
        let mut tried = 0;
        for _ in 0..MOST_LEGS {
            match corner.brace(&BraceOptions { leg, ..*options }) {
                Ok(brace) => {
                    if self.rests(&bodies, &brace).is_ok() {
                        if self.clone().add_brace(brace).is_ok() {
                            return Some(leg);
                        }
                        tried += 1;
                    }
                }
                Err(BraceError::NoRoom { .. }) => {}
                Err(_) => return None,
            }
            if tried >= MOST_TRIED {
                return None;
            }
            leg -= LEG_STEP;
        }
        None
    }

    /// Whether there is wood under both ends of the brace. What stands out beside a narrower timber does not count.
    fn rests(&self, bodies: &Bodies<'_>, brace: &Brace) -> std::result::Result<(), BraceError> {
        let Corner {
            post, rail, faces, ..
        } = brace.corner;
        let own = Beam::of(&brace.element).ok_or(BraceError::Other(IssueKind::Degenerate))?;
        for (timber, face) in [(post, faces.0), (rail, faces.1)] {
            let host = rect_beam(self, timber).map_err(BraceError::Other)?;
            let (on_face, outward) = face_plane(&host, face);
            let body = bodies.body(timber);
            let body = (*body).as_ref().map_err(|e| BraceError::Other(e.clone()))?;
            let way = host.frame.vector_to_local(own.frame.x());
            let steep = way.dot(outward);
            if steep.abs() < FLATTEST / 2.0 {
                return Err(BraceError::TooFlat);
            }
            let probe = |k: u32, size: f64| {
                PROBE_INSET + (size - 2.0 * PROBE_INSET) * f64::from(k) / f64::from(PROBES - 1)
            };
            let probes = (0..PROBES * PROBES).map(|k| (k / PROBES, k % PROBES));
            for (j, k) in probes {
                let from = DVec3::new(0.0, probe(j, own.width()), probe(k, own.height()));
                let from = host.frame.point_to_local(own.frame.point_to_world(from));
                let at = from + way * ((on_face - from).dot(outward) / steep);
                let is_beside =
                    |at: f64, size: f64, out: f64| out.abs() < 0.5 && !(0.0..=size).contains(&at);
                if is_beside(at.y, host.width(), outward.y)
                    || is_beside(at.z, host.height(), outward.z)
                {
                    continue;
                }
                let inwards = Line {
                    origin: host.frame.point_to_world(at),
                    direction: host.frame.vector_to_world(-outward),
                };
                let mut wood = body.spans(&inwards).into_iter();
                if !wood.any(|span| span.from <= PROBE_INSET && span.to > PROBE_INSET) {
                    return Err(BraceError::InAir { timber });
                }
            }
        }
        Ok(())
    }

    /// Adds the brace and its joints, or says why it cannot be joined there and adds nothing. A tenon that is too deep for
    /// the lean of the brace gets shorter.
    pub fn add_brace(&mut self, brace: Brace) -> Solve<(ElementId, [JointId; 2])> {
        let mut trial = self.clone();
        let degenerate = |_| IssueKind::Degenerate;
        let id = trial.add_element(brace.element).map_err(degenerate)?;
        let Corner {
            post, rail, faces, ..
        } = brace.corner;
        let ends = [(End::Start, post, faces.0), (End::End, rail, faces.1)];
        let mut joints = [JointId(0); 2];
        for ((guest_end, host, host_face), slot) in ends.into_iter().zip(&mut joints) {
            let params = match brace.tenon {
                Some(tenon) => {
                    let mut tenon = Tenon {
                        guest: id,
                        guest_end,
                        host,
                        host_face,
                        thickness: tenon.thickness,
                        width: 1.0,
                        length: tenon.length,
                        offset_y: 0.0,
                        offset_z: 0.0,
                        play: tenon.play,
                        direction: tenon.direction,
                        shape: TenonShape::Square,
                    };
                    tenon.width = tenon_width(&trial, &tenon)?;
                    let most = too_deep(&trial, &tenon).map(|most| (most / STEP).floor() * STEP);
                    if let Some(most) = most.filter(|most| *most >= SHORTEST) {
                        tenon.length = most;
                    }
                    JointParams::Tenon(tenon)
                }
                None => JointParams::Trim(Trim {
                    guest: id,
                    guest_end,
                    host,
                    host_face,
                }),
            };
            *slot = trial.add_joint(params).map_err(degenerate)?;
        }
        for element in [id, post, rail] {
            let part = trial.part(element).map_err(degenerate)?;
            let own = |issue: &&JointIssue| joints.contains(&issue.joint);
            if let Some(issue) = part.issues.iter().find(own) {
                return Err(issue.kind.clone());
            }
        }
        *self = trial;
        Ok((id, joints))
    }

    /// The brace that is in this corner already: a timber that lies in it and ends at both sides.
    pub fn brace_in(&self, corner: &Corner) -> Option<ElementId> {
        let guest_of = |params: &JointParams, host: ElementId| {
            let stand = Stand::of(params).filter(|stand| stand.host == host);
            stand.map(|stand| stand.guest)
        };
        let at_post: BTreeSet<ElementId> = self
            .joints()
            .filter_map(|joint| guest_of(&joint.params, corner.post))
            .collect();
        let mut both = self
            .joints()
            .filter_map(|joint| guest_of(&joint.params, corner.rail))
            .filter(|guest| at_post.contains(guest));
        both.find(|guest| {
            self.element(*guest).is_some_and(|element| {
                let from = Around::of(element).middle - corner.at;
                from.dot(corner.down) > 0.0 && from.dot(corner.along) > 0.0
            })
        })
    }

    /// Lets braces go along with the corner they lie in, after its rail was moved or got another
    /// section: their legs stay what they were. By the joints alone they would get longer or shorter.
    ///
    /// Such a brace is one of `loose`. It ends at two timbers of which the one, the post, is joined with its
    /// end to the other, and it lies nearer to this corner than to the far end of the post: a strut from
    /// the foot of the post keeps its foot. Gives back which ones went.
    pub fn keep_legs(
        &mut self,
        before: &Self,
        loose: impl Fn(ElementId) -> bool,
    ) -> Result<Vec<ElementId>> {
        let mut stands: BTreeMap<ElementId, Vec<Stand<'_>>> = BTreeMap::new();
        for joint in before.joints().filter(|joint| joint.enabled) {
            if let Some(stand) = Stand::of(&joint.params) {
                stands.entry(stand.guest).or_default().push(stand);
            }
        }
        let mut gone = Vec::new();
        // One that a construction had before and has no more is nobody's, but it is not there either.
        let is_there = |(id, _): &(&ElementId, &Vec<Stand<'_>>)| self.element(**id).is_some();
        for (id, ends) in stands.iter().filter(is_there) {
            if let [a, b] = ends.as_slice()
                && loose(*id)
                && let Some(by) = [(a, b), (b, a)].into_iter().find_map(|(foot, head)| {
                    let post = stands.get(&foot.host)?;
                    let post = post.iter().find(|stand| stand.host == head.host)?;
                    self.corner_shift(before, foot, head, post)
                })
            {
                gone.push((*id, by));
            }
        }
        for (id, by) in &gone {
            self.move_elements(&[*id], *by)?;
        }
        Ok(gone.into_iter().map(|(id, _)| id).collect())
    }

    /// How far the corner went in which a brace lies with its foot at the post and its head at the rail,
    /// where the post stands. `None` if it stayed or opens in another way now, and if the brace is none
    /// of this corner.
    fn corner_shift(
        &self,
        before: &Self,
        foot: &Stand<'_>,
        head: &Stand<'_>,
        post: &Stand<'_>,
    ) -> Option<DVec3> {
        let at = joint_place(before, foot.params)?;
        let beam = rect_beam(before, foot.host).ok()?;
        let up = beam.frame.vector_to_world(Beam::outward(post.end));
        let (on_rail, out_of_rail) = head.side(before)?;
        let leg = (on_rail - at).dot(out_of_rail) / up.dot(out_of_rail);
        let far_end = beam.centre(beam.end_x(post.end) - beam.length * Beam::outward(post.end).x);
        let below = (at - beam.frame.point_to_world(far_end)).dot(up);
        if !(leg > 0.0 && leg <= below) {
            return None;
        }
        // The point that went with both sides, in the plane that is square to them.
        let ((a, by_a), (b, by_b)) = (foot.shift(before, self)?, head.shift(before, self)?);
        let along = a.dot(b);
        let square = 1.0 - along * along;
        let is_corner = square > SQUARE && by_a.hypot(by_b) > 1e-6;
        is_corner
            .then(|| (a * (by_a - along * by_b) + b * (by_b - along * by_a)) / square)
            .filter(|by| by.is_finite())
    }

    /// Those of these tenons that leave less than 10 mm to another one in the same timber, each with that timber and the
    /// other joint. In the timber with the mortise the mortises count and the tenon that this one has itself.
    pub fn crowded_tenons(
        &self,
        ids: &BTreeSet<JointId>,
    ) -> BTreeMap<JointId, (ElementId, JointId)> {
        let tenons = || {
            let joints = self.joints().filter(|joint| joint.enabled);
            joints.filter_map(|joint| match &joint.params {
                JointParams::Tenon(own) => Some((joint, own)),
                _ => None,
            })
        };
        let meant = tenons().filter(|(joint, _)| ids.contains(&joint.id));
        let timbers: BTreeSet<ElementId> =
            meant.flat_map(|(_, own)| [own.host, own.guest]).collect();
        // What each tenon takes in these timbers, and whether that is a mortise.
        let mut taken: BTreeMap<ElementId, Vec<(JointId, bool, Around)>> = BTreeMap::new();
        for (joint, own) in tenons() {
            let is_near = [own.host, own.guest].map(|id| timbers.contains(&id));
            if is_near == [false; 2] {
                continue;
            }
            let whole = self.united(joint);
            let mortise = is_near[0].then(|| whole.mortise(own)).flatten();
            let nose = is_near[1].then(|| whole.nose(own)).flatten();
            for (timber, is_mortise, found) in [(own.host, true, mortise), (own.guest, false, nose)]
            {
                if let Some(around) = found {
                    let there = taken.entry(timber).or_default();
                    there.push((joint.id, is_mortise, around));
                }
            }
        }
        let mut crowded = BTreeMap::new();
        for (timber, there) in &taken {
            let axes = self.axes_of(*timber);
            for (id, is_mortise, own) in there.iter().filter(|(id, ..)| ids.contains(id)) {
                let other = there.iter().find(|(other, is_other, around)| {
                    other != id
                        && (*is_mortise || *is_other)
                        && between(axes, own, around) < WOOD_BETWEEN - 1e-6
                });
                if let Some((other, ..)) = other {
                    crowded.entry(*id).or_insert((*timber, *other));
                }
            }
        }
        crowded
    }

    /// The three axes of a timber in the world.
    fn axes_of(&self, id: ElementId) -> [DVec3; 3] {
        let axes = self.element(id).map(|own| own.frame);
        axes.map_or([DVec3::ZERO; 3], |frame| [frame.x(), frame.y(), frame.z()])
    }

    /// Shortens the tenons in `host` that would run into each other, if one of `new` is among them:
    /// all of these to the same length, so that some wood stays between them.
    pub fn part_tenons(
        &mut self,
        host: ElementId,
        new: &BTreeSet<JointId>,
    ) -> Result<Option<Shortened>> {
        let tenons: Vec<(JointId, Tenon)> = self
            .joints()
            .filter(|joint| joint.enabled)
            .filter_map(|joint| match &joint.params {
                JointParams::Tenon(p) if p.host == host => Some((joint.id, *p)),
                _ => None,
            })
            .collect();
        // The room each of them takes, those in `shorter` at most so long.
        let boxes = |shorter: &BTreeSet<JointId>, longest: f64| {
            let of = |(id, tenon): &(JointId, Tenon)| {
                let is_shorter = shorter.contains(id) && tenon.length > longest;
                let length = if is_shorter { longest } else { tenon.length };
                Some((*id, self.mortise(&Tenon { length, ..*tenon })?))
            };
            tenons.iter().filter_map(of).collect::<Vec<_>>()
        };
        let axes = self.axes_of(host);
        let meeting = |boxes: &[(JointId, Around)], those: &BTreeSet<JointId>| {
            let mut found = BTreeSet::new();
            for (id, own) in boxes.iter().filter(|(id, _)| those.contains(id)) {
                for (other, there) in boxes.iter().filter(|(other, _)| other != id) {
                    if between(axes, own, there) < WOOD_BETWEEN - 1e-6 {
                        found.extend([*id, *other]);
                    }
                }
            }
            found
        };
        let mut joints = meeting(&boxes(&BTreeSet::new(), 0.0), new);
        if joints.is_empty() {
            return Ok(None);
        }
        // A shorter one never gets nearer to another, so the longest that fits is found by halving.
        let (least, longest) = tenons.iter().filter(|(id, _)| joints.contains(id)).fold(
            (SHORTEST, 0.0_f64),
            |(least, longest), (_, tenon)| {
                let least = least.max(self.slant(tenon).unwrap_or(0.0) + STEP);
                (least, longest.max(tenon.length))
            },
        );
        let least = (least / STEP - 1e-6).ceil();
        let (mut low, mut high) = (least, (longest / STEP).floor().max(least));
        let fits = |steps: f64| meeting(&boxes(&joints, steps * STEP), &joints).is_empty();
        let is_apart = fits(low);
        if is_apart {
            while high - low > 0.5 {
                let middle = ((low + high) / 2.0).ceil();
                if fits(middle) {
                    low = middle;
                } else {
                    high = middle - 1.0;
                }
            }
        }
        let length = low * STEP;
        joints.retain(|id| {
            let mut own = tenons.iter().filter(|(other, _)| other == id);
            own.any(|(_, tenon)| tenon.length > length + 1e-9)
        });
        for (id, tenon) in tenons.iter().filter(|(id, _)| joints.contains(id)) {
            let shorter = JointParams::Tenon(Tenon { length, ..*tenon });
            self.replace_joint(*id, shorter)?;
        }
        Ok(Some(Shortened {
            host,
            joints,
            length,
            is_apart,
        }))
    }

    /// How far a tenon on a slanted shoulder is longer on one side than in its middle. One no longer
    /// than this has no wood left on the other side. One with its end along the shoulder is as long everywhere.
    fn slant(&self, tenon: &Tenon) -> Option<f64> {
        if tenon.stands() != TenonDirection::Axis {
            return Some(0.0);
        }
        let (guest, host) = (rect_beam(self, tenon.guest), rect_beam(self, tenon.host));
        let (guest, host) = (guest.ok()?, host.ok()?);
        let n = host_plane(guest.frame, &host, tenon.host_face)
            .ok()?
            .normal();
        let width = self.built_tenon(tenon).width;
        let across = n.y.abs() * tenon.thickness + n.z.abs() * width;
        Some(across / 2.0 / n.x.abs().max(FLATTEST))
    }

    /// The box around a tenon itself, in the world.
    fn nose(&self, tenon: &Tenon) -> Option<Around> {
        let place = self.tenon_place(tenon)?;
        let ends = [0.0, self.built_tenon(tenon).length];
        let corners: Vec<DVec3> = ends
            .into_iter()
            .flat_map(|out| place.corners(out))
            .collect();
        Some(Around::of_corners(
            &self.element(tenon.guest)?.frame,
            &corners,
        ))
    }

    /// The box a tenon needs in its host, in the world.
    fn mortise(&self, tenon: &Tenon) -> Option<Around> {
        let host = self.element(tenon.host)?;
        let joint = Joint {
            id: JointId(0),
            enabled: true,
            params: JointParams::Tenon(*tenon),
            pieces: Vec::new(),
            strained: false,
            drawn_left: None,
            sawn_guests: false,
            bound: None,
        };
        let bodies = Bodies::new(self);
        let found = solve(&bodies, &joint, tenon.host, (0.0, host.length())).ok()?;
        found.cuts.iter().find_map(|cut| match cut {
            Cut::Remove(Shape::Block { frame, size }) => {
                let world = host.frame.compose(frame).ok()?;
                Some(Around::of_block(&world, *size))
            }
            // That of a tenon with round edges, and one with a slanting end.
            Cut::Remove(Shape::Prism {
                frame,
                region,
                height,
            }) => {
                let world = host.frame.compose(frame).ok()?;
                let ends = [0.0, *height];
                let corners = region.outer().iter();
                let corners = corners.flat_map(|at| ends.map(|z| at.extend(z)));
                Some(Around::of_corners(&world, &corners.collect::<Vec<_>>()))
            }
            _ => None,
        })
    }
}

/// Tenons that were shortened because they would have run into each other.
#[derive(Debug, Clone, PartialEq)]
pub struct Shortened {
    pub host: ElementId,
    pub joints: BTreeSet<JointId>,
    /// What they are long now.
    pub length: f64,
    /// False if they still are too near to each other, as short as they are.
    pub is_apart: bool,
}
