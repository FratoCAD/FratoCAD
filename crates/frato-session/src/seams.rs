//! Where panels lie side by side in one plane, for what is put into the seams between them.

use frato_command::{CommandError, Message, plural};
use frato_geom::{Cut, DVec2, DVec3, Frame, Plane};
use frato_timber::wood::{NOTHING, meets, sides, wood};
use frato_timber::{Element, ElementId, JointId, JointParams, Kind, Model, Section};

use crate::braces::listed;
use crate::commands::{geometry_error, model_error, refused};
use crate::params::bad;

/// Panels that are further apart than this have no seam between them (mm).
pub(crate) const WIDEST_GAP: f64 = 20.0;
/// Edges that differ by less lie in one line (mm).
pub(crate) const TOLERANCE: f64 = 0.1;
/// Directions whose cosine is closer to one than this are the same.
const ALIGNED: f64 = 1e-9;
/// Most seams one command works on.
const MOST: usize = 1_000;

/// Where two panels meet, in the frame of the first one.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Seam {
    pub(crate) panels: [ElementId; 2],
    /// The line in the middle between both edges.
    pub(crate) from: DVec2,
    pub(crate) along: DVec2,
    pub(crate) length: f64,
    /// Half of the distance between the edges.
    pub(crate) half_gap: f64,
    /// What both panels have of the thickness.
    pub(crate) low: f64,
    pub(crate) high: f64,
    /// How far the panel that reaches less goes from its edge.
    pub(crate) room: f64,
}

/// The corners of a panel in the plane of another one, counter-clockwise, and from where to where it goes across it.
/// None if it does not lie in parallel.
fn seen_from(frame: &Frame, panel: &Element) -> Option<(Vec<DVec2>, f64, f64)> {
    let Kind::Panel { outline, thickness } = &panel.kind else {
        return None;
    };
    let up = frame.vector_to_local(panel.frame.z()).z;
    if up.abs() < 1.0 - ALIGNED {
        return None;
    }
    let to_plane = |at: &DVec2| {
        let at = panel.frame.point_to_world(at.extend(0.0));
        frame.point_to_local(at)
    };
    let level = frame.point_to_local(panel.frame.origin()).z;
    let other = level + up.signum() * thickness;
    let mut corners: Vec<DVec2> = outline
        .outer()
        .iter()
        .map(|at| to_plane(at).truncate())
        .collect();
    if area(&corners) < 0.0 {
        corners.reverse();
    }
    Some((corners, level.min(other), level.max(other)))
}

/// Of a polygon, positive if it goes counter-clockwise.
fn area(corners: &[DVec2]) -> f64 {
    let edges = corners.iter().zip(corners.iter().cycle().skip(1));
    edges.map(|(a, b)| a.perp_dot(*b)).sum::<f64>() / 2.0
}

/// All seams between two panels.
fn seams(model: &Model, a: ElementId, b: ElementId) -> Vec<Seam> {
    let found = || {
        let (first, second) = (model.element(a)?, model.element(b)?);
        let (own, own_low, own_high) = seen_from(&first.frame, first)?;
        let (other, low, high) = seen_from(&first.frame, second)?;
        let (low, high) = (low.max(own_low), high.min(own_high));
        if high - low < TOLERANCE {
            return None;
        }
        let edges = |corners: &[DVec2]| -> Vec<(DVec2, DVec2)> {
            let next = corners.iter().cycle().skip(1);
            corners.iter().copied().zip(next.copied()).collect()
        };
        let mut seams = Vec::new();
        for (from, to) in edges(&own) {
            let length = from.distance(to);
            if length < TOLERANCE {
                continue;
            }
            let along = (to - from) / length;
            let out = -along.perp();
            for (there, back) in edges(&other) {
                // It goes the other way round, as the wood is on the other side of it.
                let (start, end) = (along.dot(back - from), along.dot(there - from));
                let (near, far) = (out.dot(back - from), out.dot(there - from));
                let is_beside = (-TOLERANCE..=WIDEST_GAP).contains(&near);
                if start >= end || (near - far).abs() > TOLERANCE || !is_beside {
                    continue;
                }
                let (start, end) = (start.max(0.0), end.min(length));
                if end - start < TOLERANCE {
                    continue;
                }
                let depth = |corners: &[DVec2], way: DVec2, edge: f64| {
                    let depths = corners.iter().map(|at| edge - way.dot(*at - from));
                    depths.fold(0.0, f64::max)
                };
                seams.push(Seam {
                    panels: [a, b],
                    from: from + along * start + out * (near / 2.0),
                    along,
                    length: end - start,
                    half_gap: near.max(0.0) / 2.0,
                    low,
                    high,
                    room: depth(&own, out, 0.0).min(depth(&other, -out, -near)),
                });
            }
        }
        Some(seams)
    };
    found().unwrap_or_default()
}

