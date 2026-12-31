//! Joist hangers and angle brackets: folded sheet steel that holds one timber at another one. It has no place of its own;
//! it is worked out from the faces of the two whenever they change. See `docs/specs/fasteners.md`, "Joist hangers and
//! angle brackets".

use std::borrow::Cow;

use frato_geom::{Cut, DVec2, DVec3, Frame, Shape};
use serde::{Deserialize, Serialize};

use crate::element::{Element, ElementId, Kind, MAX_DIMENSION, Section};
use crate::error::{ModelError, Result, bounded, limits, positive_bounded};
use crate::fastener::{Bodies, Body, FastenerGroup, MAX_GROUP};
use crate::geometry::{Beam, MAX_END_GAP, MEET_TOLERANCE, OVERSHOOT, Solve, face_plane};
use crate::joint::{End, Face, Joint, JointParams};
use crate::model::Model;
use crate::part::IssueKind;
use crate::solve::{Contribution, beam};
use crate::spans::Line;

/// Of a hanger, in millimetres, where nobody gives another size.
const DEPTH: f64 = 80.0;
const FLANGE: f64 = 40.0;
const SHEET: f64 = 2.0;
/// The cheeks go up this share of the timber, but not less than that many millimetres.
const HEIGHT_SHARE: f64 = 0.75;
const LEAST_HEIGHT: f64 = 90.0;
/// Between two flanges that are turned in.
const BETWEEN_FLANGES: f64 = 5.0;
/// A timber may end this far before the face its hanger is on.
const MOST_AIR: f64 = 5.0;
/// A hanger may be this much wider than its timber.
const MOST_PLAY: f64 = 5.0;
/// What can be typed for the height of the cheeks (up to that of the timber), the depth of the bottom, the width of a
/// flange and the thickness of the sheet.
const LEAST_CHEEK: f64 = 30.0;
const DEPTHS: (f64, f64) = (30.0, 200.0);
const FLANGES: (f64, f64) = (10.0, 200.0);
const SHEETS: (f64, f64) = (0.5, 6.0);
/// The side that lies in the hanger may be turned this far to the side, as a cosine: 45 degrees and a little.
const MOST_ROLL: f64 = 0.7;
/// The sine of an angle that still counts as none: 1 mm in half a metre.
const SQUARE: f64 = 2e-3;
/// The cosine of the largest slant of a timber in its hanger, 45 degrees and a little.
const MOST_SLANT: f64 = 0.707;
/// So much of a flange or a leg has to lie on wood.
const LEAST_SEAT: f64 = 0.75;
/// Columns and rows of the places at which that is looked at.
const SEAT_GRID: (u32, u32) = (2, 10);
/// How deep behind the face wood is looked for.
const SKIN: f64 = 1.0;
/// Two faces that meet along less than this have no room for a bracket.
const LEAST_EDGE: f64 = 10.0;

/// A joist hanger: two cheeks, a bottom and two flanges, bent of one sheet. What is `None` follows the timber.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Hanger {
    pub guest: ElementId,
    pub guest_end: End,
    pub host: ElementId,
    /// Of a panel one of its two large faces, [`Face::ZMin`] or [`Face::ZMax`].
    pub host_face: Face,
    /// The side of the guest that rests on the bottom.
    pub seat: Face,
    /// The flanges are turned in, behind the end of the timber.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub is_inside: bool,
    /// The bottom lies in a pocket of the guest.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub let_in: bool,
    /// Between the cheeks.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub depth: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub flange: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sheet: Option<f64>,
    /// As the papers of the maker say. `None` if nobody looked it up.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nails_host: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nails_guest: Option<u32>,
}

/// The measures of a hanger with nothing left open.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HangerSizes {
    pub width: f64,
    pub height: f64,
    pub depth: f64,
    pub flange: f64,
    pub sheet: f64,
}

