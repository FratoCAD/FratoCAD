//! Joints between copied or mirrored elements and others that stayed where they are.
//!
//! A rafter that is copied along its purlin sits on the same purlin again, so it gets its birdsmouth
//! there too. The rule: imagine that the partner had been copied as well. If the partner itself, or
//! another element, lies just where that copy would be, it takes the place of the copy in the joint.
//! What lies there may be longer or shorter and may have been drawn from the other end; only the sides
//! that the joint uses have to be in the same planes.

use std::collections::{BTreeMap, BTreeSet};

use frato_geom::{DVec3, Frame};

use crate::element::{Element, ElementId, Kind, Section};
use crate::error::{ModelError, Result};
use crate::geometry::ALIGNED;
use crate::joint::{End, Face, Flip, Joint, JointId, JointParams, RidgeCut};
use crate::model::{Copies, Model, mirror_frame, turned};
use crate::part::IssueKind;
use crate::place::{Around, joint_place};

/// Sides closer than this lie in one plane, in millimetres.
const SAME_PLANE: f64 = 0.1;
/// A place may lie this much further from the partner than it did at the original.
const REACH: f64 = 1.0;
/// Partners other than the original one that are tried in one command. Beyond that, only the
/// original one is.
const MOST_TRIED: usize = 20_000_000;

/// How copies lie to what they were made from.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Spread {
    /// The k-th copy is shifted by k times this.
    Steps(DVec3),
    /// The k-th copy is turned by k times the angle about the axis through `centre`.
    Turns {
        centre: DVec3,
        axis: DVec3,
        angle: f64,
    },
    /// There is one, the mirror image in a plane.
    Mirror { point: DVec3, normal: DVec3 },
    /// There is one. It lies in the frame `to` as the original lies in `from`.
    Placed { from: Frame, to: Frame },
}

/// What became of the joints that reach out of the copied elements.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Outward {
    /// `(source, new one)`: made between a copy and an element that was not copied.
    pub made: Vec<(JointId, JointId)>,
    /// Joints of the originals that have no counterpart at a copy, once for each copy.
    pub lost: Vec<JointId>,
}

/// The image of the drawing at one of the copies.
#[derive(Clone, Copy)]
pub(crate) struct Image {
    spread: Spread,
    step: f64,
}

impl Image {
    /// At the copy with this number, counted from 1.
    pub fn at(spread: Spread, step: usize) -> Self {
        Self {
            spread,
            step: step as f64,
        }
    }

    pub fn point(&self, p: DVec3) -> DVec3 {
        match self.spread {
            Spread::Steps(by) => p + by * self.step,
            Spread::Turns { centre, .. } => centre + self.vector(p - centre),
            Spread::Mirror { point, .. } => point + self.vector(p - point),
            Spread::Placed { from, to } => to.point_to_world(from.point_to_local(p)),
        }
    }

    pub fn vector(&self, v: DVec3) -> DVec3 {
        match self.spread {
            Spread::Steps(_) => v,
            Spread::Turns { axis, angle, .. } => turned(v, axis, angle * self.step),
            Spread::Mirror { normal, .. } => {
                let n = normal.normalize_or_zero();
                v - n * (2.0 * n.dot(v))
            }
            Spread::Placed { from, to } => to.vector_to_world(from.vector_to_local(v)),
        }
    }

    pub fn frame(&self, element: &Element) -> Result<(Frame, Option<Flip>)> {
        Ok(match self.spread {
            Spread::Steps(by) => (element.frame.moved(by * self.step)?, None),
            Spread::Turns {
                centre,
                axis,
                angle,
            } => {
                let frame = element.frame.rotated(centre, axis, angle * self.step)?;
                (frame, None)
            }
            Spread::Mirror { .. } => {
                let (frame, flip) = mirror_frame(element, &|p| self.point(p), &|v| self.vector(v))?;
                (frame, Some(flip))
            }
            Spread::Placed { from, to } => (to.compose(&from.relative(&element.frame)?)?, None),
        })
    }