/// All seams between any two of these, the longest one first: where several meet it goes through. In every one the panel
/// that is named earlier comes first. Also says between which of them there can be no `what`.
pub(crate) fn seams_among(
    model: &Model,
    ids: &[ElementId],
    what: &Message,
) -> Result<(Vec<Seam>, Vec<Message>), CommandError> {
    let mut found = Vec::new();
    for (at, a) in ids.iter().enumerate() {
        for b in ids.iter().skip(at + 1) {
            found.extend(seams(model, *a, *b));
        }
    }
    // Panels with a rebate have no seam between them any more.
    let known = rebated(model, ids).into_iter();
    let left = known.map(|(panels, why)| left_alone(model, panels, what, &why));
    let left: Vec<Message> = left.collect();
    if found.is_empty()
        && let Some(why) = left.first()
    {
        return Err(CommandError::Refused(why.clone()));
    }
    if found.is_empty() {
        return Err(refused(
            "No two of these are panels that lie side by side in one plane, at most 20 mm apart.",
            "Darunter sind keine zwei Platten, die in einer Ebene nebeneinander liegen, höchstens 20 mm auseinander.",
        ));
    }
    if found.len() > MOST {
        return Err(bad(
            "elements",
            format!("these have more than {MOST} seams; choose fewer"),
            format!("Das sind mehr als {MOST} Fugen; weniger Platten wählen"),
        ));
    }
    // Among those of the same length the first ones stay first.
    let rounded = |seam: &Seam| (seam.length / TOLERANCE).round();
    found.sort_by(|a, b| rounded(b).total_cmp(&rounded(a)));
    Ok((found, left))
}

/// What something in a seam takes up. The frame lies in the middle line of the seam, along it and square to the panels.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Lane {
    pub(crate) frame: Frame,
    /// Along the seam.
    pub(crate) from: f64,
    pub(crate) to: f64,
    /// Across the seam, in the plane of the panels.
    pub(crate) across: (f64, f64),
    /// In the thickness of the panels.
    pub(crate) levels: (f64, f64),
}

impl Lane {
    /// The lane as a timber.
    pub(crate) fn body(&self) -> Result<Element, CommandError> {
        let corner = DVec3::new(self.from, self.across.0, self.levels.0);
        let by = self.frame.vector_to_world(corner);
        let frame = self.frame.moved(by).map_err(geometry_error)?;
        let section = Section::Rect {
            width: self.across.1 - self.across.0,
            height: self.levels.1 - self.levels.0,
        };
        Element::beam(frame, section, self.to - self.from).map_err(model_error)
    }

    /// Ends it before another one that lies across its end, as at the corners where several panels meet, with `clearance`
    /// between them.
    pub(crate) fn end_before(&mut self, other: &Self, clearance: f64) {
        let to_other = |at: DVec3| other.frame.point_to_local(self.frame.point_to_world(at));
        let is_level = other.frame.z().dot(self.frame.z()).abs() > 1.0 - ALIGNED;
        let is_along = other.frame.x().dot(self.frame.x()).abs() > 1.0 - ALIGNED;
        if !is_level || is_along {
            return;
        }
        let level = |z: f64| to_other(DVec3::new(0.0, 0.0, z)).z;
        let (one, two) = (level(self.levels.0), level(self.levels.1));
        let reach = clearance - TOLERANCE;
        if one.max(two) <= other.levels.0 - reach || one.min(two) >= other.levels.1 + reach {
            return;
        }
        let (left, right) = self.across;
        let sides = [
            (self.from, left),
            (self.to, left),
            (self.to, right),
            (self.from, right),
        ];
        let mut common: Vec<DVec2> = sides
            .iter()
            .map(|(x, y)| to_other(DVec3::new(*x, *y, 0.0)).truncate())
            .collect();
        // What of it lies in the rectangle of the other one and the room around that.
        let bounds = [
            (DVec2::X, other.to + clearance),
            (-DVec2::X, clearance - other.from),
            (DVec2::Y, other.across.1 + clearance),
            (-DVec2::Y, clearance - other.across.0),
        ];
        for (way, limit) in bounds {
            common = behind(&common, way, limit);
        }
        if area(&common).abs() < TOLERANCE * TOLERANCE {
            return;
        }
        let along = common.iter().map(|at| {
            let world = other.frame.point_to_world(at.extend(0.0));
            self.frame.point_to_local(world).x
        });
        let (low, high) = along.fold((f64::MAX, f64::MIN), |(low, high), x| {
            (low.min(x), high.max(x))
        });
        if low - self.from < self.to - high {
            self.from = high;
        } else {
            self.to = low;
        }
    }
}