/// Angle brackets in the corner between a face of the guest and one of the host.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Bracket {
    pub guest: ElementId,
    pub guest_face: Face,
    pub host: ElementId,
    pub host_face: Face,
    /// The length of the leg on the guest, and of the one on the host.
    pub leg_guest: f64,
    pub leg_host: f64,
    /// Along the corner.
    pub width: f64,
    pub sheet: f64,
    pub count: u32,
    /// Between the middles of two; `None` spreads them evenly over the corner.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spacing: Option<f64>,
    /// From the middle of the corner, along the normal of the guest's face times that of the host's.
    #[serde(default)]
    pub offset: f64,
    /// The same on the opposite side of the guest.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub both: bool,
    /// For one bracket, as the papers of the maker say.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nails: Option<u32>,
}

/// What a [`PlacedSteel`] is, with its measures.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SteelKind {
    Hanger {
        sizes: HangerSizes,
        is_inside: bool,
        /// Between the timber and the square to the host's face in plan, in radians.
        slant: f64,
        nails_host: Option<u32>,
        nails_guest: Option<u32>,
    },
    Bracket {
        leg_guest: f64,
        leg_host: f64,
        width: f64,
        sheet: f64,
        nails: Option<u32>,
    },
}

/// A flat piece of a folded sheet, the same all along Z.
#[derive(Debug, Clone, PartialEq)]
pub struct Fold {
    /// Counter-clockwise. An inner corner, if there is one, comes first, so all others can be seen from it.
    pub outline: Vec<DVec2>,
    pub from: f64,
    pub to: f64,
}

/// One hanger or bracket in its place. The folds touch, but do not reach into each other.
#[derive(Debug, Clone, PartialEq)]
pub struct PlacedSteel {
    pub kind: SteelKind,
    /// Of a hanger: in the middle below the timber on the face of the host, X out of that and Z up along the cheeks. Of a
    /// bracket: the inner corner, X along the leg on the host and Y along the one on the guest.
    pub frame: Frame,
    pub folds: Vec<Fold>,
    /// The timbers it holds, the guest first.
    pub elements: Vec<ElementId>,
}

impl HangerSizes {
    /// Those a hanger has at a timber of this width and height.
    fn usual(width: f64, height: f64, is_inside: bool) -> Self {
        let share = (height * HEIGHT_SHARE / 10.0 + 1e-6).floor() * 10.0;
        let room = ((width - BETWEEN_FLANGES) / 2.0 / 5.0 + 1e-6).floor() * 5.0;
        let room = if room > 0.0 { room } else { width / 4.0 };
        Self {
            width,
            height: share.max(LEAST_HEIGHT).min(height),
            depth: DEPTH,
            flange: if is_inside { room.min(FLANGE) } else { FLANGE },
            sheet: SHEET,
        }
    }
}

fn nails(count: Option<u32>) -> Result<()> {
    match count {
        Some(count) if count > MAX_GROUP => Err(limits(
            "count",
            f64::from(count),
            (0.0, f64::from(MAX_GROUP)),
            false,
        )),
        _ => Ok(()),
    }
}

impl Hanger {
    pub(crate) fn validate(&self) -> Result<()> {
        if self.seat.same_axis(Face::XMin) {
            return Err(ModelError::Invalid("a hanger carries a side of the timber"));
        }
        if let Some(width) = self.width {
            positive_bounded(width, MAX_DIMENSION, "breadth")?;
        }
        for (size, name, (low, high)) in [
            (self.height, "height", (LEAST_CHEEK, MAX_DIMENSION)),
            (self.depth, "depth", DEPTHS),
            (self.flange, "flange", FLANGES),
            (self.sheet, "sheet", SHEETS),
        ] {
            if let Some(size) = size.filter(|size| !(low..=high).contains(size)) {
                return Err(limits(name, size, (low, high), false));
            }
        }
        nails(self.nails_host)?;
        nails(self.nails_guest)
    }

    /// Whether its sizes can be used, at the timber it is to hold too.
    pub fn check_sizes(&self, model: &Model) -> Result<()> {
        let guest = beam(model, self.guest).map_err(ModelError::Unfit)?;
        let most = self.across(&guest).1.max(LEAST_CHEEK);
        match self.height {
            Some(height) if !(LEAST_CHEEK..=most).contains(&height) => {
                Err(limits("height", height, (LEAST_CHEEK, most), false))
            }
            _ => self.validate(),
        }
    }

