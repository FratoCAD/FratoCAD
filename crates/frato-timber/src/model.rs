use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use frato_geom::DVec3;
use serde::{Deserialize, Serialize};

use crate::body::{Body, StoredShape};
use crate::bound::Binding;
use crate::copies::{Image, Spread};
use crate::element::{Element, ElementId, Kind};
use crate::error::{ModelError, Result, limits};
use crate::fastener::{Bodies, Fastener, FastenerGroup};
use crate::joint::{Flip, Joint, JointId, JointParams};
use crate::part::{IssueKind, JointIssue, Part, PartCut};
use crate::solve::{birdsmouth_seat, solve};
use crate::spans::Line;
use crate::steel;
use frato_geom::{Frame, OutlineWork, Shape};

/// New states of some elements, ready to be stored.
type Changes = Vec<(ElementId, Element)>;

/// A joint that would make a body longer by less than this only rounds differently, in millimetres.
const LEAST_GROWTH: f64 = 0.01;
/// Most copies one copy command may make.
pub const MAX_COPIES: usize = 10_000;
/// Most parts and joints that one copy command may make, all copies together.
pub const MAX_NEW: usize = 100_000;

/// What `remove_element` took out.
#[derive(Debug, Clone, PartialEq)]
pub struct Removed {
    pub element: Element,
    /// The joints that referred to the element, which went with it.
    pub joints: Vec<Joint>,
    /// Those that go on in their other timbers, as they were before.
    pub reduced: Vec<Joint>,
}

/// What `copy_elements` made, in order: all of the first copy, then all of the second, and so on.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Copies {
    /// `(source, copy)`.
    pub elements: Vec<(ElementId, ElementId)>,
    /// `(source, copy)`.
    pub joints: Vec<(JointId, JointId)>,
}

/// The whole timber model. Every operation either succeeds completely or leaves it unchanged.
///
/// Decision: ids come from counters that only grow, so a removed number is never given out again,
/// not even after saving and loading. The file stores the counters; the file format around the model
/// carries the version.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "RawModel", into = "RawModel")]
pub struct Model {
    next_element: u64,
    next_joint: u64,
    elements: BTreeMap<ElementId, Arc<Element>>,
    joints: BTreeMap<JointId, Arc<Joint>>,
    /// Bores whose anchor in the file was of no use, until somebody asks for them.
    mended: Vec<JointId>,
    /// Joints whose stop in the file did not fit them, until somebody asks for them.
    unstopped: Vec<JointId>,
}

#[derive(Serialize, Deserialize)]
struct RawModel {
    next_element: u64,
    next_joint: u64,
    elements: Vec<(ElementId, Element)>,
    /// The shapes of the bodies among the elements.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    shapes: Vec<StoredShape>,
    joints: Vec<Joint>,
}

impl From<Model> for RawModel {
    fn from(model: Model) -> Self {
        Self {
            next_element: model.next_element,
            next_joint: model.next_joint,
            shapes: StoredShape::collect(model.elements()),
            elements: model
                .elements
                .into_iter()
                .map(|(id, element)| (id, Arc::unwrap_or_clone(element)))
                .collect(),
            joints: model
                .joints
                .into_values()
                .map(Arc::unwrap_or_clone)
                .collect(),
        }
    }
}

impl TryFrom<RawModel> for Model {
    type Error = ModelError;

    fn try_from(mut raw: RawModel) -> Result<Self> {
        StoredShape::hand_out(raw.shapes, &mut raw.elements);
        let mut model = Self {
            next_element: raw.next_element,
            next_joint: raw.next_joint,
            elements: BTreeMap::new(),
            joints: BTreeMap::new(),
            mended: Vec::new(),
            unstopped: Vec::new(),
        };
        let mut work = OutlineWork::default();
        for (id, mut element) in raw.elements {
            element.validate()?;
            element.check_outline(&mut work)?;
            if id.0 >= raw.next_element || model.elements.insert(id, Arc::new(element)).is_some() {
                return Err(ModelError::Inconsistent("element ids"));
            }
        }
        for mut joint in raw.joints {
            if let JointParams::Drilling(bore) = &mut joint.params
                && !bore.has_sound_anchor()
            {
                bore.anchor = None;
                model.mended.push(joint.id);
            }
            // Where the joint is does not hang on its stop: without one it stays there.
            if !joint.stop_fits() {
                joint.bound = None;
                model.unstopped.push(joint.id);
            }
            joint.validate()?;
            let known = joint
                .elements()
                .iter()
                .all(|e| model.elements.contains_key(e));
            if !known {
                return Err(ModelError::Inconsistent("a joint names a missing element"));
            }
            if joint.id.0 >= raw.next_joint
                || model.joints.insert(joint.id, Arc::new(joint)).is_some()
            {
                return Err(ModelError::Inconsistent("joint ids"));
            }
        }
        model.place_bores()?;
        Ok(model)
    }
}

