//! A tenon on the end of a beam and its mortise in the side of another.
//!
//! The shoulder is the side of the host. The tenon goes on along the guest, or it stands square on the
//! shoulder. Then the mortise is a plain box square to the host, however the guest leans; but the wood of
//! a leaning guest goes sideways with every millimetre into the host. The tenon stands in the middle of the strip that
//! has wood over its whole length: with the section `h` high at the angle `a`, that is
//! `h / sin a - length / tan a` wide. One that was given wider than its guest has wood for is made as wide as that and
//! says so; the joint keeps what was given.
//!
//! The third one goes along the guest too, but ends parallel to the shoulder, and its toe, the side to which the guest
//! runs on along the host, is cut off square to it. In the plane in which the guest leans it is a trapezium, and its
//! mortise is equally deep everywhere. See `docs/specs/commands.md`.

use std::f64::consts::FRAC_PI_2;

use frato_geom::{Cut, DVec2, DVec3, Frame, Plane, Region, Shape};

use crate::element::{ElementId, Section};
use crate::geometry::{Beam, OVERSHOOT, Solve, host_plane, reframe, reshape};
use crate::in_the_open::{Edge, Edges};
use crate::joint::{Tenon, TenonDirection, TenonShape};
use crate::model::Model;
use crate::part::{IssueKind, at_most};
use crate::solve::{Contribution, axis_hit, beam, rect_beam, shoulder_toe};

/// A tenon that is narrower than wanted by less is not worth a word, in millimetres.
const TOLD: f64 = 0.1;
/// A guest leans towards one of its sides if the shoulder is square to the other within this (cosine):
/// 1 mm in a metre.
const SQUARE: f64 = 1e-3;
/// A shoulder this near to square (cosine of its angle to the end of the guest) is square.
const UPRIGHT: f64 = 1.0 - 1e-12;
/// The same for a guest that does not lean, for whoever speaks of its tenon.
const LEANS: f64 = 1.0 - 1e-6;
/// So much has to stay of the end of a tenon whose heel comes in over its depth, in millimetres.
const LEAST_END: f64 = 10.0;
/// A flat piece between two round edges that is narrower is none, in millimetres.
const SLIVER: f64 = 1e-3;

/// A round edge goes in straight strokes that miss it by no more than this, in millimetres.
pub const TENON_STROKE: f64 = 0.05;

/// How a tenon stands, in the frame of its guest. The directions are unit vectors.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TenonPlace {
    /// In the middle of the tenon, on the shoulder or, if it is set aside from the axis of a leaning guest,
    /// as far along the guest as the axis meets the shoulder.
    pub foot: DVec3,
    /// Out of the guest, along the length of the tenon.
    pub way: DVec3,
    /// Along its thickness, to the same side as the guest's Y.
    pub across: DVec3,
    /// Along its width, to the same side as the guest's Z.
    pub along: DVec3,
    /// Square to the shoulder, into the host.
    pub shoulder: DVec3,
    /// How large it is at its foot, along `across` and `along`.
    pub size: DVec2,
    /// Where its heel comes in over the length of the tenon: the way to its toe, as long as that is for one millimetre.
    /// Zero for a tenon that is equally large everywhere.
    pub heel: DVec3,
}

/// The parts of the joint that both timbers need.
struct Seat<'a> {
    guest: Beam<'a>,
    host: Beam<'a>,
    shoulder: Plane,
    /// How far the axis of the guest goes on from its end to the shoulder.
    reach: f64,
    /// Where it meets the shoulder.
    hit: DVec3,
    /// Out of the end of the guest.
    outward: DVec3,
}

impl<'a> Seat<'a> {
    fn of(model: &'a Model, p: &Tenon) -> Solve<Self> {
        let guest = beam(model, p.guest)?;
        let host = rect_beam(model, p.host)?;
        let shoulder = host_plane(guest.frame, &host, p.host_face)?;
        let reach = axis_hit(&guest, p.guest_end, &host, p.host_face, &shoulder)?;
        let outward = Beam::outward(p.guest_end);
        let hit = guest.centre(guest.end_x(p.guest_end)) + outward * reach;
        Ok(Self {
            guest,
            host,
            shoulder,
            reach,
            hit,
            outward,
        })
    }