    /// The joint as it would be if all its elements had been copied.
    fn params(&self, params: &JointParams, flips: &BTreeMap<ElementId, Flip>) -> JointParams {
        let (point, vector) = (|p| self.point(p), |v| self.vector(v));
        match self.spread {
            Spread::Steps(_) | Spread::Turns { .. } | Spread::Placed { .. } => {
                params.transformed(&point, &vector)
            }
            Spread::Mirror { .. } => {
                params.mirrored(&|id| flips.get(&id).copied(), true, &point, &vector)
            }
        }
    }
}

/// An element that takes the place of another one's image.
struct StandIn {
    id: ElementId,
    frame: Frame,
    /// Where the frame of the image would be.
    image: Frame,
    /// To which axis of the stand-in, and which way along it, each axis of the image runs.
    axes: [(usize, bool); 3],
}

impl StandIn {
    fn face(&self, face: Face) -> Face {
        let (axis, is_far) = side_of(face);
        let (to, same_way) = self.axes.get(axis).copied().unwrap_or((axis, true));
        face_at(to, is_far == same_way)
    }

    fn end(&self, end: End) -> End {
        match self.axes {
            [(0, false), ..] => end.opposite(),
            _ => end,
        }
    }
}

/// The axis square to a face, and whether the face is the one at the far end of it.
fn side_of(face: Face) -> (usize, bool) {
    match face {
        Face::XMin => (0, false),
        Face::XMax => (0, true),
        Face::YMin => (1, false),
        Face::YMax => (1, true),
        Face::ZMin => (2, false),
        Face::ZMax => (2, true),
    }
}

fn face_at(axis: usize, is_far: bool) -> Face {
    match (axis, is_far) {
        (0, false) => Face::XMin,
        (0, true) => Face::XMax,
        (1, false) => Face::YMin,
        (1, true) => Face::YMax,
        (_, false) => Face::ZMin,
        (_, true) => Face::ZMax,
    }
}

/// The measures of an element along its three axes.
fn size(element: &Element) -> DVec3 {
    match &element.kind {
        Kind::Panel { thickness, .. } => DVec3::new(0.0, 0.0, *thickness),
        Kind::Beam { .. } | Kind::Body(_) => {
            let section = element.section();
            let (width, height) = section.map_or((0.0, 0.0), |s| (s.width(), s.height()));
            DVec3::new(element.length(), width, height)
        }
    }
}

/// Outward normal and a point of a face in the world.
fn plane(frame: &Frame, size: DVec3, face: Face) -> (DVec3, DVec3) {
    let (axis, is_far) = side_of(face);
    let unit = [DVec3::X, DVec3::Y, DVec3::Z];
    let along = unit.get(axis).copied().unwrap_or(DVec3::Z);
    if is_far {
        (
            frame.vector_to_world(along),
            frame.point_to_world(along * size),
        )
    } else {
        (-frame.vector_to_world(along), frame.origin())
    }
}

/// The sides of this partner that have to be where the joint expects them.
fn used_faces(params: &JointParams, partner: ElementId, kind: &Kind) -> Vec<Face> {
    match params {
        JointParams::Trim(p) if p.host == partner => vec![p.host_face],
        JointParams::Tenon(p) if p.host == partner => vec![p.host_face],
        JointParams::Step(p) if p.host == partner => vec![p.host_face],
        JointParams::Dovetail(p) if p.host == partner => vec![p.host_face, p.entry],
        JointParams::Hanger(p) if p.host == partner => vec![p.host_face],
        JointParams::Hanger(p) if p.guest == partner => vec![p.seat],
        JointParams::Bracket(p) if p.host == partner => vec![p.host_face],
        JointParams::Bracket(p) if p.guest == partner => vec![p.guest_face],
        JointParams::Birdsmouth(p) if p.purlin == partner => vec![p.seat, p.heel],
        _ if matches!(kind, Kind::Panel { .. }) => vec![Face::ZMin, Face::ZMax],
        _ => vec![Face::YMin, Face::YMax, Face::ZMin, Face::ZMax],
    }
}