impl Default for Model {
    fn default() -> Self {
        Self::new()
    }
}

/// The direction turned about an axis, counter-clockwise seen against it.
pub(crate) fn turned(v: DVec3, axis: DVec3, angle: f64) -> DVec3 {
    let (unit, (s, c)) = (axis.normalize_or_zero(), angle.sin_cos());
    v * c + unit.cross(v) * s + unit * (unit.dot(v) * (1.0 - c))
}

fn next_id(counter: &mut u64) -> Result<u64> {
    let id = *counter;
    *counter = id.checked_add(1).ok_or(ModelError::IdsExhausted)?;
    Ok(id)
}

impl Model {
    pub fn new() -> Self {
        Self {
            next_element: 1,
            next_joint: 1,
            elements: BTreeMap::new(),
            joints: BTreeMap::new(),
            mended: Vec::new(),
            unstopped: Vec::new(),
        }
    }

    /// Only these elements, to work out something about them.
    pub(crate) fn of(elements: impl Iterator<Item = (ElementId, Element)>) -> Self {
        Self {
            elements: elements.map(|(id, own)| (id, Arc::new(own))).collect(),
            ..Self::new()
        }
    }

    /// The bores of a file whose anchor was of no use and was made anew from their places in the world.
    pub fn take_mended(&mut self) -> Vec<JointId> {
        std::mem::take(&mut self.mended)
    }

    /// The joints of a file that lost a stop that did not fit them.
    pub fn take_unstopped(&mut self) -> Vec<JointId> {
        std::mem::take(&mut self.unstopped)
    }

    pub fn element(&self, id: ElementId) -> Option<&Element> {
        self.elements.get(&id).map(AsRef::as_ref)
    }

    /// What messages call the element: `#8 Rafter`, or `#8` if it has no name or does not exist.
    pub fn called(&self, id: ElementId) -> String {
        let name = self.element(id).map(|element| &element.attributes.name);
        id.with_name(name.map_or("", String::as_str))
    }

    pub fn joint(&self, id: JointId) -> Option<&Joint> {
        self.joints.get(&id).map(AsRef::as_ref)
    }

    /// In id order.
    pub fn elements(&self) -> impl Iterator<Item = (ElementId, &Element)> {
        self.elements.iter().map(|(id, e)| (*id, e.as_ref()))
    }

    /// In id order.
    pub fn joints(&self) -> impl Iterator<Item = &Joint> {
        self.joints.values().map(AsRef::as_ref)
    }

    pub fn add_element(&mut self, element: Element) -> Result<ElementId> {
        element.validate()?;
        let mut counter = self.next_element;
        let id = ElementId(next_id(&mut counter)?);
        self.next_element = counter;
        self.elements.insert(id, Arc::new(element));
        Ok(id)
    }

    /// Removes the element and every joint that refers to it. A joint that has another piece of the same timber goes on
    /// there, and one through many timbers, as a row of bores, in those that are left.
    pub fn remove_element(&mut self, id: ElementId) -> Result<Removed> {
        let element = self.elements.get(&id).cloned();
        let element = element.ok_or(ModelError::UnknownElement(id))?;
        let (mut next, mut joints, mut reduced) = (Vec::new(), Vec::new(), Vec::new());
        let bodies = Bodies::new(self);
        for joint in self.joints() {
            if !joint.elements().contains(&id) {
                continue;
            }
            if let Some(rest) = joint.within(&|other| other != id) {
                next.push(rest);
            } else if let Some(rest) = joint.without(id, &bodies) {
                reduced.push((joint.clone(), rest));
            } else {
                joints.push(joint.clone());
            }
        }
        drop(bodies);
        let (pegs, reduced): (Vec<_>, Vec<_>) = reduced
            .into_iter()
            .partition(|(own, _)| self.is_peg_of(own, &joints));
        joints.extend(pegs.into_iter().map(|(peg, _)| peg));
        for joint in &joints {
            self.joints.remove(&joint.id);
        }
        let (reduced, rests): (Vec<_>, Vec<_>) = reduced.into_iter().unzip();
        for rest in next.into_iter().chain(rests) {
            self.joints.insert(rest.id, Arc::new(rest));
        }
        self.elements.remove(&id);
        Ok(Removed {
            element: Arc::unwrap_or_clone(element),
            joints,
            reduced,
        })
    }

    /// Swaps the element for another one and returns the old one. Joints stay; if they no longer
    /// fit they show up as issues.
    pub fn replace_element(&mut self, id: ElementId, element: Element) -> Result<Element> {
        element.validate()?;
        let slot = self
            .elements
            .get_mut(&id)
            .ok_or(ModelError::UnknownElement(id))?;
        Ok(Arc::unwrap_or_clone(std::mem::replace(
            slot,
            Arc::new(element),
        )))
    }