    /// Which way the tenon goes. On a guest that does not lean all are the same.
    fn made(&self, p: &Tenon) -> TenonDirection {
        if self.shoulder.normal().dot(self.outward) < UPRIGHT {
            p.stands()
        } else {
            TenonDirection::Axis
        }
    }

    /// How far the wood goes sideways along the shoulder over the length of a square tenon.
    fn drift(&self, p: &Tenon) -> DVec3 {
        let n = self.shoulder.normal();
        (self.outward / n.dot(self.outward) - n) * p.length
    }

    /// The width that a square tenon may have, if its guest leans towards its own Z.
    fn room(&self, p: &Tenon) -> Option<f64> {
        let n = self.shoulder.normal();
        let is_square = self.made(p) == TenonDirection::Square;
        let leans = is_square && n.y.abs() <= SQUARE && n.z.abs() > SQUARE;
        leans.then(|| self.guest.height() / n.dot(self.outward) - self.drift(p).length())
    }

    /// The tenon as it is made: no wider than the wood of its guest, in whole millimetres where that is not the
    /// height of the timber itself.
    fn fitted(&self, p: &Tenon) -> Tenon {
        let room = self.room(p).map_or_else(
            || match self.guest.section {
                Section::Rect { height, .. } => height,
                Section::Round { diameter } => {
                    let thickness = p.thickness + 2.0 * p.offset_y.abs();
                    let left = diameter * diameter - thickness * thickness;
                    left.max(0.0).sqrt().floor()
                }
            },
            f64::floor,
        );
        let room = room - 2.0 * p.offset_z.abs();
        // Without any room it does not fit, and that is said instead.
        let width = if room >= 1.0 {
            p.width.min(room)
        } else {
            p.width
        };
        Tenon { width, ..*p }
    }

    /// Along the thickness and the width of a tenon that stands on the shoulder, to the same sides as the guest's Y and Z.
    fn on_shoulder(&self) -> Solve<(DVec3, DVec3)> {
        let n = self.shoulder.normal();
        if n.y.abs().min(n.z.abs()) > SQUARE {
            return Err(IssueKind::Askew);
        }
        let along = (DVec3::Z - n * n.z).normalize_or_zero();
        let across = along.cross(n);
        let across = if across.y < 0.0 { -across } else { across };
        Ok((across, along))
    }

    /// The tenon with an end parallel to the shoulder. Its sizes are given square to the guest, so in the plane in which that
    /// leans it is larger at the shoulder.
    fn flat(&self, p: &Tenon) -> Solve<TenonPlace> {
        let n = self.shoulder.normal();
        let (across, along) = self.on_shoulder()?;
        let steep = n.dot(self.outward);
        let mut size = DVec2::new(p.thickness, p.width);
        let (toe, at_shoulder) = if n.z.abs() >= n.y.abs() {
            size.y /= along.z;
            (along, size.y)
        } else {
            size.x /= across.y;
            (across, size.x)
        };
        let heel = toe * (toe.dot(self.outward) / steep);
        let most = (at_shoulder - LEAST_END) / heel.length();
        if p.length > most + 1e-9 {
            let most = at_most(most).max(0.0);
            return Err(IssueKind::TenonTooDeep { most });
        }
        // To the shoulder along the guest.
        let aside = DVec3::new(0.0, p.offset_y, p.offset_z);
        Ok(TenonPlace {
            foot: self.hit + aside - self.outward * (n.dot(aside) / steep),
            way: n,
            across,
            along,
            shoulder: n,
            size,
            heel,
        })
    }