/// The end of this partner that the joint works.
fn used_end(params: &JointParams, partner: ElementId) -> Option<End> {
    match params {
        JointParams::Trim(p) if p.guest == partner => Some(p.guest_end),
        JointParams::Tenon(p) if p.guest == partner => Some(p.guest_end),
        JointParams::Step(p) if p.guest == partner => Some(p.guest_end),
        JointParams::Dovetail(p) if p.guest == partner => Some(p.guest_end),
        JointParams::Hanger(p) if p.guest == partner => Some(p.guest_end),
        JointParams::Splice(p) if p.first == partner => Some(p.first_end),
        JointParams::Splice(p) if p.second == partner => Some(p.second_end),
        JointParams::Bridle(p) if p.first == partner => Some(p.first_end),
        JointParams::Bridle(p) if p.second == partner => Some(p.second_end),
        JointParams::RidgeCut(RidgeCut::Pair {
            first, first_end, ..
        }) if *first == partner => Some(*first_end),
        JointParams::RidgeCut(RidgeCut::Pair {
            second, second_end, ..
        }) if *second == partner => Some(*second_end),
        _ => None,
    }
}

/// How far a point lies past an end of an element, along its axis.
fn past(element: &Element, end: End, point: DVec3) -> f64 {
    let along = element.frame.point_to_local(point).x;
    match end {
        End::Start => -along,
        End::End => along - element.length(),
    }
}

/// Whether `other` can take the place of `partner`, whose image would lie in `image`.
fn stands_in(
    image: &Frame,
    partner: &Element,
    faces: &[Face],
    (id, other): (ElementId, &Element),
) -> Option<StandIn> {
    let is_alike = match (&partner.kind, &other.kind) {
        (Kind::Panel { .. }, Kind::Panel { .. }) => true,
        (Kind::Panel { .. }, _) | (_, Kind::Panel { .. }) => false,
        _ => {
            let round =
                |element: &Element| matches!(element.section(), Some(Section::Round { .. }));
            round(partner) == round(other)
        }
    };
    if !is_alike {
        return None;
    }
    let along = |axis: DVec3| {
        let local = other.frame.vector_to_local(axis).to_array();
        let parallel = local.iter().position(|share| share.abs() > ALIGNED)?;
        Some((parallel, local.get(parallel).copied()? > 0.0))
    };
    let z = along(image.z())?;
    let axes = match other.kind {
        // The outline of a panel can be turned in its plane.
        Kind::Panel { .. } if z.0 == 2 => [(0, true), (1, true), z],
        Kind::Panel { .. } => return None,
        _ => [along(image.x())?, along(image.y())?, z],
    };
    // Timbers have to run the same way, or one end to the other.
    if axes.first().is_none_or(|(axis, _)| *axis != 0) {
        return None;
    }
    let found = StandIn {
        id,
        frame: other.frame,
        image: *image,
        axes,
    };
    let fits = faces.iter().all(|face| {
        let (normal, at) = plane(image, size(partner), *face);
        let (_, there) = plane(&other.frame, size(other), found.face(*face));
        normal.dot(there - at).abs() <= SAME_PLANE
    });
    fits.then_some(found)
}