    fn selection(&self, ids: &[ElementId]) -> Result<BTreeSet<ElementId>> {
        if ids.is_empty() {
            return Err(ModelError::Invalid("nothing is selected"));
        }
        if let Some(missing) = ids.iter().find(|id| !self.elements.contains_key(id)) {
            return Err(ModelError::UnknownElement(*missing));
        }
        Ok(ids.iter().copied().collect())
    }

    pub fn move_elements(&mut self, ids: &[ElementId], by: DVec3) -> Result<()> {
        let set = self.selection(ids)?;
        let moved = self.transform(&set, |frame| Ok(frame.moved(by)?))?;
        self.commit(moved);
        Ok(())
    }

    /// Turns the elements about the axis through `centre`, counter-clockwise seen against `axis`.
    pub fn rotate_elements(
        &mut self,
        ids: &[ElementId],
        centre: DVec3,
        axis: DVec3,
        angle: f64,
    ) -> Result<()> {
        let set = self.selection(ids)?;
        if !axis.is_finite() || axis.length() < 1e-12 {
            return Err(ModelError::Geometry(frato_geom::GeomError::DegenerateFrame));
        }
        let moved = self.transform(&set, |frame| Ok(frame.rotated(centre, axis, angle)?))?;
        self.commit(moved);
        Ok(())
    }

    /// Puts the elements where they lie in the frame `to` as they lay in `from`.
    pub fn place_elements(&mut self, ids: &[ElementId], from: &Frame, to: &Frame) -> Result<()> {
        let set = self.selection(ids)?;
        let moved = self.transform(&set, |frame| Ok(to.compose(&from.relative(frame)?)?))?;
        self.commit(moved);
        Ok(())
    }

    fn transform(
        &self,
        set: &BTreeSet<ElementId>,
        on_frame: impl Fn(&Frame) -> Result<Frame>,
    ) -> Result<Changes> {
        let mut elements = Vec::new();
        for id in set {
            let mut element = self
                .elements
                .get(id)
                .map(|e| Element::clone(e))
                .ok_or(ModelError::UnknownElement(*id))?;
            element.frame = on_frame(&element.frame)?;
            element.validate()?;
            elements.push((*id, element));
        }
        Ok(elements)
    }

    fn commit(&mut self, elements: Changes) {
        self.elements
            .extend(elements.into_iter().map(|(id, e)| (id, Arc::new(e))));
    }

    /// Makes `count` copies, the k-th shifted by `k * spacing`. Joints whose elements are all in
    /// the selection are copied with them, each between the copies of its elements.
    pub fn copy_elements(
        &mut self,
        ids: &[ElementId],
        spacing: DVec3,
        count: usize,
    ) -> Result<Copies> {
        self.copy_spread(ids, Spread::Steps(spacing), count)
    }

    /// The same for copies that lie to the originals in any of the ways of [`Spread`]. There is only one
    /// mirror image, whatever the count.
    pub fn copy_spread(
        &mut self,
        ids: &[ElementId],
        spread: Spread,
        count: usize,
    ) -> Result<Copies> {
        if let Spread::Mirror { point, normal } = spread {
            return self.mirror_elements(ids, point, normal, true);
        }
        let images = (1..=count.min(MAX_COPIES)).map(|step| Image::at(spread, step));
        self.copy_images(ids, images, count)
    }

    /// Makes one copy for each of these, the first one of its [`Spread`]. A mirror image is none of them.
    pub fn copy_each(&mut self, ids: &[ElementId], spreads: &[Spread]) -> Result<Copies> {
        let images = spreads.iter().map(|spread| Image::at(*spread, 1));
        self.copy_images(ids, images, spreads.len())
    }

    fn copy_images(
        &mut self,
        ids: &[ElementId],
        images: impl Iterator<Item = Image>,
        count: usize,
    ) -> Result<Copies> {
        let set = self.selection(ids)?;
        if count == 0 || count > MAX_COPIES {
            return Err(limits(
                "count",
                count as f64,
                (1.0, MAX_COPIES as f64),
                false,
            ));
        }
        let inside: Vec<Joint> = self
            .joints()
            .filter_map(|joint| self.joint_among(joint, &set))
            .collect();
        let made = (set.len() + inside.len()).saturating_mul(count);
        if made > MAX_NEW {
            return Err(ModelError::TooManyNew {
                made,
                most: MAX_NEW,
            });
        }
        let mut next_element = self.next_element;
        let mut next_joint = self.next_joint;
        let mut new_elements = BTreeMap::new();
        let mut new_joints = BTreeMap::new();
        let mut report = Copies::default();
        for image in images {
            let mut mapping = BTreeMap::new();
            for id in &set {
                let mut element = self
                    .elements
                    .get(id)
                    .map(|e| Element::clone(e))
                    .ok_or(ModelError::UnknownElement(*id))?;
                (element.frame, _) = image.frame(&element)?;
                element.validate()?;
                let copy = ElementId(next_id(&mut next_element)?);
                mapping.insert(*id, copy);
                new_elements.insert(copy, Arc::new(element));
                report.elements.push((*id, copy));
            }
            for joint in &inside {
                let map = |e: ElementId| mapping.get(&e).copied().unwrap_or(e);
                let mut copy = joint.remapped(&map);
                let (point, vector) = (|p| image.point(p), |v| image.vector(v));
                copy.params = copy.params.transformed(&point, &vector);
                copy.validate()?;
                let id = JointId(next_id(&mut next_joint)?);
                copy.id = id;
                new_joints.insert(id, Arc::new(copy));
                report.joints.push((joint.id, id));
            }
        }
        self.next_element = next_element;
        self.next_joint = next_joint;
        self.elements.extend(new_elements);
        self.joints.extend(new_joints);
        Ok(report)
    }