    fn place(&self, p: &Tenon) -> Solve<TenonPlace> {
        let place = match self.made(p) {
            TenonDirection::Axis => TenonPlace {
                foot: self.hit + DVec3::new(0.0, p.offset_y, p.offset_z),
                way: self.outward,
                across: DVec3::Y,
                along: DVec3::Z,
                shoulder: self.shoulder.normal(),
                size: DVec2::new(p.thickness, p.width),
                heel: DVec3::ZERO,
            },
            TenonDirection::Flat => self.flat(p)?,
            TenonDirection::Square => {
                let (across, along) = self.on_shoulder()?;
                let aside = across * p.offset_y + along * p.offset_z;
                TenonPlace {
                    foot: self.hit + aside + self.drift(p) / 2.0,
                    way: self.shoulder.normal(),
                    across,
                    along,
                    shoulder: self.shoulder.normal(),
                    size: DVec2::new(p.thickness, p.width),
                    heel: DVec3::ZERO,
                }
            }
        };
        let (w, h) = (self.guest.width(), self.guest.height());
        let is_wood = |at: DVec3| match self.guest.section {
            Section::Rect { .. } => {
                let within = |value: f64, size: f64| (-1e-9..=size + 1e-9).contains(&value);
                within(at.y, w) && within(at.z, h)
            }
            Section::Round { diameter } => {
                DVec2::new(at.y - w / 2.0, at.z - h / 2.0).length() <= diameter / 2.0 + 1e-9
            }
        };
        if place.corners(0.0).into_iter().all(is_wood)
            && place.corners(p.length).into_iter().all(is_wood)
        {
            return Ok(place);
        }
        Err(IssueKind::TenonOutsideSection)
    }
}

/// How many strokes a quarter of a circle gets, so that they miss it by no more than they may.
pub fn strokes(radius: f64) -> u16 {
    // Half the angle of a stroke that misses a circle of this size by just as much.
    let half = (1.0 - (TENON_STROKE / radius.max(TENON_STROKE)).min(1.0)).acos();
    // The cast is safe: it is a whole number up to 300.
    (FRAC_PI_2 / (2.0 * half)).ceil().clamp(3.0, 300.0) as u16
}

impl Tenon {
    /// Which way it goes where its timber leans. One with round edges always stands square on the other timber.
    pub fn stands(&self) -> TenonDirection {
        if self.radius() > 0.0 {
            TenonDirection::Square
        } else {
            self.direction
        }
    }

    /// Of its edges as they are made; 0 if they are sharp.
    pub fn radius(&self) -> f64 {
        let most = self.thickness.min(self.width) / 2.0;
        match self.shape {
            TenonShape::Square => 0.0,
            TenonShape::Round => most,
            TenonShape::Radius(radius) => radius.min(most),
        }
    }

    /// The edge between two sides from the one to the other, seen from the middle, all of it larger by `play`. The tenon
    /// and its mortise have the same strokes, so that between them there is the play everywhere.
    fn edge(&self, play: f64) -> Vec<DVec2> {
        let radius = self.radius();
        let strokes = strokes(radius);
        let centre = DVec2::new(self.thickness / 2.0 - radius, self.width / 2.0 - radius);
        let angles = (0..=strokes).map(|i| FRAC_PI_2 * f64::from(i) / f64::from(strokes));
        angles
            .map(|angle| centre + DVec2::from_angle(angle) * (radius + play))
            .collect()
    }

    /// What goes at the four edges, as outlines seen like [`Self::edge`].
    fn beside_edges(&self) -> Solve<Vec<Region>> {
        let radius = self.radius();
        if radius <= 0.0 {
            return Ok(Vec::new());
        }
        let edge = self.edge(0.0);
        let (x, y) = (self.thickness / 2.0, self.width / 2.0);
        let (far_x, far_y) = (x + OVERSHOOT, y + OVERSHOOT);
        // Where two edges meet in the middle of a side they go in one piece, so that nothing thin stays between them.
        let joined = |edge: &[DVec2], far: DVec2| {
            let mirrored = edge.iter().rev().skip(1).map(|at| DVec2::new(-at.x, at.y));
            let mut outline: Vec<DVec2> = edge.iter().copied().chain(mirrored).collect();
            outline.push(DVec2::new(-far.x, edge.first().map_or(0.0, |at| at.y)));
            outline.push(DVec2::new(-far.x, far.y));
            outline.push(far);
            outline.push(DVec2::new(far.x, edge.first().map_or(0.0, |at| at.y)));
            outline
        };
        let turned =
            |outline: Vec<DVec2>, by: DVec2| outline.into_iter().map(|at| at * by).collect();
        let far = DVec2::new(far_x, far_y);
        let swapped = |at: DVec2| DVec2::new(at.y, at.x);
        let is_round = |half: f64| half - radius < SLIVER;
        let outlines: Vec<Vec<DVec2>> = if is_round(x) {
            let end = joined(&edge, far);
            vec![end.clone(), turned(end, DVec2::new(1.0, -1.0))]
        } else if is_round(y) {
            let across: Vec<DVec2> = edge.iter().rev().copied().map(swapped).collect();
            let end = joined(&across, swapped(far));
            let end: Vec<DVec2> = end.into_iter().map(swapped).collect();
            vec![end.clone(), turned(end, DVec2::new(-1.0, 1.0))]
        } else {
            let mut corner = edge;
            corner.push(DVec2::new(x - radius, far_y));
            corner.push(far);
            corner.push(DVec2::new(far_x, y - radius));
            let signs = [(1.0, 1.0), (-1.0, 1.0), (-1.0, -1.0), (1.0, -1.0)];
            let signs = signs.map(DVec2::from);
            signs.map(|by| turned(corner.clone(), by)).into()
        };
        let regions = outlines
            .into_iter()
            .map(|outline| Region::new(outline, Vec::new()));
        Ok(regions.collect::<frato_geom::Result<_>>()?)
    }