/// Puts the stand-ins and the copies in the place of the elements the joint had.
fn replaced(
    mut params: JointParams,
    copies: &BTreeMap<ElementId, ElementId>,
    others: &BTreeMap<ElementId, StandIn>,
) -> JointParams {
    let face = |id: ElementId, face: Face| others.get(&id).map_or(face, |other| other.face(face));
    let end = |id: ElementId, end: End| others.get(&id).map_or(end, |other| other.end(end));
    match &mut params {
        JointParams::Trim(p) => {
            p.guest_end = end(p.guest, p.guest_end);
            p.host_face = face(p.host, p.host_face);
        }
        JointParams::Tenon(p) => {
            p.guest_end = end(p.guest, p.guest_end);
            p.host_face = face(p.host, p.host_face);
            if let Some(StandIn { axes, .. }) = others.get(&p.guest) {
                let [_, y, z] = axes;
                let signed = |offset: f64, same_way: bool| if same_way { offset } else { -offset };
                let (offset_y, offset_z) = (signed(p.offset_y, y.1), signed(p.offset_z, z.1));
                if y.0 == 1 {
                    (p.offset_y, p.offset_z) = (offset_y, offset_z);
                } else {
                    (p.offset_y, p.offset_z) = (offset_z, offset_y);
                    std::mem::swap(&mut p.thickness, &mut p.width);
                }
            }
        }
        JointParams::Step(p) => {
            p.guest_end = end(p.guest, p.guest_end);
            p.host_face = face(p.host, p.host_face);
        }
        JointParams::Dovetail(p) => {
            p.guest_end = end(p.guest, p.guest_end);
            p.host_face = face(p.host, p.host_face);
            p.entry = face(p.host, p.entry);
        }
        JointParams::Hanger(p) => {
            p.guest_end = end(p.guest, p.guest_end);
            p.host_face = face(p.host, p.host_face);
            p.seat = face(p.guest, p.seat);
        }
        JointParams::Bracket(p) => {
            p.guest_face = face(p.guest, p.guest_face);
            p.host_face = face(p.host, p.host_face);
        }
        JointParams::Birdsmouth(p) => {
            p.seat = face(p.purlin, p.seat);
            p.heel = face(p.purlin, p.heel);
        }
        JointParams::RidgeCut(RidgeCut::Pair {
            first,
            first_end,
            second,
            second_end,
            ..
        }) => {
            *first_end = end(*first, *first_end);
            *second_end = end(*second, *second_end);
        }
        JointParams::Bridle(p) => {
            p.first_end = end(p.first, p.first_end);
            p.second_end = end(p.second, p.second_end);
        }
        JointParams::Splice(p) => {
            p.first_end = end(p.first, p.first_end);
            p.second_end = end(p.second, p.second_end);
            p.open = face(p.first, p.open);
        }
        JointParams::HalfLap(p) => {
            for id in [p.first, p.second] {
                p.opposite ^= end(id, End::Start) == End::End;
            }
        }
        JointParams::Fastener(p) => {
            // Its axes are given in the frame of the first timber.
            if let Some(other) = p.elements.first().and_then(|first| others.get(first)) {
                p.axes = p.axes.to_world(&other.image).to_local(&other.frame);
            }
        }
        JointParams::EndCut(_)
        | JointParams::PlaneCut(_)
        | JointParams::RidgeCut(RidgeCut::Plumb { .. })
        | JointParams::Notch(_)
        | JointParams::Recess(_)
        | JointParams::Head(_)
        | JointParams::EdgeProfile(_) => {}
        JointParams::Drilling(p) => {
            // At a timber that was not copied it is drilled anew: that one may be another.
            let anchor = p.anchor.take();
            p.anchor = anchor.filter(|anchor| copies.contains_key(&anchor.element()));
        }
    }
    let new_id = |id: ElementId| {
        let other = others.get(&id).map(|other| other.id);
        copies.get(&id).copied().or(other).unwrap_or(id)
    };
    params.remapped(&new_id)
}

/// How the sides of a timber lie after it went from one frame to the other about its own length, to the nearest quarter
/// of a turn. None if they lie as before, or if it is a panel, which has no other sides, that stands on edge now.
fn rolled(id: ElementId, before: &Element, frame: Frame) -> Option<StandIn> {
    let turned = frame.vector_to_local(before.frame.y());
    let angle = (-turned.z).atan2(turned.y);
    let quarters = (angle / std::f64::consts::FRAC_PI_2).round() as i32;
    let is_panel = matches!(before.kind, Kind::Panel { .. });
    let axes = match quarters.rem_euclid(4) {
        1 if !is_panel => [(0, true), (2, false), (1, true)],
        2 => [(0, true), (1, false), (2, false)],
        3 if !is_panel => [(0, true), (2, true), (1, false)],
        _ => return None,
    };
    Some(StandIn {
        id,
        frame,
        image: before.frame,
        axes,
    })
}