    /// These elements alone, under their numbers, and the joints whose timbers are all among them. A joint keeps
    /// those pieces of a split timber that are.
    #[must_use]
    pub fn only(&self, ids: &BTreeSet<ElementId>) -> Self {
        let elements = self.elements.iter().filter(|(id, _)| ids.contains(id));
        let joints = self.joints().filter_map(|joint| {
            let own = self.joint_among(joint, ids)?;
            Some((joint.id, Arc::new(own)))
        });
        Self {
            next_element: self.next_element,
            next_joint: self.next_joint,
            elements: elements.map(|(id, own)| (*id, Arc::clone(own))).collect(),
            joints: joints.collect(),
            mended: Vec::new(),
            unstopped: Vec::new(),
        }
    }

    /// Takes in all that another model holds, where it lies there, under new numbers. The answer pairs its
    /// numbers with the new ones.
    pub fn take_in(&mut self, other: &Self) -> Result<Copies> {
        let made = other.elements.len() + other.joints.len();
        if made > MAX_NEW {
            return Err(ModelError::TooManyNew {
                made,
                most: MAX_NEW,
            });
        }
        let mut next_element = self.next_element;
        let mut next_joint = self.next_joint;
        let mut numbers = BTreeMap::new();
        let mut elements = Vec::with_capacity(other.elements.len());
        for (id, element) in &other.elements {
            let new = ElementId(next_id(&mut next_element)?);
            numbers.insert(*id, new);
            elements.push((new, Arc::clone(element)));
        }
        let mut report = Copies {
            elements: numbers.iter().map(|(id, new)| (*id, *new)).collect(),
            joints: Vec::with_capacity(other.joints.len()),
        };
        let mut joints = Vec::with_capacity(other.joints.len());
        for joint in other.joints.values() {
            let mut own = joint.elements().into_iter();
            if let Some(missing) = own.find(|id| !numbers.contains_key(id)) {
                return Err(ModelError::UnknownElement(missing));
            }
            let id = JointId(next_id(&mut next_joint)?);
            let mut new = joint.remapped(&|id| numbers.get(&id).copied().unwrap_or(id));
            new.id = id;
            joints.push((id, Arc::new(new)));
            report.joints.push((joint.id, id));
        }
        self.next_element = next_element;
        self.next_joint = next_joint;
        self.elements.extend(elements);
        self.joints.extend(joints);
        Ok(report)
    }