    /// The width and the height of the timber as it lies in the hanger.
    fn across(&self, guest: &Beam<'_>) -> (f64, f64) {
        match self.seat {
            Face::YMin | Face::YMax => (guest.height(), guest.width()),
            _ => (guest.width(), guest.height()),
        }
    }

    /// Its measures at the timber it holds.
    pub fn sizes(&self, model: &Model) -> Option<HangerSizes> {
        Some(self.sizes_at(&beam(model, self.guest).ok()?))
    }

    fn sizes_at(&self, guest: &Beam<'_>) -> HangerSizes {
        let (width, height) = self.across(guest);
        let usual = HangerSizes::usual(self.width.unwrap_or(width), height, self.is_inside);
        HangerSizes {
            width: usual.width,
            height: self.height.unwrap_or(usual.height),
            depth: self.depth.unwrap_or(usual.depth),
            flange: self.flange.unwrap_or(usual.flange),
            sheet: self.sheet.unwrap_or(usual.sheet),
        }
    }
}

impl Bracket {
    pub(crate) fn validate(&self) -> Result<()> {
        positive_bounded(self.leg_guest, MAX_DIMENSION, "leg")?;
        positive_bounded(self.leg_host, MAX_DIMENSION, "leg")?;
        positive_bounded(self.width, MAX_DIMENSION, "breadth")?;
        positive_bounded(self.sheet, MAX_DIMENSION, "sheet")?;
        let shorter = self.leg_guest.min(self.leg_host);
        if shorter <= self.sheet {
            return Err(limits("leg", shorter, (self.sheet, MAX_DIMENSION), true));
        }
        if self.count == 0 || self.count > MAX_GROUP {
            let most = f64::from(MAX_GROUP);
            return Err(limits("count", f64::from(self.count), (1.0, most), false));
        }
        if let Some(spacing) = self.spacing {
            positive_bounded(spacing, MAX_DIMENSION, "spacing")?;
        }
        bounded(self.offset, MAX_DIMENSION, "distance")?;
        nails(self.nails)
    }
}

// ---- faces ----

/// A face in the world that steel can lie on.
#[derive(Clone, Copy)]
pub(crate) struct Side {
    pub point: DVec3,
    pub out: DVec3,
}

impl Side {
    pub fn of(model: &Model, id: ElementId, face: Face) -> Solve<Self> {
        let element = model.element(id).ok_or(IssueKind::MissingElement(id))?;
        let (point, out) = match (&element.kind, face) {
            (Kind::Panel { .. }, Face::ZMin) => (DVec3::ZERO, DVec3::NEG_Z),
            (Kind::Panel { thickness, .. }, Face::ZMax) => (DVec3::Z * *thickness, DVec3::Z),
            (Kind::Panel { .. }, _) => return Err(IssueKind::NotABeam(id)),
            _ => {
                let beam = Beam::of(element).ok_or(IssueKind::NotABeam(id))?;
                face_plane(&beam, face)
            }
        };
        Ok(Self {
            point: element.frame.point_to_world(point),
            out: element.frame.vector_to_world(out),
        })
    }

    /// The same, but a round timber has no face for steel.
    fn flat(model: &Model, id: ElementId, face: Face) -> Solve<Self> {
        let section = model.element(id).and_then(Element::section);
        if matches!(section, Some(Section::Round { .. })) {
            return Err(IssueKind::UnsupportedSection);
        }
        Self::of(model, id, face)
    }

    /// How far a point is in front of the face.
    fn height(&self, point: DVec3) -> f64 {
        self.out.dot(point - self.point)
    }
}

/// Whether there is wood right behind the face at this point of it.
fn has_wood(body: &Body, side: &Side, point: DVec3) -> bool {
    let line = Line {
        origin: point - side.out * side.height(point),
        direction: -side.out,
    };
    let mut spans = body.spans(&line).into_iter();
    spans.any(|span| span.from < SKIN && span.to > SKIN)
}