impl Model {
    /// Turns a part about its own length: `frame` is where it lies then. A joint names a side of it, and that is the one
    /// that lies there now, so a tenon in its underside stays in the underside. What is cut into it alone turns with it, and
    /// so do bores. Fasteners are for [`Model::settle`].
    pub fn roll_element(&mut self, id: ElementId, frame: Frame) -> Result<()> {
        let before = self.element(id).ok_or(ModelError::UnknownElement(id))?;
        let mut next = before.clone();
        next.frame = frame;
        let others: BTreeMap<_, _> = rolled(id, before, frame)
            .map(|part| (id, part))
            .into_iter()
            .collect();
        self.replace_element(id, next)?;
        if others.is_empty() {
            return Ok(());
        }
        let is_named = |joint: &&Joint| {
            !matches!(
                joint.params,
                JointParams::Fastener(_) | JointParams::Drilling(_)
            ) && joint.elements().contains(&id)
        };
        let changed: Vec<_> = self
            .joints()
            .filter(is_named)
            .map(|joint| {
                (
                    joint.id,
                    replaced(joint.params.clone(), &BTreeMap::new(), &others),
                )
            })
            .collect();
        for (joint, params) in changed {
            self.replace_joint(joint, params)?;
        }
        Ok(())
    }
}

/// Finds the counterparts of joints at a copy.
struct Search<'a> {
    /// The originals and their joints.
    before: &'a Model,
    /// The drawing with the copies.
    after: &'a Model,
    /// Elements that are no partners because they were copied just now.
    new: BTreeSet<ElementId>,
    eligible: &'a dyn Fn(ElementId) -> bool,
    tried: usize,
}

impl Search<'_> {
    /// The joint between the copies and what lies there of its other elements. `None` if one of them
    /// has no counterpart.
    fn counterpart(
        &mut self,
        joint: &Joint,
        copies: &BTreeMap<ElementId, ElementId>,
        image: &Image,
    ) -> Option<JointParams> {
        let mut own = joint.params.clone();
        if let JointParams::Notch(p) = &mut own
            && !p.guests.iter().any(|id| copies.contains_key(id))
        {
            // Those that are notched by the same timber and were not copied have their notch already.
            p.hosts.retain(|id| copies.contains_key(id));
        }
        let mut flips = BTreeMap::new();
        let mut frames = BTreeMap::new();
        for id in own.elements() {
            let (frame, flip) = image.frame(self.before.element(id)?).ok()?;
            flips.extend(flip.map(|flip| (id, flip)));
            frames.insert(id, frame);
        }
        let params = image.params(&own, &flips);
        let mut others = BTreeMap::new();
        for id in own.elements() {
            if !copies.contains_key(&id) {
                let there = frames.get(&id)?;
                others.insert(id, self.stand_in(&params, id, there, &own, copies, image)?);
            }
        }
        Some(replaced(params, copies, &others))
    }

    fn stand_in(
        &mut self,
        params: &JointParams,
        id: ElementId,
        frame: &Frame,
        own: &JointParams,
        copies: &BTreeMap<ElementId, ElementId>,
        image: &Image,
    ) -> Option<StandIn> {
        let partner = self.before.element(id)?;
        let faces = used_faces(params, id, &partner.kind);
        let around = Around::of(partner);
        let place = self.reference(own, &around, copies);
        let (there, reach) = (image.point(place), around.distance(place) + REACH);
        // A joint at an end needs an end there, not the middle of a timber.
        let end = used_end(params, id).map(|end| (end, past(partner, end, place)));
        let try_one = |id: ElementId, other: &Element| {
            if !(self.eligible)(id) {
                return None;
            }
            let found = stands_in(frame, partner, &faces, (id, other))?;
            let ends_there = end
                .is_none_or(|(end, by)| (past(other, found.end(end), there) - by).abs() <= REACH);
            (ends_there && Around::of(other).distance(there) <= reach).then_some(found)
        };
        if let Some(found) = self.after.element(id).and_then(|e| try_one(id, e)) {
            return Some(found);
        }
        for (other, element) in self.after.elements() {
            if self.tried >= MOST_TRIED {
                return None;
            }
            self.tried += 1;
            if other != id
                && !self.new.contains(&other)
                && let Some(found) = try_one(other, element)
            {
                return Some(found);
            }
        }
        None
    }

    /// A place that belongs to the joint and tells which part of a long partner is meant.
    fn reference(
        &self,
        params: &JointParams,
        partner: &Around,
        copies: &BTreeMap<ElementId, ElementId>,
    ) -> DVec3 {
        let near = |point: DVec3, direction: DVec3| {
            let along = direction.normalize_or_zero();
            point + along * along.dot(partner.middle - point)
        };
        let found = match params {
            JointParams::Drilling(p) => Some(near(p.origin, p.direction)),
            JointParams::Fastener(p) => {
                let axes = p.world_axes(self.before);
                axes.map(|axes| near(axes.start, axes.direction))
            }
            JointParams::Notch(p) => {
                let mut elements = p.hosts.iter().chain(&p.guests);
                let copied = elements.find(|id| copies.contains_key(id));
                let copied = copied.and_then(|id| self.before.element(*id));
                copied.map(|element| Around::of(element).nearest(partner.middle))
            }
            other => joint_place(self.before, other),
        };
        found.unwrap_or(partner.middle)
    }
}