    /// Mirrors the elements in the plane through `point` with the given normal. With `copy` the
    /// originals stay and the mirror images are new elements; otherwise the elements are mirrored
    /// where they are. Joints whose elements are all mirrored are mirrored with them (copied, with
    /// `copy`); joints that reach out of the selection stay and are adapted element by element.
    pub fn mirror_elements(
        &mut self,
        ids: &[ElementId],
        point: DVec3,
        normal: DVec3,
        copy: bool,
    ) -> Result<Copies> {
        let set = self.selection(ids)?;
        if !point.is_finite() || !normal.is_finite() || normal.length() < 1e-12 {
            return Err(ModelError::Geometry(frato_geom::GeomError::DegenerateFrame));
        }
        let n = normal.normalize();
        let at = move |p: DVec3| p - n * (2.0 * n.dot(p - point));
        let along = move |v: DVec3| v - n * (2.0 * n.dot(v));
        let mut images = BTreeMap::new();
        let mut flips = BTreeMap::new();
        for id in &set {
            let mut element = self
                .elements
                .get(id)
                .map(|e| Element::clone(e))
                .ok_or(ModelError::UnknownElement(*id))?;
            let (frame, flip) = mirror_frame(&element, &at, &along)?;
            element.frame = frame;
            if let Kind::Body(body) = &mut element.kind {
                *body = body.mirrored(flip)?;
            }
            element.validate()?;
            flips.insert(*id, flip);
            images.insert(*id, element);
        }
        let flip_of = |id: ElementId| flips.get(&id).copied();
        let mut report = Copies::default();
        let mut next_element = self.next_element;
        let mut next_joint = self.next_joint;
        let mut new_elements = BTreeMap::new();
        let mut new_joints = BTreeMap::new();
        let mut mapping = BTreeMap::new();
        for (id, element) in images {
            let target = if copy {
                ElementId(next_id(&mut next_element)?)
            } else {
                id
            };
            mapping.insert(id, target);
            report.elements.push((id, target));
            new_elements.insert(target, Arc::new(element));
        }
        for joint in self.joints.values() {
            let touched = joint.elements();
            let mirrored = if copy {
                self.joint_among(joint, &set)
            } else {
                joint.within(&|e| set.contains(&e))
            };
            // One that has some of its pieces on either side stays with those on the side of its first timber.
            let is_first = touched.first().is_some_and(|e| set.contains(e));
            let mut next = match mirrored {
                Some(all) if copy || is_first => all,
                _ if copy || !touched.iter().any(|e| set.contains(e)) => continue,
                _ => {
                    let stays = joint.within(&|e| set.contains(&e) == is_first);
                    stays.unwrap_or_else(|| Joint::clone(joint))
                }
            };
            let named = next.params.elements();
            let inside = named.iter().all(|e| set.contains(e));
            next.params = next.params.mirrored(&flip_of, inside, &at, &along);
            if copy {
                next = next.remapped(&|e| mapping.get(&e).copied().unwrap_or(e));
                next.id = JointId(next_id(&mut next_joint)?);
            }
            next.validate()?;
            report.joints.push((joint.id, next.id));
            new_joints.insert(next.id, Arc::new(next));
        }
        self.next_element = next_element;
        self.next_joint = next_joint;
        self.elements.extend(new_elements);
        self.joints.extend(new_joints);
        Ok(report)
    }

    /// Adds a joint, enabled. Every element it names must exist.
    pub fn add_joint(&mut self, params: JointParams) -> Result<JointId> {
        self.check_joint(&params)?;
        let params = self.anchored(params, &Bodies::new(self));
        let mut counter = self.next_joint;
        let id = JointId(next_id(&mut counter)?);
        self.next_joint = counter;
        self.joints.insert(
            id,
            Arc::new(Joint {
                id,
                enabled: true,
                params,
                pieces: Vec::new(),
                strained: false,
                drawn_left: None,
                sawn_guests: false,
                bound: None,
            }),
        );
        Ok(id)
    }

    /// Like the reader, but without repairing a stop first. Includes further
    /// pieces, even on a disabled joint. Does not solve the joint.
    pub fn check_joint_record(&self, joint: &Joint) -> Result<()> {
        joint.validate()?;
        for id in joint.elements() {
            if !self.elements.contains_key(&id) {
                return Err(ModelError::UnknownElement(id));
            }
        }
        Ok(())
    }

    fn check_joint(&self, params: &JointParams) -> Result<()> {
        params.validate()?;
        match params
            .elements()
            .iter()
            .find(|e| !self.elements.contains_key(e))
        {
            Some(missing) => Err(ModelError::UnknownElement(*missing)),
            None => Ok(()),
        }
    }

    pub fn remove_joint(&mut self, id: JointId) -> Result<Joint> {
        self.joints
            .remove(&id)
            .map(Arc::unwrap_or_clone)
            .ok_or(ModelError::UnknownJoint(id))
    }

    /// Replaces the parameters of a joint and returns the old ones. Further pieces of timbers that it does not name any
    /// more go.
    pub fn replace_joint(&mut self, id: JointId, params: JointParams) -> Result<JointParams> {
        self.check_joint(&params)?;
        let params = self.anchored(params, &Bodies::new(self));
        let joint = self
            .joints
            .get_mut(&id)
            .ok_or(ModelError::UnknownJoint(id))?;
        let mut next = Joint::clone(joint);
        let old = std::mem::replace(&mut next.params, params);
        *joint = Arc::new(next.tidied());
        Ok(old)
    }

    /// Puts a joint that went back under its own number.
    pub fn put_back_joint(&mut self, joint: Joint) -> Result<()> {
        self.check_joint(&joint.params)?;
        if joint.id.0 >= self.next_joint || self.joints.contains_key(&joint.id) {
            return Err(ModelError::UnknownJoint(joint.id));
        }
        self.joints.insert(joint.id, Arc::new(joint.tidied()));
        Ok(())
    }