/// Which share of a rectangle lies on wood: from `corner` along `a` and `b`.
fn seated(body: &Body, side: &Side, corner: DVec3, a: DVec3, b: DVec3) -> f64 {
    let (columns, rows) = SEAT_GRID;
    let share = |at: u32, of: u32| (f64::from(at) + 0.5) / f64::from(of);
    let places =
        (0..columns).flat_map(|i| (0..rows).map(move |j| (share(i, columns), share(j, rows))));
    let on_wood = places.filter(|(s, t)| has_wood(body, side, corner + a * *s + b * *t));
    let on_wood = u32::try_from(on_wood.count()).unwrap_or(0);
    f64::from(on_wood) / f64::from(columns * rows)
}

/// The least part of the steel on wood, and which timber that is.
fn least_seated(shares: &[(ElementId, f64)]) -> Option<(ElementId, f64)> {
    shares.iter().copied().min_by(|a, b| a.1.total_cmp(&b.1))
}

fn stands_out(least: Option<(ElementId, f64)>) -> Option<IssueKind> {
    let (id, share) = least.filter(|(_, share)| *share < LEAST_SEAT)?;
    let percent = share * 100.0;
    Some(IssueKind::SteelStandsOut { id, percent })
}

// ---- the joist hanger ----

/// A hanger as it sits, and what is to be said about it.
struct Hung {
    steel: PlacedSteel,
    /// How far the axis of the guest goes beyond its drawn end to the face.
    reach: f64,
    doubts: Vec<IssueKind>,
}

/// An outline that runs round to the left, with the same first corner.
fn counter_clockwise(mut outline: Vec<DVec2>) -> Vec<DVec2> {
    let next = outline.iter().cycle().skip(1);
    let twice: f64 = outline.iter().zip(next).map(|(a, b)| a.perp_dot(*b)).sum();
    if twice < 0.0
        && let Some(rest) = outline.get_mut(1..)
    {
        rest.reverse();
    }
    outline
}

/// The bottom has to be deeper than this for a cheek on the shorter side of a timber that runs along `along`.
fn least_depth(sizes: &HangerSizes, along: DVec2) -> f64 {
    let aside = along.y.abs() * (sizes.width / 2.0 + sizes.sheet);
    (2.0 * sizes.sheet + aside) / along.x
}

/// The folds in the plan of the hanger: X out of the face, the timber along `along`.
fn hanger_folds(sizes: &HangerSizes, along: DVec2, is_inside: bool) -> Vec<Fold> {
    let HangerSizes {
        width,
        height,
        depth,
        flange,
        sheet,
    } = *sizes;
    let across = along.perp();
    // On the line beside the timber: where it is `x` in front of the face, and where the bottom ends.
    let at = |aside: f64, x: f64| across * aside + along * ((x - across.x * aside) / along.x);
    let end = |aside: f64| across * aside + along * depth;
    let mut folds = Vec::with_capacity(3);
    for side in [-1.0, 1.0] {
        let (inner, outer) = (side * width / 2.0, side * (width / 2.0 + sheet));
        // The cheek on the side to which the flange is bent, and the other one.
        let (near, far) = if is_inside {
            (inner, outer)
        } else {
            (outer, inner)
        };
        let tip = at(inner, 0.0).y + side * if is_inside { -flange } else { flange };
        let outline = vec![
            at(near, sheet),
            DVec2::new(sheet, tip),
            DVec2::new(0.0, tip),
            at(far, 0.0),
            end(far),
            end(near),
        ];
        folds.push(Fold {
            outline: counter_clockwise(outline),
            from: 0.0,
            to: height,
        });
    }
    let half = width / 2.0 + sheet;
    let bottom = vec![at(-half, 0.0), end(-half), end(half), at(half, 0.0)];
    folds.push(Fold {
        outline: counter_clockwise(bottom),
        from: -sheet,
        to: 0.0,
    });
    folds
}

/// Where the finished end of a beam is on its axis, seen from the drawn one and out of the timber.
fn finished_end(body: &Body, guest: &Beam<'_>, end: End) -> Option<f64> {
    let axis = Line {
        origin: guest.frame.point_to_world(guest.centre(guest.end_x(end))),
        direction: guest.frame.vector_to_world(Beam::outward(end)),
    };
    let spans = body.spans(&axis).into_iter();
    spans.map(|span| span.to).reduce(f64::max)
}