    /// The outline of a tenon with round edges, all of it larger by `play`.
    fn outline(&self, play: f64) -> Vec<DVec2> {
        let edge = self.edge(play);
        let mut outline: Vec<DVec2> = edge.clone();
        outline.extend(edge.iter().rev().map(|at| DVec2::new(-at.x, at.y)));
        outline.extend(edge.iter().map(|at| -*at));
        outline.extend(edge.iter().rev().map(|at| DVec2::new(at.x, -at.y)));
        outline
    }

    /// The outline of the mortise.
    fn mouth(&self) -> Solve<Region> {
        let mut outline = self.outline(self.play);
        outline.dedup_by(|a, b| a.distance(*b) < SLIVER);
        if let (Some(first), Some(last)) = (outline.first(), outline.last())
            && first.distance(*last) < SLIVER
        {
            outline.pop();
        }
        Ok(Region::new(outline, Vec::new())?)
    }
}

impl TenonPlace {
    /// The corners of the tenon so far from its foot, in the frame of the guest.
    pub fn corners(&self, out: f64) -> [DVec3; 4] {
        let DVec2 { x: t, y: w } = self.size / 2.0;
        [(-t, -w), (t, -w), (t, w), (-t, w)].map(|(t, w)| {
            let (across, along) = (self.across * t, self.along * w);
            let is_heel = self.heel.dot(across + along) < 0.0;
            let comes_in = self.heel * if is_heel { out } else { 0.0 };
            self.foot + across + along + self.way * out + comes_in
        })
    }
}

impl Model {
    /// How the tenon stands at the moment; `None` if it does not fit.
    pub fn tenon_place(&self, tenon: &Tenon) -> Option<TenonPlace> {
        let seat = Seat::of(self, tenon).ok()?;
        seat.place(&seat.fitted(tenon)).ok()
    }

    /// The tenon as it is made at the moment: narrower than it was given if its timber has no more wood.
    pub fn built_tenon(&self, tenon: &Tenon) -> Tenon {
        Seat::of(self, tenon).map_or(*tenon, |seat| seat.fitted(tenon))
    }
}

/// The edges of the tenon as it is made.
pub(crate) fn edges(model: &Model, p: &Tenon) -> Solve<Edges> {
    let seat = Seat::of(model, p)?;
    let p = seat.fitted(p);
    let place = seat.place(&p)?;
    let (length, shoulder) = (p.length, seat.shoulder);
    let edges = if p.radius() > 0.0 {
        let outline = p.outline(0.0).into_iter();
        let edges = outline.map(|at| Edge {
            from: place.foot + place.across * at.x + place.along * at.y,
            way: place.way,
            length,
        });
        edges.collect()
    } else {
        // The heel of a tenon with an end along the shoulder goes another way than its toe.
        let edges = place.corners(0.0).into_iter().zip(place.corners(1.0));
        let edges = edges.map(|(from, next)| Edge {
            from,
            way: next - from,
            length,
        });
        edges.collect()
    };
    Ok(Edges { shoulder, edges })
}

/// Whether the tenon goes on along a guest that leans.
pub(crate) fn is_leaning(model: &Model, p: &Tenon) -> bool {
    Seat::of(model, p).is_ok_and(|seat| {
        seat.made(p) == TenonDirection::Axis && seat.shoulder.normal().dot(seat.outward) <= LEANS
    })
}