    /// Gives a joint other timbers and pieces of timbers.
    pub fn rename_joint(&mut self, joint: Joint) -> Result<()> {
        joint.validate()?;
        let mut pieces = joint.pieces.iter().map(|piece| piece.id);
        if let Some(missing) = pieces.find(|id| !self.elements.contains_key(id)) {
            return Err(ModelError::UnknownElement(missing));
        }
        let (id, pieces) = (joint.id, joint.pieces);
        self.replace_joint(id, joint.params)?;
        if let Some(joint) = self.joints.get_mut(&id).filter(|own| own.pieces != pieces) {
            Arc::make_mut(joint).pieces = pieces;
        }
        Ok(())
    }

    pub fn set_joint_enabled(&mut self, id: JointId, enabled: bool) -> Result<()> {
        self.joints
            .get_mut(&id)
            .map(Arc::make_mut)
            .ok_or(ModelError::UnknownJoint(id))?
            .enabled = enabled;
        Ok(())
    }

    /// The blank of a beam, from the first to the last point left by its end cuts.
    pub fn sawn_blank(&self, id: ElementId) -> Option<Element> {
        crate::solve::sawn_guest(&Bodies::new(self), id, self.element(id)?)
    }

    /// Size a construction's notch to the sawn length of its guests.
    pub fn use_sawn_length(&mut self, id: JointId) {
        if let Some(joint) = self.joints.get_mut(&id)
            && matches!(joint.params, JointParams::Notch(_))
            && !joint.sawn_guests
        {
            Arc::make_mut(joint).sawn_guests = true;
        }
    }

    pub fn set_bound(&mut self, id: JointId, bound: Option<Binding>) {
        let joint = self.joints.get_mut(&id);
        if let Some(joint) = joint.filter(|joint| joint.bound != bound) {
            let next = Joint {
                bound,
                ..Joint::clone(joint)
            };
            *joint = Arc::new(next.tidied());
        }
    }

    pub(crate) fn mark_strained(&mut self, id: JointId, strained: bool) {
        let joint = self.joints.get_mut(&id);
        if let Some(joint) = joint.filter(|joint| joint.strained != strained) {
            Arc::make_mut(joint).strained = strained;
        }
    }

    pub(crate) fn set_drawn_left(&mut self, id: JointId, drawn_left: Option<f64>) {
        let joint = self.joints.get_mut(&id);
        if let Some(joint) = joint.filter(|joint| joint.drawn_left != drawn_left) {
            Arc::make_mut(joint).drawn_left = drawn_left;
        }
    }

    /// How deep the notch of a birdsmouth is, square to the side of the rafter that sits.
    pub fn birdsmouth_depth(&self, id: JointId) -> Option<f64> {
        match &self.joint(id)?.params {
            JointParams::Birdsmouth(p) => birdsmouth_seat(self, p).ok().map(|seat| seat.depth),
            _ => None,
        }
    }

    /// Keeps the fasteners that `id` carries where they are in the world after its own frame was
    /// changed from `before`, for example because it was made longer at its start.
    pub fn hold_fasteners(&mut self, id: ElementId, before: &Frame) {
        let Some(now) = self
            .element(id)
            .map(|e| e.frame)
            .filter(|now| now != before)
        else {
            return;
        };
        for joint in self.joints.values_mut() {
            if let JointParams::Fastener(p) = &joint.params
                && p.elements.first() == Some(&id)
            {
                let axes = p.axes.to_world(before).to_local(&now);
                if let JointParams::Fastener(p) = &mut Arc::make_mut(joint).params {
                    p.axes = axes;
                }
            }
        }
    }

    /// The fasteners of all enabled joints in their places, in joint order. Those that go through
    /// no timber are left out.
    pub fn fasteners(&self) -> Vec<FastenerGroup> {
        self.groups(&Bodies::new(self))
    }

    fn groups(&self, bodies: &Bodies<'_>) -> Vec<FastenerGroup> {
        self.joints()
            .filter(|joint| joint.enabled)
            .filter_map(|joint| match &joint.params {
                JointParams::Fastener(p) => bodies.group(joint.id, p),
                _ => steel::group(bodies, joint),
            })
            .collect()
    }

    /// The fasteners of one joint, enabled or not.
    pub fn fastener_group(&self, id: JointId) -> Option<FastenerGroup> {
        let joint = self.joint(id)?;
        match &joint.params {
            JointParams::Fastener(p) => self.fasteners_as(id, p),
            _ => steel::group(&Bodies::new(self), joint),
        }
    }

    /// The fasteners of a joint as they would sit with these values.
    pub fn fasteners_as(&self, id: JointId, params: &Fastener) -> Option<FastenerGroup> {
        Bodies::new(self).group(id, params)
    }

    /// The blank and the cuts of one element. Joints that no longer work are listed in
    /// `issues` and give no cut; they never make this fail.
    pub fn part(&self, id: ElementId) -> Result<Part> {
        let joints: Vec<&Joint> = self
            .joints
            .values()
            .map(AsRef::as_ref)
            .filter(|j| j.enabled && j.elements().contains(&id))
            .collect();
        self.part_with(id, &joints, &Bodies::new(self))
    }