/// `with_doubts` says whether anybody asks what is to be said about it, which takes the longest.
fn hung(bodies: &Bodies<'_>, p: &Hanger, with_doubts: bool) -> Solve<Hung> {
    let model = bodies.model;
    let guest = beam(model, p.guest)?;
    if matches!(guest.section, Section::Round { .. }) {
        return Err(IssueKind::UnsupportedSection);
    }
    let face = Side::flat(model, p.host, p.host_face)?;
    let (seat, down) = face_plane(&guest, p.seat);
    let up = -guest.frame.vector_to_world(down);
    let out = guest.frame.vector_to_world(Beam::outward(p.guest_end));
    if face.out.dot(up).abs() > SQUARE {
        return Err(IssueKind::HangerSlopes);
    }
    if -face.out.dot(out) < MOST_SLANT {
        return Err(IssueKind::HangerAskew);
    }
    let centre = guest.centre(guest.end_x(p.guest_end));
    let end = guest.frame.point_to_world(centre);
    let reach = face.height(end) / -face.out.dot(out);
    if reach.abs() > MAX_END_GAP {
        return Err(IssueKind::FarFromEnd);
    }
    let hit = end + out * reach;
    let host = bodies.body(p.host);
    let host = (*host).as_ref().map_err(Clone::clone)?;
    // The axis may go through the edge of the host, as with a trim.
    let is_there = [0.0, MEET_TOLERANCE, -MEET_TOLERANCE]
        .into_iter()
        .any(|by| has_wood(host, &face, hit + up * by));
    if !is_there {
        return Err(IssueKind::DoNotMeet);
    }

    let sizes = p.sizes_at(&guest);
    let raised = if p.let_in { sizes.sheet } else { 0.0 };
    let below = down.dot(seat - centre);
    let x = face.out.reject_from_normalized(up).normalize_or_zero();
    let frame = Frame::new(hit + up * (raised - below), x, up.cross(x))?;
    let along = -frame.vector_to_local(out).truncate();
    let least = least_depth(&sizes, along);
    if sizes.depth <= least {
        let (depth, least) = (sizes.depth, least.ceil());
        return Err(IssueKind::HangerShallow { depth, least });
    }
    let folds = hanger_folds(&sizes, along, p.is_inside);

    let mut doubts = Vec::new();
    let own = bodies.outside().body(p.guest);
    if let Ok(own) = (*own).as_ref()
        && with_doubts
    {
        let air = finished_end(own, &guest, p.guest_end).map_or(0.0, |end| reach - end);
        if air > MOST_AIR {
            doubts.push(IssueKind::HangerGap { by: air });
        }
        // However steep the timber is, the bottom has to be on its lower side.
        if up.z < MOST_ROLL * out.truncate().length().max(0.1) {
            doubts.push(IssueKind::HangerTurned);
        }
        let (_, most) = p.across(&guest);
        if p.height.is_some_and(|height| height > most + 0.5) {
            let height = sizes.height;
            doubts.push(IssueKind::HangerTooHigh {
                height,
                timber: most,
            });
        }
        let timber = guest.section_along(down)?.1;
        if !(-0.5..=MOST_PLAY).contains(&(sizes.width - timber)) {
            let width = sizes.width;
            doubts.push(IssueKind::HangerWidth { width, timber });
        }
        let world = |at: DVec2, z: f64| frame.point_to_world(at.extend(z));
        let upwards = frame.z() * sizes.height;
        let mut shares = Vec::new();
        for (fold, side) in folds.iter().zip([-1.0, 1.0]) {
            // The flange from the timber on, and the cheek from the face on.
            let ys = fold
                .outline
                .iter()
                .filter(|c| c.x.abs() < 1e-9)
                .map(|c| c.y);
            let beside = along.perp() * (side * timber / 2.0);
            let root = beside.y - along.y / along.x * beside.x;
            let tip = ys.fold(root, |far, y| {
                if (y - root).abs() > (far - root).abs() {
                    y
                } else {
                    far
                }
            });
            let flange = frame.y() * (tip - root);
            let corner = world(DVec2::new(0.0, root), 0.0);
            shares.push((p.host, seated(host, &face, corner, flange, upwards)));
            let cheek = Side {
                point: world(beside, 0.0),
                out: frame.vector_to_world((along.perp() * side).extend(0.0)),
            };
            // From where the face meets this side; a gap before the face is told on its own.
            let from = air.max(0.0) - beside.x / along.x;
            let first = world(beside + along * from, 0.0);
            let length = frame.vector_to_world(along.extend(0.0)) * (sizes.depth - from);
            shares.push((p.guest, seated(own, &cheek, first, length, upwards)));
        }
        doubts.extend(stands_out(least_seated(&shares)));
    }
    Ok(Hung {
        steel: PlacedSteel {
            kind: SteelKind::Hanger {
                sizes,
                is_inside: p.is_inside,
                slant: along.y.atan2(along.x),
                nails_host: p.nails_host,
                nails_guest: p.nails_guest,
            },
            frame,
            folds,
            elements: vec![p.guest, p.host],
        },
        reach,
        doubts,
    })
}