/// Whether the guest does not stand square to its shoulder.
pub(crate) fn slants(model: &Model, p: &Tenon) -> bool {
    Seat::of(model, p).is_ok_and(|seat| seat.shoulder.normal().dot(seat.outward) <= LEANS)
}

/// The width that a tenon square to its host may have at most, where the guest leans towards its Z.
pub(crate) fn room(model: &Model, p: &Tenon) -> Solve<Option<f64>> {
    Ok(Seat::of(model, p)?.room(p))
}

/// How deep a tenon may be at most, if it is too deep for the lean of its guest.
pub(crate) fn too_deep(model: &Model, p: &Tenon) -> Option<f64> {
    let seat = Seat::of(model, p).ok()?;
    match seat.place(&seat.fitted(p)) {
        Err(IssueKind::TenonTooDeep { most }) => Some(most),
        _ => None,
    }
}

pub(crate) fn tenon(
    model: &Model,
    p: &Tenon,
    target: ElementId,
    range: (f64, f64),
) -> Solve<Contribution> {
    let seat = Seat::of(model, p)?;
    let wanted = p.width;
    let p = &seat.fitted(p);
    let place = seat.place(p)?;
    if target == p.guest {
        let mut out = on_guest(&seat, &place, p, range)?;
        if wanted - p.width > TOLD - 1e-9 {
            let width = p.width;
            out.warnings
                .push(IssueKind::TenonNarrower { width, wanted });
        }
        Ok(out)
    } else if target == p.host {
        in_host(&seat, &place, p)
    } else {
        Ok(Contribution::default())
    }
}

fn on_guest(
    seat: &Seat<'_>,
    place: &TenonPlace,
    p: &Tenon,
    range: (f64, f64),
) -> Solve<Contribution> {
    let (guest, foot) = (&seat.guest, place.foot);
    let mut out = Contribution::default();
    // An oblique shoulder ends in a toe, which can lie further out than the tip of the tenon.
    let toe = shoulder_toe(guest, &seat.shoulder);
    let is_along = seat.made(p) == TenonDirection::Axis;
    let tip = if is_along {
        p.length
    } else {
        let tips = place.corners(p.length).into_iter();
        let tips = tips.map(|corner| (corner - seat.hit).dot(seat.outward));
        tips.fold(f64::MIN, f64::max)
    };
    out.end_at(guest, p.guest_end, seat.reach + tip.max(toe), range)?;
    let is_rect = matches!(guest.section, Section::Rect { .. });
    let middle = guest.centre(foot.x);
    // No wood is beside the tenon where it ends with a side of the guest.
    let is_flush = |normal: DVec3, point: DVec3| {
        let half = (normal.y.abs() * guest.width() + normal.z.abs() * guest.height()) / 2.0;
        is_rect && normal.x.abs() < 1e-9 && (point - middle).dot(normal) >= half - 1e-9
    };
    let sides = [
        (-place.across, place.size.x / 2.0),
        (place.across, place.size.x / 2.0),
        (-place.along, place.size.y / 2.0),
        (place.along, place.size.y / 2.0),
    ];
    let sides = sides.map(|(normal, by)| {
        let point = foot + normal * by;
        // The heel leans. Its flat sides are square to that, but only as far as numbers go.
        let slope = place.heel.length();
        if normal.dot(place.heel) < -slope / 2.0 {
            let normal = normal + place.way * slope;
            (normal.normalize_or_zero(), point)
        } else {
            (normal, point)
        }
    });
    let beyond_toe = is_along && toe > p.length + 1e-9;
    let beyond_toe = beyond_toe.then(|| (place.way, foot + place.way * p.length));
    let sides = sides.into_iter();
    let sides = sides.map(|own| Some(own).filter(|(normal, point)| !is_flush(*normal, *point)));
    let sides: Vec<Option<(DVec3, DVec3)>> = sides.chain([beyond_toe]).collect();
    out.cut_beside(guest, &seat.shoulder, foot, &sides, range)?;
    // A tenon with round edges stands square on the shoulder, so what goes at its edges begins right there.
    let frame = Frame::new(foot, place.across, place.way.cross(place.across))?;
    let tip_at = out.place(out.cuts.len());
    out.leave_out();
    for region in p.beside_edges()? {
        let height = p.length + OVERSHOOT;
        out.cuts
            .push(Cut::Remove(Shape::prism(frame, region, height)?));
    }
    if !is_along {
        // Before the edges, of which there are more or fewer.
        out.next_at(tip_at);
        let tip = Plane::new(foot + place.way * p.length, place.way)?;
        out.cuts.push(Cut::Trim(tip));
    }
    Ok(out)
}