    /// The named elements, each beam as long along its axis as its joints leave it, and without the joints. For
    /// whoever looks where timbers meet: a post that was fitted to its purlin ends there and not where it was drawn.
    pub fn as_finished(&self, ids: &[ElementId]) -> Self {
        let bodies = Bodies::new(self);
        let own = |id: &ElementId| {
            let element = self.elements.get(id)?;
            let changed = finished(&bodies, *id, element).map(Arc::new);
            Some((*id, changed.unwrap_or_else(|| Arc::clone(element))))
        };
        Self {
            next_element: self.next_element,
            next_joint: self.next_joint,
            elements: ids.iter().filter_map(own).collect(),
            joints: BTreeMap::new(),
            mended: Vec::new(),
            unstopped: Vec::new(),
        }
    }

    /// Every element's part in id order. Much faster than calling `part` for each one.
    pub fn parts(&self) -> Vec<(ElementId, Result<Part>)> {
        self.all_parts(&Bodies::new(self))
    }

    /// Plans a selection of parts using one joint index and one cache of solved bodies.
    pub fn parts_for(&self, ids: &BTreeSet<ElementId>) -> Vec<(ElementId, Result<Part>)> {
        self.selected_parts(ids.iter(), &Bodies::new(self))
    }

    /// [`Self::parts`] and [`Self::fasteners`] for little more than the parts alone.
    #[allow(clippy::type_complexity)]
    pub fn parts_and_fasteners(&self) -> (Vec<(ElementId, Result<Part>)>, Vec<FastenerGroup>) {
        let bodies = Bodies::new(self);
        (self.all_parts(&bodies), self.groups(&bodies))
    }

    fn all_parts(&self, bodies: &Bodies<'_>) -> Vec<(ElementId, Result<Part>)> {
        self.selected_parts(self.elements.keys(), bodies)
    }

    fn selected_parts<'a>(
        &self,
        ids: impl Iterator<Item = &'a ElementId>,
        bodies: &Bodies<'_>,
    ) -> Vec<(ElementId, Result<Part>)> {
        let by_element = self.joints_by_element();
        ids.map(|id| {
            let joints = by_element.get(id).map_or(&[][..], Vec::as_slice);
            (*id, self.part_with(*id, joints, bodies))
        })
        .collect()
    }

    pub(crate) fn joints_by_element(&self) -> BTreeMap<ElementId, Vec<&Joint>> {
        let mut by_element: BTreeMap<ElementId, Vec<&Joint>> = BTreeMap::new();
        for joint in self.joints().filter(|j| j.enabled) {
            for element in joint.elements() {
                by_element.entry(element).or_default().push(joint);
            }
        }
        by_element
    }

    /// `joints` are the enabled joints that name the element, in id order.
    pub(crate) fn part_with(
        &self,
        id: ElementId,
        joints: &[&Joint],
        bodies: &Bodies<'_>,
    ) -> Result<Part> {
        let element = self
            .elements
            .get(&id)
            .ok_or(ModelError::UnknownElement(id))?;
        let length = element.length();
        let body = match &element.kind {
            Kind::Body(body) => Some(body),
            _ => None,
        };
        let (mut start, mut end) = (0.0_f64, 0.0_f64);
        // Steel never makes a blank longer, and a body from another program is as long as it is.
        let shaping = joints
            .iter()
            .filter(|j| body.is_none() && !j.params.is_hardware());
        for joint in shaping {
            if let Ok(found) = solve(bodies, joint, id, (0.0, length))
                && (found.ext_start > 0.0 || found.ext_end > 0.0)
                && bodies.grows_for(joint, id)
            {
                start = start.max(found.ext_start);
                end = end.max(found.ext_end);
            }
        }
        let mut cuts = Vec::new();
        let mut issues = Vec::new();
        for joint in joints {
            let found = solve(bodies, joint, id, (-start, length + end)).and_then(|found| {
                let by = found.ext_start.max(found.ext_end);
                match body {
                    Some(body) if !body.is_solid() => Err(IssueKind::NoSolid(id)),
                    Some(_) if by > LEAST_GROWTH => Err(IssueKind::CannotGrow { id, by }),
                    _ => Ok(found),
                }
            });
            match found {
                Ok(mut found) => {
                    bodies.keep_seated(joint, id, &mut found);
                    let places: Vec<_> = (0..found.cuts.len()).map(|at| found.place(at)).collect();
                    let placed = places.into_iter().zip(found.cuts);
                    cuts.extend(placed.map(|(place, cut)| PartCut {
                        joint: joint.id,
                        place,
                        cut,
                    }));
                    issues.extend(found.warnings.into_iter().map(|kind| JointIssue {
                        joint: joint.id,
                        kind,
                    }));
                }
                Err(kind) => issues.push(JointIssue {
                    joint: joint.id,
                    kind,
                }),
            }
        }
        Ok(Part {
            element: id,
            kind: element.kind.clone(),
            blank: blank(element, start, end)?,
            extension: (start, end),
            cuts,
            issues,
        })
    }

    /// All warnings of all enabled joints, each once, in joint order.
    pub fn issues(&self) -> Vec<JointIssue> {
        let mut found: Vec<JointIssue> = self
            .parts()
            .into_iter()
            .filter_map(|(_, part)| part.ok())
            .flat_map(|part| part.issues)
            .collect();
        found.sort_by_key(|issue| issue.joint);
        let mut each: Vec<JointIssue> = Vec::with_capacity(found.len());
        for issue in found {
            let mut of_joint = each.iter().rev().take_while(|e| e.joint == issue.joint);
            if !of_joint.any(|e| *e == issue) {
                each.push(issue);
            }
        }
        each
    }
}