/// The timbers that are let into one of these panels, each with the joint that does it and its clearance.
fn let_in(model: &Model, panels: [ElementId; 2]) -> impl Iterator<Item = (JointId, f64, &Element)> {
    let notches = model.joints().filter_map(move |joint| match &joint.params {
        JointParams::Notch(notch)
            if joint.enabled && notch.hosts.iter().any(|id| panels.contains(id)) =>
        {
            Some((joint.id, notch))
        }
        _ => None,
    });
    notches.flat_map(move |(id, notch)| {
        let guests = notch.guests.iter().filter_map(|id| model.element(*id));
        let guests = guests.filter(|guest| matches!(guest.kind, Kind::Beam { .. }));
        guests.map(move |guest| (id, notch.clearance, guest))
    })
}

/// What lies in these panels already and across the end of a tongue: that one ends before it.
pub(crate) fn across_in(model: &Model, panels: [ElementId; 2]) -> Vec<Lane> {
    let lanes = let_in(model, panels).filter_map(|(_, _, guest)| match &guest.kind {
        Kind::Beam { section, length } => Some(Lane {
            frame: guest.frame,
            from: 0.0,
            to: *length,
            across: (0.0, section.width()),
            levels: (0.0, section.height()),
        }),
        Kind::Panel { .. } | Kind::Body(_) => None,
    });
    lanes.collect()
}

/// A timber that lies in a panel where something else is to go.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Blocker {
    pub(crate) joint: JointId,
    /// Whether it runs the same way as what is to go there.
    pub(crate) is_along: bool,
    /// How much of its thickness lies at the levels of that, from 0 to 1.
    pub(crate) share: f64,
}

/// The timbers in one of these panels where `body` is to go, with `clearance` around it.
pub(crate) fn in_the_way(
    model: &Model,
    panels: [ElementId; 2],
    body: &Element,
    clearance: f64,
) -> Vec<Blocker> {
    let mut found: Vec<Blocker> = Vec::new();
    for (joint, own, guest) in let_in(model, panels) {
        // Two grooves side by side need the clearance of both. A tongue that ends before another one keeps one.
        let is_along = guest.frame.x().dot(body.frame.x()).abs() > 1.0 - ALIGNED;
        let room = if is_along {
            own + clearance
        } else {
            own.max(clearance)
        };
        let is_known = found.iter().any(|known| known.joint == joint);
        if is_known || !meets(body, guest, (room - TOLERANCE / 10.0).max(0.0)) {
            continue;
        }
        found.push(Blocker {
            joint,
            is_along,
            share: share_of(body, guest),
        });
    }
    found
}

/// How much of the thickness of a timber lies between the lower and the upper side of another one.
fn share_of(body: &Element, guest: &Element) -> f64 {
    let (Kind::Beam { section: own, .. }, Kind::Beam { section, length }) =
        (&body.kind, &guest.kind)
    else {
        return 0.0;
    };
    let size = DVec3::new(*length, section.width(), section.height());
    let up = guest.frame.vector_to_local(body.frame.z());
    let middle = guest.frame.point_to_world(size / 2.0);
    let middle = body.frame.point_to_local(middle).z;
    let half = (up.abs() * size).element_sum() / 2.0;
    let common = (middle + half).min(own.height()) - (middle - half).max(0.0);
    common.max(0.0) / (2.0 * half).max(TOLERANCE)
}

/// Why something cannot go where these joints are already, and what helps.
pub(crate) fn blocked(there: &[Blocker], help: &Message) -> Message {
    let names = |more| {
        let names: Vec<String> = there.iter().map(|own| own.joint.to_string()).collect();
        listed(&names, more)
    };
    let (en, de) = (names("more"), names("weitere"));
    let (is, sits) = if there.len() == 1 {
        (
            format!("joint {en} is there already and would be cut through"),
            format!("dort sitzt schon die Verbindung {de}, sie würde zerschnitten"),
        )
    } else {
        (
            format!("joints {en} are there already and would be cut through"),
            format!("dort sitzen schon die Verbindungen {de}, sie würden zerschnitten"),
        )
    };
    Message::new(
        format!("{is}. {}.", help.en),
        format!("{sits}. {}.", help.de),
    )
}