fn in_host(seat: &Seat<'_>, place: &TenonPlace, p: &Tenon) -> Solve<Contribution> {
    let (guest, host, foot, way) = (&seat.guest, &seat.host, place.foot, place.way);
    // From where the first corner leaves the wood of the host.
    let n = seat.shoulder.normal();
    let level = n.dot(seat.shoulder.origin());
    let on_shoulder = |corner: DVec3| (level - n.dot(corner)) / n.dot(way);
    let first = place.corners(0.0).into_iter().map(on_shoulder);
    let first = first.fold(f64::MAX, f64::min) - OVERSHOOT;
    let tip = p.length + p.play;
    let corners = host.corners((0.0, host.length)).into_iter();
    let far = corners.map(|corner| {
        let corner = host.frame.point_to_world(corner);
        (guest.frame.point_to_local(corner) - foot).dot(way)
    });
    let far = far.fold(f64::MIN, f64::max);
    let last = if tip >= far - 1e-9 {
        tip.max(far) + OVERSHOOT
    } else {
        tip
    };
    if place.heel != DVec3::ZERO {
        let tool = level_mortise(place, p, tip >= far - 1e-9)?;
        return Ok(Contribution {
            cuts: vec![Cut::Remove(reshape(guest.frame, tool, host.frame)?)],
            ..Contribution::default()
        });
    }
    if p.radius() > 0.0 {
        let across = place.across;
        let frame = Frame::new(foot + way * first, across, way.cross(across))?;
        let local = reframe(guest.frame, &frame, host.frame)?;
        let mouth = p.mouth()?;
        return Ok(Contribution {
            cuts: vec![Cut::Remove(Shape::prism(local, mouth, last - first)?)],
            ..Contribution::default()
        });
    }
    let size = DVec3::new(
        last - first,
        p.thickness + 2.0 * p.play,
        p.width + 2.0 * p.play,
    );
    let along = way.cross(place.across);
    let origin = foot + way * first - place.across * (size.y / 2.0) - along * (size.z / 2.0);
    let frame = Frame::new(origin, way, place.across)?;
    let local = reframe(guest.frame, &frame, host.frame)?;
    Ok(Contribution {
        cuts: vec![Cut::Remove(Shape::block(local, size)?)],
        ..Contribution::default()
    })
}

/// The mortise of a tenon whose heel comes in, in the frame of the guest: the same trapezium, larger by the play at every
/// side, as a prism across the plane in which the guest leans. Its walls go straight on out of the host.
fn level_mortise(place: &TenonPlace, p: &Tenon, is_through: bool) -> Solve<Shape> {
    let slope = place.heel.length();
    let toe = place.heel / slope;
    let (long, other) = if toe.dot(place.along).abs() > toe.dot(place.across).abs() {
        (place.size.y, place.size.x)
    } else {
        (place.size.x, place.size.y)
    };
    let front = long / 2.0 + p.play;
    let back = |deep: f64| deep * slope - long / 2.0 - p.play * slope.hypot(1.0);
    let floor = p.length + p.play;
    // Behind the host the walls must not get to each other.
    let beyond = OVERSHOOT.min((front - back(floor)) / 2.0 / slope);
    let last = if is_through { floor + beyond } else { floor };
    let outline = [-OVERSHOOT, last].map(|deep| [back(deep), front].map(|at| DVec2::new(at, deep)));
    let [[a, b], [d, c]] = outline;
    let half = other / 2.0 + p.play;
    let side = toe.cross(place.way);
    let frame = Frame::new(place.foot - side * half, toe, place.way)?;
    let region = Region::new(vec![a, b, c, d], Vec::new())?;
    Ok(Shape::prism(frame, region, 2.0 * half)?)
}