/// The kinds of issues each joint has.
fn issues(model: &Model) -> BTreeMap<JointId, Vec<std::mem::Discriminant<IssueKind>>> {
    let mut found: BTreeMap<_, Vec<_>> = BTreeMap::new();
    for issue in model.issues() {
        let kind = std::mem::discriminant(&issue.kind);
        found.entry(issue.joint).or_default().push(kind);
    }
    found
}

impl Model {
    /// Joints that reach out of a set of elements: some of theirs are in it and some are not.
    fn reaching_out(&self, set: &BTreeSet<ElementId>) -> Vec<Joint> {
        let reaching = self.joints().filter(|joint| {
            let mut elements = joint.elements().into_iter();
            elements.any(|id| set.contains(&id)) && self.joint_among(joint, set).is_none()
        });
        reaching.cloned().collect()
    }

    /// Makes the joints between originals and elements that were not copied at the copies as well,
    /// wherever a partner lies there in the same way. A joint that would not fit there is not made.
    pub fn join_copies(&mut self, copies: &Copies, spread: Spread) -> Result<Outward> {
        self.join_images(copies, &|_| true, |step| Some(Image::at(spread, step)))
    }

    /// The same for the copies of [`Self::copy_each`].
    pub fn join_each(&mut self, copies: &Copies, spreads: &[Spread]) -> Result<Outward> {
        self.join_each_where(copies, spreads, &|_| true)
    }

    /// As in [Self::join_each], but only eligible partners may take the joint.
    pub fn join_each_where(
        &mut self,
        copies: &Copies,
        spreads: &[Spread],
        eligible: &dyn Fn(ElementId) -> bool,
    ) -> Result<Outward> {
        self.join_images(copies, eligible, |step| {
            let spread = spreads.get(step.checked_sub(1)?)?;
            Some(Image::at(*spread, 1))
        })
    }