/// From the first to the last wood on the axis of a beam, along that from its drawn start.
pub(crate) fn wood_on_axis(
    bodies: &Bodies<'_>,
    id: ElementId,
    element: &Element,
) -> Option<(f64, f64)> {
    let Kind::Beam { section, .. } = element.kind else {
        return None;
    };
    let frame = &element.frame;
    let body = bodies.outside().body(id);
    let axis = Line {
        origin: frame.point_to_world(DVec3::new(
            0.0,
            section.width() / 2.0,
            section.height() / 2.0,
        )),
        direction: frame.x(),
    };
    let wood = (*body).as_ref().ok()?.spans(&axis);
    let from = wood.iter().map(|span| span.from).fold(f64::MAX, f64::min);
    let to = wood.iter().map(|span| span.to).fold(f64::MIN, f64::max);
    (from < to).then_some((from, to))
}

/// The beam from the first to the last wood on its axis, `None` if it ends where it was drawn.
fn finished(bodies: &Bodies<'_>, id: ElementId, element: &Element) -> Option<Element> {
    let Kind::Beam { section, length } = element.kind else {
        return None;
    };
    let (from, to) = wood_on_axis(bodies, id, element)?;
    if from.abs().max((to - length).abs()) < LEAST_GROWTH {
        return None;
    }
    let frame = &element.frame;
    let mut finished = element.clone();
    finished.frame =
        Frame::new(frame.point_to_world(DVec3::X * from), frame.x(), frame.y()).ok()?;
    finished.kind = Kind::Beam {
        section,
        length: to - from,
    };
    finished.validate().ok()?;
    Some(finished)
}

pub(crate) fn blank(element: &Element, start: f64, end: f64) -> Result<Shape> {
    Ok(match &element.kind {
        Kind::Beam { section, length } => {
            let size = length + start + end;
            let origin = DVec3::new(-start, 0.0, 0.0);
            match *section {
                crate::element::Section::Rect { width, height } => Shape::block(
                    Frame::new(origin, DVec3::X, DVec3::Y)?,
                    DVec3::new(size, width, height),
                )?,
                crate::element::Section::Round { diameter } => {
                    let r = diameter / 2.0;
                    let frame = Frame::new(DVec3::new(-start, r, r), DVec3::Y, DVec3::Z)?;
                    Shape::cylinder(frame, r, size)?
                }
            }
        }
        Kind::Panel { outline, thickness } => {
            Shape::prism(Frame::WORLD, outline.clone(), *thickness)?
        }
        Kind::Body(body) => Shape::Body {
            frame: Frame::WORLD,
            brep: body.brep.clone(),
        },
    })
}

/// The frame of the mirror image of an element. Mirroring a right-handed frame gives a
/// left-handed one, so the section axis that keeps the local Z the most upward is turned round
/// (panels always turn their thickness axis) and the origin moves back by the section extent.
pub(crate) fn mirror_frame(
    element: &Element,
    point: &dyn Fn(DVec3) -> DVec3,
    vector: &dyn Fn(DVec3) -> DVec3,
) -> Result<(Frame, Flip)> {
    let frame = &element.frame;
    let (x, y, z) = (vector(frame.x()), vector(frame.y()), vector(frame.z()));
    let (width, height) = match &element.kind {
        Kind::Beam { section, .. } | Kind::Body(Body { section, .. }) => {
            (section.width(), section.height())
        }
        Kind::Panel { thickness, .. } => (0.0, *thickness),
    };
    let flip_y = !matches!(element.kind, Kind::Panel { .. }) && z.z >= 0.0;
    let (origin, new_y, flip) = if flip_y {
        (point(frame.origin()) + y * width, -y, Flip::Y(width))
    } else {
        (point(frame.origin()) + z * height, y, Flip::Z(height))
    };
    Ok((Frame::new(origin, x, new_y)?, flip))
}