/// What the hanger does to one of its timbers: a pocket for the bottom, if that is let in.
pub(crate) fn hanger(bodies: &Bodies<'_>, p: &Hanger, target: ElementId) -> Solve<Contribution> {
    let found = hung(bodies, p, target == p.guest)?;
    let mut out = Contribution::default();
    if target != p.guest {
        return Ok(out);
    }
    if p.let_in {
        let guest = beam(bodies.model, p.guest)?;
        let sizes = p.sizes_at(&guest);
        let outward = Beam::outward(p.guest_end);
        let (seat, down) = face_plane(&guest, p.seat);
        let across = outward.cross(down);
        let half = across.abs().dot(guest.size()) / 2.0 + OVERSHOOT;
        // Past the end by all that a slanting face can need.
        let tip = found.reach + 2.0 * half;
        let start = DVec3::new(guest.end_x(p.guest_end), seat.y, seat.z) + outward * tip;
        let origin = start + down * OVERSHOOT + across * half;
        let frame = Frame::new(origin, -outward, -across)?;
        let size = DVec3::new(
            tip - found.reach + sizes.depth,
            2.0 * half,
            OVERSHOOT + sizes.sheet,
        );
        out.cuts.push(Cut::Remove(Shape::block(frame, size)?));
    }
    out.warnings = found.doubts;
    Ok(out)
}

// ---- the angle bracket ----

/// The line in which two faces meet, as far as both timbers reach along it.
struct Corner {
    guest: Side,
    host: Side,
    /// The middle of it, in the world.
    middle: DVec3,
    along: DVec3,
    length: f64,
}

/// From where to where a line runs through the box around a timber, a little larger than that.
fn through_box(body: &Body, origin: DVec3, direction: DVec3) -> Option<(f64, f64)> {
    let (low, high) = body.around();
    let from = body.frame.point_to_local(origin).to_array();
    let way = body.frame.vector_to_local(direction).to_array();
    let mut span = (f64::MIN, f64::MAX);
    let (low, high) = (low - MEET_TOLERANCE, high + MEET_TOLERANCE);
    let sides = low.to_array().into_iter().zip(high.to_array());
    for ((from, way), (low, high)) in from.into_iter().zip(way).zip(sides) {
        if way.abs() < 1e-9 {
            if from < low || from > high {
                return None;
            }
            continue;
        }
        let (a, b) = ((low - from) / way, (high - from) / way);
        span = (span.0.max(a.min(b)), span.1.min(a.max(b)));
    }
    (span.0 < span.1).then_some(span)
}

impl Corner {
    fn of(bodies: &Bodies<'_>, guest: (ElementId, Face), host: (ElementId, Face)) -> Solve<Self> {
        let own = Side::flat(bodies.model, guest.0, guest.1)?;
        let other = Side::flat(bodies.model, host.0, host.1)?;
        if own.out.dot(other.out).abs() > SQUARE {
            return Err(IssueKind::FacesNotSquare);
        }
        let along = own.out.cross(other.out).normalize_or_zero();
        // From the face of the guest to that of the host.
        let origin = own.point - other.out * other.height(own.point);
        let origin = origin - own.out * own.height(origin);
        let bodies = bodies.outside();
        let reach = |id: ElementId| {
            let body = bodies.body(id);
            let body = (*body).as_ref().map_err(Clone::clone)?;
            through_box(body, origin, along).ok_or(IssueKind::DoNotMeet)
        };
        let (a, b) = (reach(guest.0)?, reach(host.0)?);
        let (low, high) = (a.0.max(b.0) + MEET_TOLERANCE, a.1.min(b.1) - MEET_TOLERANCE);
        if high - low < LEAST_EDGE {
            return Err(IssueKind::DoNotMeet);
        }
        Ok(Self {
            guest: own,
            host: other,
            middle: origin + along * ((low + high) / 2.0),
            along,
            length: high - low,
        })
    }
}