/// The reasons of the first seams in one, and how many more there are.
pub(crate) fn first_of(left: &[Message]) -> Option<Message> {
    const SHOWN: usize = 4;
    let more = left.len().saturating_sub(SHOWN);
    let join = |pick: fn(&Message) -> &String, rest: String| {
        let mut all: Vec<&str> = left
            .iter()
            .take(SHOWN)
            .map(|own| pick(own).as_str())
            .collect();
        if more > 0 {
            all.push(&rest);
        }
        let ends = all.iter().map(|own| own.trim_end_matches('.'));
        ends.collect::<Vec<_>>().join(". ") + "."
    };
    (!left.is_empty()).then(|| {
        Message::new(
            join(
                |own| &own.en,
                format!("Nor at {more} more {}", plural(more, "seam", "seams")),
            ),
            join(
                |own| &own.de,
                format!(
                    "Ebenso wenig an {more} weiteren {}",
                    plural(more, "Fuge", "Fugen")
                ),
            ),
        )
    })
}

/// Two of these panels that overlap, each in the rebate of the other one. They have no seam any more.
pub(crate) fn rebated(model: &Model, ids: &[ElementId]) -> Vec<([ElementId; 2], Message)> {
    let mut found = Vec::new();
    for (at, a) in ids.iter().enumerate() {
        for b in ids.iter().skip(at + 1) {
            let (Some(first), Some(second)) = (model.element(*a), model.element(*b)) else {
                continue;
            };
            let is_panel = |own: &Element| matches!(own.kind, Kind::Panel { .. });
            if !is_panel(first) || !is_panel(second) || !meets(first, second, 0.0) {
                continue;
            }
            let own = cut_for(model, *a, second).zip(cut_for(model, *b, first));
            found.extend(own.map(|(one, two)| {
                let why = Message::new(
                    format!("they have a rebate already, joints {one} and {two}"),
                    format!("dort ist schon ein Falz, die Verbindungen {one} und {two}"),
                );
                ([*a, *b], why)
            }));
        }
    }
    found
}

/// The joint that takes wood from a panel where the other one lies.
fn cut_for(model: &Model, id: ElementId, other: &Element) -> Option<JointId> {
    let frame = model.element(id)?.frame;
    let part = model.part(id).ok()?;
    let mut cuts = part.cuts.iter().filter(|cut| {
        let joint = model.joint(cut.joint);
        joint.is_some_and(|joint| matches!(joint.params, JointParams::Recess(_)))
    });
    let own = cuts.find(|cut| taken_between(&cut.cut, &frame, other))?;
    Some(own.joint)
}

/// Whether a cut in one frame reaches into an element.
fn taken_between(cut: &Cut, frame: &Frame, other: &Element) -> bool {
    let Cut::Remove(shape) = cut else {
        return false;
    };
    let planes = sides(shape).0;
    let left = wood(other).and_then(|wood| {
        planes.iter().try_fold(wood, |wood, side| {
            let point = other.frame.point_to_local(frame.point_to_world(side.point));
            let away = other
                .frame
                .vector_to_local(frame.vector_to_world(side.away));
            wood.in_front(&Plane::new(point, away).ok()?)
        })
    });
    left.is_some_and(|left| left.volume() > NOTHING)
}

/// The part of a convex polygon that goes no further than `limit` in a direction.
fn behind(corners: &[DVec2], way: DVec2, limit: f64) -> Vec<DVec2> {
    let mut left = Vec::new();
    for (a, b) in corners.iter().zip(corners.iter().cycle().skip(1)) {
        let (at_a, at_b) = (way.dot(*a) - limit, way.dot(*b) - limit);
        if at_a <= 0.0 {
            left.push(*a);
        }
        if (at_a < 0.0 && at_b > 0.0) || (at_a > 0.0 && at_b < 0.0) {
            left.push(*a + (*b - *a) * (at_a / (at_a - at_b)));
        }
    }
    left
}

/// Tells of a seam that stays as it is.
pub(crate) fn left_alone(
    model: &Model,
    [a, b]: [ElementId; 2],
    what: &Message,
    why: &Message,
) -> Message {
    let (a, b) = (model.called(a), model.called(b));
    Message::new(
        format!("{} between {a} and {b}: {}", what.en, why.en),
        format!("{} zwischen {a} und {b}: {}", what.de, why.de),
    )
}