    /// `image` tells how the copy with this number lies, counted from 1.
    fn join_images(
        &mut self,
        copies: &Copies,
        eligible: &dyn Fn(ElementId) -> bool,
        image: impl Fn(usize) -> Option<Image>,
    ) -> Result<Outward> {
        let sources: BTreeSet<ElementId> = copies.elements.iter().map(|(id, _)| *id).collect();
        let reaching = self.reaching_out(&sources);
        let mut outward = Outward::default();
        if reaching.is_empty() {
            return Ok(outward);
        }
        let mut wanted = Vec::new();
        let mut search = Search {
            before: self,
            after: self,
            eligible,
            new: copies.elements.iter().map(|(_, copy)| *copy).collect(),
            tried: 0,
        };
        for (step, chunk) in copies.elements.chunks(sources.len().max(1)).enumerate() {
            let copied: BTreeMap<ElementId, ElementId> = chunk.iter().copied().collect();
            let Some(image) = image(step + 1) else {
                continue;
            };
            for joint in &reaching {
                let own = joint.params.elements();
                let mut own = own.iter().filter_map(|id| copied.get(id));
                if own.any(|copy| self.element(*copy).is_none()) {
                    // The copy went again, as a stud does that only a corner needed.
                    continue;
                }
                match search.counterpart(joint, &copied, &image) {
                    Some(params) => wanted.push((joint, params)),
                    None => outward.lost.push(joint.id),
                }
            }
        }
        for (source, params) in wanted {
            let id = self.add_joint(params)?;
            self.set_joint_enabled(id, source.enabled)?;
            self.mark_strained(id, source.strained);
            self.set_drawn_left(id, source.drawn_left);
            outward.made.push((source.id, id));
        }
        // One that would not work there does not exist there.
        let issues = issues(self);
        let mut unfit = Vec::new();
        outward.made.retain(|(source, id)| {
            let known = issues.get(source).map_or(&[][..], Vec::as_slice);
            let found = issues.get(id).map_or(&[][..], Vec::as_slice);
            let fits = found.iter().all(|kind| known.contains(kind));
            if !fits {
                unfit.push((*source, *id));
            }
            fits
        });
        for (source, id) in unfit {
            self.remove_joint(id)?;
            outward.lost.push(source);
        }
        Ok(outward)
    }

    /// The same for elements that were mirrored where they are: joints to elements that stayed are
    /// made with what lies there now. Those that fit no more are left as they are and named in `lost`.
    /// `before` is the model before mirroring.
    pub fn rejoin_mirrored(
        &mut self,
        before: &Self,
        ids: &[ElementId],
        point: DVec3,
        normal: DVec3,
    ) -> Result<Outward> {
        let set: BTreeSet<ElementId> = ids.iter().copied().collect();
        let reaching = before.reaching_out(&set);
        let mut outward = Outward::default();
        if reaching.is_empty() {
            return Ok(outward);
        }
        let same: BTreeMap<ElementId, ElementId> = ids.iter().map(|id| (*id, *id)).collect();
        let image = Image::at(Spread::Mirror { point, normal }, 1);
        let mut search = Search {
            before,
            after: self,
            new: set,
            eligible: &|_| true,
            tried: 0,
        };
        // A bore stays with the timber in which it begins, mirrored or not.
        let stays = |joint: &&Joint| match &joint.params {
            JointParams::Drilling(p) => {
                let anchor = p.anchor.as_ref();
                anchor.is_some_and(|anchor| !same.contains_key(&anchor.element()))
            }
            _ => false,
        };
        let found: Vec<(JointId, JointParams)> = reaching
            .iter()
            .filter(|joint| !stays(joint))
            .filter_map(|joint| Some((joint.id, search.counterpart(joint, &same, &image)?)))
            .collect();
        let mut as_it_was = Vec::new();
        for (id, params) in found {
            as_it_was.push((id, self.replace_joint(id, params)?));
        }
        let known = issues(before);
        let now = issues(self);
        let fits = |now: &BTreeMap<JointId, Vec<_>>, id: JointId| {
            let known = known.get(&id).map_or(&[][..], Vec::as_slice);
            let found = now.get(&id).map_or(&[][..], Vec::as_slice);
            found.iter().all(|kind| known.contains(kind))
        };
        for (id, params) in as_it_was {
            if fits(&now, id) {
                outward.made.push((id, id));
            } else {
                self.replace_joint(id, params)?;
            }
        }
        let now = issues(self);
        let lost = reaching.iter().map(|joint| joint.id);
        outward.lost = lost.filter(|id| !fits(&now, *id)).collect();
        Ok(outward)
    }
}