/// The bracket is an L seen along the corner, with its inner corner first.
fn bracket_fold(p: &Bracket) -> Fold {
    let (guest, host, sheet) = (p.leg_guest, p.leg_host, p.sheet);
    let corners = [
        (sheet, sheet),
        (sheet, guest),
        (0.0, guest),
        (0.0, 0.0),
        (host, 0.0),
        (host, sheet),
    ];
    Fold {
        outline: corners.map(DVec2::from).to_vec(),
        from: -p.width / 2.0,
        to: p.width / 2.0,
    }
}

/// Some brackets in their places.
struct Seated {
    placed: Vec<PlacedSteel>,
    /// The number of each of them, see [`FastenerGroup::lines`]. Those of the other side have their own.
    numbers: Vec<u32>,
    /// The leg of them that has the least wood behind it.
    least: Option<(ElementId, f64)>,
    /// The side of the guest that has none, as the two do not meet there any more.
    bare: Option<Face>,
}

fn brackets(bodies: &Bodies<'_>, p: &Bracket) -> Solve<Seated> {
    let sides = [
        Some((p.guest_face, 1.0, 0)),
        p.both.then_some((p.guest_face.opposite(), -1.0, MAX_GROUP)),
    ];
    let (own, other) = (bodies.body(p.guest), bodies.body(p.host));
    let own = (*own).as_ref().map_err(Clone::clone)?;
    let other = (*other).as_ref().map_err(Clone::clone)?;
    let mut placed = Vec::new();
    let mut numbers = Vec::new();
    let mut shares = Vec::new();
    let mut bare = Vec::new();
    for (face, sign, first) in sides.into_iter().flatten() {
        let corner = match Corner::of(bodies, (p.guest, face), (p.host, p.host_face)) {
            Ok(corner) => corner,
            Err(IssueKind::DoNotMeet) if p.both => {
                bare.push(face);
                continue;
            }
            Err(why) => return Err(why),
        };
        let count = f64::from(p.count);
        let spacing = p.spacing.unwrap_or(corner.length / count);
        for at in 0..p.count {
            let by = (f64::from(at) - (count - 1.0) / 2.0) * spacing + sign * p.offset;
            let middle = corner.middle + corner.along * by;
            let start = middle - corner.along * (p.width / 2.0);
            let width = corner.along * p.width;
            let on_guest = corner.host.out * p.leg_guest;
            let on_host = corner.guest.out * p.leg_host;
            shares.push((p.guest, seated(own, &corner.guest, start, width, on_guest)));
            shares.push((p.host, seated(other, &corner.host, start, width, on_host)));
            numbers.push(at.saturating_add(first));
            placed.push(PlacedSteel {
                kind: SteelKind::Bracket {
                    leg_guest: p.leg_guest,
                    leg_host: p.leg_host,
                    width: p.width,
                    sheet: p.sheet,
                    nails: p.nails,
                },
                frame: Frame::new(middle, corner.guest.out, corner.host.out)?,
                folds: vec![bracket_fold(p)],
                elements: vec![p.guest, p.host],
            });
        }
    }
    if placed.is_empty() {
        return Err(IssueKind::DoNotMeet);
    }
    Ok(Seated {
        placed,
        numbers,
        least: least_seated(&shares),
        bare: bare.pop(),
    })
}

pub(crate) fn bracket(bodies: &Bodies<'_>, p: &Bracket, target: ElementId) -> Solve<Contribution> {
    let found = brackets(bodies, p)?;
    let mut out = Contribution::default();
    if target == p.guest {
        let id = p.guest;
        let bare = found.bare.map(|side| IssueKind::BracketGone { id, side });
        out.warnings.extend(bare);
        out.warnings.extend(stands_out(found.least));
    }
    Ok(out)
}

impl Bracket {
    /// The middle of the corner it sits in, in the world.
    pub fn place(&self, model: &Model) -> Option<DVec3> {
        let (guest, host) = ((self.guest, self.guest_face), (self.host, self.host_face));
        let corner = Corner::of(&Bodies::new(model), guest, host);
        Some(corner.ok()?.middle)
    }
}

/// The two faces of these timbers between which a bracket has the most wood under both legs. Of equally good ones the
/// longest corner wins, then the first face. `wanted` is the side of the guest, if somebody chose it.
pub(crate) fn best_corner(
    model: &Model,
    like: &Bracket,
    wanted: Option<Face>,
) -> Solve<(Face, Face)> {
    const FACES: [Face; 6] = [
        Face::YMin,
        Face::YMax,
        Face::ZMin,
        Face::ZMax,
        Face::XMin,
        Face::XMax,
    ];
    let bodies = Bodies::new(model);
    let mut best: Option<((f64, f64), (Face, Face))> = None;
    let mut why = None;
    for guest_face in FACES {
        if wanted.is_some_and(|wanted| wanted != guest_face) {
            continue;
        }
        for host_face in FACES {
            let tried = Bracket {
                guest_face,
                host_face,
                count: 1,
                both: false,
                ..*like
            };
            let guest = (like.guest, guest_face);
            let corner = match Corner::of(&bodies, guest, (like.host, host_face)) {
                Ok(corner) => corner,
                Err(IssueKind::DoNotMeet | IssueKind::FacesNotSquare) => continue,
                // A sheet has no sides, a round timber no faces.
                Err(kind) => {
                    why = why.or(Some(kind));
                    continue;
                }
            };
            let least = brackets(&bodies, &tried)?.least;
            let rank = (least.map_or(0.0, |(_, share)| share), corner.length);
            let is_better = |(share, length): (f64, f64)| {
                rank.0 > share + 1e-6 || rank.0 > share - 1e-6 && rank.1 > length + 1e-6
            };
            if rank.0 > 0.0 && best.is_none_or(|(known, _)| is_better(known)) {
                best = Some((rank, (guest_face, host_face)));
            }
        }
    }
    let is_round = |kind: &IssueKind| matches!(kind, IssueKind::UnsupportedSection);
    best.map(|(_, faces)| faces)
        .ok_or(why.filter(is_round).unwrap_or(IssueKind::DoNotMeet))
}

/// The hangers and brackets of a joint in their places. `None` if they have none.
pub(crate) fn group(bodies: &Bodies<'_>, joint: &Joint) -> Option<FastenerGroup> {
    let of = |bodies: &Bodies<'_>| match &joint.params {
        JointParams::Hanger(p) => Some((vec![hung(bodies, p, false).ok()?.steel], vec![0])),
        JointParams::Bracket(p) => {
            let found = brackets(bodies, p).ok()?;
            Some((found.placed, found.numbers))
        }
        _ => None,
    };
    let (mut steel, lines) = match bodies.model.united(joint) {
        Cow::Borrowed(_) => of(bodies),
        Cow::Owned(whole) => of(&Bodies::new(&whole)),
    }?;
    if !joint.pieces.is_empty() {
        for one in &mut steel {
            one.elements = joint.elements();
        }
    }
    Some(FastenerGroup {
        joint: joint.id,
        shafts: Vec::new(),
        lines,
        plate: None,
        steel,
    })
}

/// The side of a timber that looks down the most, on which a hanger carries it.
pub(crate) fn lowest_side(element: &Element) -> Option<Face> {
    let beam = Beam::of(element)?;
    let faces = [Face::ZMin, Face::ZMax, Face::YMin, Face::YMax];
    let drop = |face: Face| -beam.frame.vector_to_world(face_plane(&beam, face).1).z;
    faces.into_iter().reduce(|best, face| {
        if drop(face) > drop(best) + 1e-9 {
            face
        } else {
            best
        }
    })
}
