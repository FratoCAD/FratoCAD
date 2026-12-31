//! Where a bore belongs. The wood stays where it is, and a bore stays at its place in the wood; only where it begins is
//! looked up at its timber as it is now, never at where it was before a change. So no order of changes can leave a trace.

use std::collections::{BTreeMap, BTreeSet};

use frato_geom::{DVec3, Frame, Shape};
use serde::{Deserialize, Serialize};

use crate::element::{Element, ElementId, Kind, MAX_COORDINATE, Section};
use crate::error::{ModelError, Result, bounded};
use crate::fastener::{Bodies, pieces};
use crate::joint::{Drilling, End, Flip, Joint, JointId, JointParams};
use crate::model::{Model, blank};
use crate::part::{IssueKind, JointIssue};
use crate::settle::Motion;
use crate::solve::solve;
use crate::spans::{Line, through_part};

/// A bore that starts this near to a face starts at the face, in millimetres.
const AT_FACE: f64 = 1.0;
/// A plane whose normal has a smaller share than this along a timber or a line runs along it.
const ALONG: f64 = 0.1;
/// Places closer than this are the same, in millimetres.
const SAME: f64 = 1e-6;
/// Beyond the ends of every timber, in millimetres.
const FAR: f64 = 1.0e8;

/// What a bore begins at.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Face {
    /// A side of the blank, or its round surface, as if it went on without end.
    Side,
    /// An end of a timber as its joints and cuts leave it, or an edge of a panel.
    End,
}

/// Where a bore begins.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
struct Mouth {
    face: Face,
    /// The way on which the bore goes with the face, into the wood and of length 1, in the frame of the timber: square to
    /// a side, along the timber at an end. At a round surface, at an edge, and at an end that a bore square to the timber
    /// meets, it is the way of the bore itself.
    inward: DVec3,
    /// How far behind the face it begins, at most a millimetre either way.
    #[serde(default)]
    gap: f64,
}

/// The place of a bore in the timber where it begins. It changes with the bore itself, and with the frame of its timber if
/// that goes elsewhere in the wood.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Anchor {
    element: ElementId,
    /// `None`: it begins inside the wood.
    mouth: Option<Mouth>,
    /// The end that was nearer when the bore was drilled. `point.x` is counted from there, which matters for a timber that
    /// a wall or a roof makes anew.
    from: End,
    /// For a panel the same across; in other timbers, `y` is counted from the middle.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    aside: Option<End>,
    /// The place in the wood where it was drilled. `z` is counted from the middle.
    point: DVec3,
    /// In the frame of the timber.
    direction: DVec3,
}

impl Element {
    /// The place that an anchor is measured from, in the frame of the element.
    fn datum(&self, from: End, aside: Option<End>) -> DVec3 {
        let at = |end: End, low: f64, high: f64| if end == End::Start { low } else { high };
        match &self.kind {
            Kind::Panel { outline, thickness } => {
                let corners = outline.outer().iter();
                let around = corners.fold(None, |around, corner| {
                    let (low, high) = around.unwrap_or((*corner, *corner));
                    Some((low.min(*corner), high.max(*corner)))
                });
                let (low, high) = around.unwrap_or_default();
                let y = at(aside.unwrap_or(End::Start), low.y, high.y);
                DVec3::new(at(from, low.x, high.x), y, thickness / 2.0)
            }
            Kind::Beam { .. } | Kind::Body(_) => {
                let across = self
                    .section()
                    .map_or((0.0, 0.0), |s| (s.width(), s.height()));
                DVec3::new(at(from, 0.0, self.length()), across.0 / 2.0, across.1 / 2.0)
            }
        }
    }
}

impl Face {
    /// How far along a line in the world it is now; of several places the one that is nearest.
    fn on(self, line: &Line, element: &Element, bodies: &Bodies<'_>, id: ElementId) -> Option<f64> {
        let spans = match self {
            Self::Side => {
                let sides = match &element.kind {
                    Kind::Panel { thickness, .. } => {
                        let corner = Frame::WORLD.moved(DVec3::new(-FAR, -FAR, 0.0)).ok()?;
                        Shape::block(corner, DVec3::new(2.0 * FAR, 2.0 * FAR, *thickness)).ok()?
                    }
                    Kind::Beam { .. } | Kind::Body(_) => blank(element, FAR, FAR).ok()?,
                };
                let local = Line {
                    origin: element.frame.point_to_local(line.origin),
                    direction: element.frame.vector_to_local(line.direction),
                };
                through_part(&sides, &[], &local)
            }
            Self::End => (*bodies.outside().body(id)).as_ref().ok()?.spans(line),
        };
        let starts = spans.iter().map(|span| span.from);
        starts.min_by(|a, b| a.abs().total_cmp(&b.abs()))
    }
}

impl Anchor {
    /// The anchor of a bore that is drilled now, from its place in the world.
    fn of(bore: &Drilling, bodies: &Bodies<'_>) -> Option<Self> {
        let model = bodies.model;
        let line = Line {
            origin: bore.origin,
            direction: bore.direction.try_normalize()?,
        };
        let id = match bore.elements.as_slice() {
            [one] => *one,
            all => {
                let met = pieces(bodies, all, &line).unwrap_or_default();
                let mut met = met.iter().filter(|piece| piece.span.to > AT_FACE);
                met.next()
                    .map(|piece| piece.element)
                    .or(all.first().copied())?
            }
        };
        let element = model.element(id)?;
        let origin = element.frame.point_to_local(line.origin);
        let into = element.frame.vector_to_local(line.direction);
        let along = if into.x.abs() < ALONG || element.section().is_none() {
            into
        } else {
            DVec3::X * into.x.signum()
        };
        let mut ways: Vec<(Face, DVec3)> = match element.section() {
            Some(Section::Round { .. }) => {
                vec![DVec3::new(0.0, into.y, into.z).normalize_or_zero()]
            }
            Some(Section::Rect { .. }) => {
                vec![DVec3::Y * into.y.signum(), DVec3::Z * into.z.signum()]
            }
            None => vec![DVec3::Z * into.z.signum()],
        }
        .into_iter()
        .filter(|way| way.dot(into) > SAME)
        .map(|way| (Face::Side, way))
        .collect();
        // At an edge the side that it goes into more steeply counts.
        ways.sort_by(|a, b| b.1.dot(into).total_cmp(&a.1.dot(into)));
        ways.push((Face::End, along));
        let mouth = ways.into_iter().find_map(|(face, inward)| {
            let way = Line {
                origin: line.origin,
                direction: element.frame.vector_to_world(inward),
            };
            let at = face.on(&way, element, bodies, id)?;
            let gap = 0.0 - at;
            (at.abs() <= AT_FACE).then_some(Mouth { face, inward, gap })
        });
        // Only a panel has edges on both sides across.
        let is_panel = matches!(element.kind, Kind::Panel { .. });
        let nearer = |axis: DVec3| {
            let to = |end: End| {
                let datum = element.datum(end, is_panel.then_some(end));
                axis.dot(origin - datum).abs()
            };
            if to(End::End) < to(End::Start) {
                End::End
            } else {
                End::Start
            }
        };
        let from = nearer(DVec3::X);
        let aside = is_panel.then(|| nearer(DVec3::Y));
        Some(Self {
            element: id,
            mouth,
            from,
            aside,
            point: origin - element.datum(from, aside),
            direction: element.frame.vector_to_local(bore.direction),
        })
    }

    /// Where the bore is now, in the world: its beginning and its direction.
    fn place(&self, bodies: &Bodies<'_>) -> Option<(DVec3, DVec3)> {
        let element = bodies.model.element(self.element)?;
        let frame = &element.frame;
        let point = frame.point_to_world(element.datum(self.from, self.aside) + self.point);
        let by = self.mouth.and_then(|mouth| {
            let way = Line {
                origin: point,
                direction: frame.vector_to_world(mouth.inward).try_normalize()?,
            };
            let at = mouth.face.on(&way, element, bodies, self.element)?;
            Some(way.direction * (at + mouth.gap))
        });
        let direction = frame.vector_to_world(self.direction);
        Some((point + by.unwrap_or_default(), direction))
    }

    /// The timber was made longer, shorter, wider or thicker: its frame may begin elsewhere in the wood, and its ends and
    /// its middle lie elsewhere. The bore stays in the wood. `motion` says where the wood went, if it did.
    fn hold(&mut self, old: &Element, new: &Element, motion: Option<&Motion>) {
        let wood = motion.map_or(&old.frame, |(_, is)| is);
        let same = |a: DVec3, b: DVec3| a.distance(b) <= SAME;
        if !same(wood.x(), new.frame.x()) || !same(wood.y(), new.frame.y()) {
            return;
        }
        let mut by = new
            .frame
            .vector_to_local(wood.origin() - new.frame.origin());
        if motion.is_none() && old.section().is_some() && old.section() == new.section() {
            // What only got another length can have gone aside as well, with its wood.
            by = DVec3::X * by.x;
        }
        self.point += old.datum(self.from, self.aside) - new.datum(self.from, self.aside) + by;
    }

    /// The same place in one of these timbers, which were made from the one it was in by splitting or welding.
    fn hung(
        &self,
        bore: &Drilling,
        elements: &[ElementId],
        before: &Model,
        after: &Model,
    ) -> Option<Self> {
        let old = before.element(self.element)?;
        let is_new = |id: &ElementId| after.element(*id) != before.element(*id);
        if elements.contains(&self.element) && !is_new(&self.element) {
            return Some(self.clone());
        }
        let made = elements.iter().filter(|id| is_new(id));
        let made = made.filter_map(|id| Some((*id, after.element(*id)?)));
        let alike = made.filter(|(_, new)| {
            let same = |a: DVec3, b: DVec3| a.distance(b) <= SAME;
            same(old.frame.x(), new.frame.x()) && same(old.frame.y(), new.frame.y())
        });
        let beside = |element: &Element| {
            let x = element.frame.point_to_local(bore.origin).x;
            (-x).max(x - element.length()).max(0.0)
        };
        let (id, new) = alike.min_by(|a, b| beside(a.1).total_cmp(&beside(b.1)))?;
        let mut anchor = Self {
            element: id,
            ..self.clone()
        };
        anchor.hold(old, new, None);
        // An end that lies inside the wood now is none any more.
        let end = |element: &Element| {
            element.frame.point_to_world(
                DVec3::X
                    * match self.from {
                        End::Start => 0.0,
                        End::End => element.length(),
                    },
            )
        };
        let is_end = |mouth: &Mouth| mouth.face == Face::End;
        if self.mouth.as_ref().is_some_and(is_end) && end(old).distance(end(new)) > AT_FACE {
            let origin = new.frame.point_to_local(bore.origin);
            anchor.point = origin - new.datum(self.from, self.aside);
            anchor.mouth = None;
        }
        Some(anchor)
    }

    pub(crate) fn station(&self, timber: &Element) -> f64 {
        timber.datum(self.from, self.aside).x + self.point.x
    }

    /// The point and the direction of the bore, in the frame of the timber.
    pub(crate) fn axis(&self, timber: &Element) -> (DVec3, DVec3) {
        let datum = timber.datum(self.from, self.aside);
        (datum + self.point, self.direction)
    }

    pub(crate) fn set_station(&mut self, x: f64) {
        self.from = End::Start;
        self.point.x = x;
        if self.mouth.is_some_and(|m| m.face == Face::End) {
            self.mouth = None;
        }
    }

    pub(crate) fn element(&self) -> ElementId {
        self.element
    }

    pub(crate) fn remapped(&mut self, map: &dyn Fn(ElementId) -> ElementId) {
        self.element = map(self.element);
    }

    /// The anchor in the mirror image of its timber.
    pub(crate) fn mirror(&mut self, flip: &dyn Fn(ElementId) -> Option<Flip>) {
        let Some(flip) = flip(self.element) else {
            return;
        };
        let inward = self.mouth.as_mut().map(|mouth| &mut mouth.inward);
        for v in [&mut self.point, &mut self.direction]
            .into_iter()
            .chain(inward)
        {
            match flip {
                Flip::Y(_) => v.y = -v.y,
                Flip::Z(_) => v.z = -v.z,
            }
        }
    }

    pub(crate) fn validate(&self) -> Result<()> {
        for v in [self.point.x, self.point.y, self.point.z] {
            bounded(v, MAX_COORDINATE, "drilling origin")?;
        }
        validate_direction(self.direction)?;
        let Some(mouth) = self.mouth else {
            return Ok(());
        };
        bounded(mouth.gap, AT_FACE + SAME, "drilling origin")?;
        if (mouth.inward.length() - 1.0).abs() < SAME {
            Ok(())
        } else {
            Err(ModelError::OutOfRange("drilling direction"))
        }
    }
}

/// Neither too short nor too long to be worked with.
pub(crate) fn validate_direction(direction: DVec3) -> Result<()> {
    if (1e-9..=MAX_COORDINATE).contains(&direction.length()) {
        Ok(())
    } else {
        Err(ModelError::OutOfRange("drilling direction"))
    }
}

/// Whether a joint shapes the end of this timber. Laps, notches, recesses and the holes for tenons are made in it, and
/// a bore does not care for them.
pub(crate) fn shapes(model: &Model, params: &JointParams, id: ElementId) -> bool {
    match params {
        JointParams::Trim(p) => p.guest == id,
        JointParams::Tenon(p) => p.guest == id,
        JointParams::Step(p) => p.guest == id,
        JointParams::Dovetail(p) => p.guest == id,
        JointParams::Splice(_)
        | JointParams::Bridle(_)
        | JointParams::EndCut(_)
        | JointParams::RidgeCut(_) => true,
        JointParams::PlaneCut(p) => {
            let is_panel = model.element(id).is_some_and(|e| e.section().is_none());
            is_panel || p.normal.normalize_or_zero().x.abs() > ALONG
        }
        _ => false,
    }
}

impl Drilling {
    /// Where the bore is now, in the world.
    pub(crate) fn place(&self, bodies: &Bodies<'_>) -> (DVec3, DVec3) {
        let anchor = self.anchor.as_ref();
        let place = anchor.and_then(|anchor| anchor.place(bodies));
        place.unwrap_or((self.origin, self.direction))
    }

    /// Whether there is wood on its way in the timber where it begins, which may have become shorter.
    pub(crate) fn has_wood(&self, bodies: &Bodies<'_>) -> bool {
        let Some(id) = self.anchor.as_ref().map(|anchor| anchor.element) else {
            return true;
        };
        // A recess can take all the wood in front of a blind bore away.
        let body = if self.depth.is_some() {
            bodies
        } else {
            bodies.outside()
        }
        .body(id);
        let Ok(body) = (*body).as_ref() else {
            return true;
        };
        let (origin, direction) = self.place(bodies);
        let along = direction.normalize_or_zero();
        let reach = self
            .depth
            .map_or((f64::MIN, f64::MAX), |depth| (0.0, depth));
        let line = Line {
            origin,
            direction: along,
        };
        if !body.is_near(&line, reach) {
            return false;
        }
        // Its axis may lie in a face, so its round counts as well.
        let aside = along.any_orthonormal_vector() * (self.diameter * 0.49);
        let across = along.cross(aside);
        if !body.is_cut() {
            return true;
        }
        // Do not discard thin spans as for fastener seats. The allowance for
        // opening a mouth is not part of the stretch that must meet wood.
        let cuts: Vec<_> = body.part.cuts.iter().map(|c| c.cut.clone()).collect();
        [DVec3::ZERO, aside, -aside, across, -across]
            .into_iter()
            .any(|by| {
                let local = Line {
                    origin: body.frame.point_to_local(origin + by),
                    direction: body.frame.vector_to_local(along),
                };
                through_part(&body.part.blank, &cuts, &local)
                    .iter()
                    .any(|span| span.from < reach.1 - SAME && span.to > reach.0 + SAME)
            })
    }

    /// Whether its anchor, if it has one, can be the one of this bore.
    pub(crate) fn has_sound_anchor(&self) -> bool {
        self.anchor.as_ref().is_none_or(|anchor| {
            self.elements.contains(&anchor.element) && anchor.validate().is_ok()
        })
    }

    /// This bore of `before` in these timbers of `after`, some of which were made by splitting or welding its own.
    pub fn hung_anew(&self, elements: Vec<ElementId>, before: &Model, after: &Model) -> Self {
        let anchor = self.anchor.as_ref();
        let anchor = anchor.and_then(|anchor| anchor.hung(self, &elements, before, after));
        Self {
            elements,
            anchor,
            ..self.clone()
        }
    }
}

impl Model {
    /// Gives a bore its anchor if it has none in one of its timbers: from its place in the world.
    pub(crate) fn anchored(&self, mut params: JointParams, bodies: &Bodies<'_>) -> JointParams {
        if let JointParams::Drilling(bore) = &mut params {
            let anchor = bore.anchor.take();
            let anchor = anchor.filter(|anchor| bore.elements.contains(&anchor.element));
            bore.anchor = anchor.or_else(|| Anchor::of(bore, bodies));
        }
        params
    }

    /// The elements that differ from those in `before`, and those with a joint that was made, changed or taken away
    /// or whose other element differs. Bores and fasteners do not count.
    fn changed_since(&self, before: &Self) -> BTreeSet<ElementId> {
        let differs = |id: &ElementId| match (before.element(*id), self.element(*id)) {
            (Some(old), Some(new)) => !std::ptr::eq(old, new) && old != new,
            _ => true,
        };
        let mut changed: BTreeSet<ElementId> = self.elements().map(|(id, _)| id).collect();
        changed.retain(differs);
        for (model, other) in [(self, before), (before, self)] {
            for joint in model.joints() {
                if joint.params.is_hardware() || matches!(joint.params, JointParams::Drilling(_)) {
                    continue;
                }
                let elements = joint.elements();
                if other.joint(joint.id) != Some(joint) || elements.iter().any(differs) {
                    changed.extend(elements);
                }
            }
        }
        changed
    }

    fn bores(&self) -> impl Iterator<Item = (&Joint, &Drilling)> {
        self.joints().filter_map(|joint| match &joint.params {
            JointParams::Drilling(bore) => Some((joint, bore)),
            _ => None,
        })
    }

    /// Writes down where the bores are now, for all who read their places in the world. Once after a command is
    /// enough: what a bore takes from its timbers comes from its anchor. Those of a file from before there were
    /// anchors get one and stay where they are.
    pub fn place_bores(&mut self) -> Result<()> {
        let mut next = Vec::new();
        let bodies = Bodies::new(self);
        for (joint, old) in self.bores() {
            let mut params = self.anchored(joint.params.clone(), &bodies);
            if let JointParams::Drilling(bore) = &mut params {
                let (origin, direction) = bore.place(&bodies);
                // What only rounds differently is no change.
                let is_there = origin.distance(old.origin) <= SAME
                    && direction.distance(old.direction) <= 1e-9 * old.direction.length();
                if !is_there {
                    (bore.origin, bore.direction) = (origin, direction);
                }
            }
            if params != joint.params {
                next.push((joint.id, params));
            }
        }
        drop(bodies);
        for (id, params) in next {
            self.replace_joint(id, params)?;
        }
        Ok(())
    }

    /// Lets the bores stay in the wood after timbers got other measures, by themselves and not from the values of a wall or
    /// a roof. `before` is the model as it was; for each change this is right once.
    pub fn hold_wood(&mut self, before: &Self) -> Result<()> {
        self.hold_wood_after(before, &BTreeMap::new())
    }

    /// The same, where it is known how some of the timbers went before they got another length.
    pub(crate) fn hold_wood_after(
        &mut self,
        before: &Self,
        motions: &BTreeMap<ElementId, Motion>,
    ) -> Result<()> {
        let mut next = Vec::new();
        for (joint, bore) in self.bores() {
            let mut bore = bore.clone();
            let Some(anchor) = &mut bore.anchor else {
                continue;
            };
            let id = anchor.element;
            if let (Some(old), Some(new)) = (before.element(id), self.element(id))
                && old.kind != new.kind
            {
                anchor.hold(old, new, motions.get(&id));
                next.push((joint.id, JointParams::Drilling(bore)));
            }
        }
        for (id, params) in next {
            self.replace_joint(id, params)?;
        }
        Ok(())
    }

    /// The bores that are active in both and may have changed: with how they were and how they are.
    fn touched_bores<'a>(
        &'a self,
        before: &'a Self,
    ) -> Vec<(&'a Joint, &'a Drilling, &'a Drilling)> {
        let both = self.bores().filter_map(|(joint, now)| {
            let old = before.joint(joint.id)?;
            match &old.params {
                JointParams::Drilling(was) if old.enabled && joint.enabled => {
                    Some((joint, was, now))
                }
                _ => None,
            }
        });
        let mut both: Vec<_> = both.collect();
        if !both.is_empty() {
            let changed = self.changed_since(before);
            both.retain(|(_, old, now)| {
                old != now || now.elements.iter().any(|id| changed.contains(id))
            });
        }
        both
    }

    /// The bores of a given depth that came out at the far side in `before` and do not any more. Nothing is
    /// done about it: how deep a bore is says whoever drilled it. The bores of both know their places.
    pub fn no_longer_through(&self, before: &Self) -> Vec<JointId> {
        let bodies = (Bodies::new(before), Bodies::new(self));
        // `None` if it goes through no wood at all.
        let comes_out = |bodies: &Bodies<'_>, bore: &Drilling| {
            let line = Line {
                origin: bore.origin,
                direction: bore.direction.try_normalize()?,
            };
            let met = pieces(bodies, &bore.elements, &line).ok()?;
            let ahead = met.iter().map(|piece| piece.span.to);
            let far = ahead.filter(|to| *to > 0.0).max_by(f64::total_cmp)?;
            Some(bore.depth? >= far - SAME)
        };
        let touched = self.touched_bores(before).into_iter();
        let blind = touched.filter(|(_, old, now)| {
            old.depth.is_some()
                && old.depth == now.depth
                && comes_out(&bodies.0, old) == Some(true)
                && comes_out(&bodies.1, now) == Some(false)
        });
        blind.map(|(joint, ..)| joint.id).collect()
    }

    /// What is wrong with bores now and was not in `before`: that they miss one of their timbers.
    pub fn new_bore_issues(&self, before: &Self) -> Vec<JointIssue> {
        let bodies = (Bodies::new(before), Bodies::new(self));
        let issues = |bodies: &Bodies<'_>, joint: JointId, bore: &Drilling| -> Vec<IssueKind> {
            let found = bore.elements.iter().filter_map(|id| {
                let element = bodies.model.element(*id)?;
                let body = bodies.body(*id);
                let (start, end) = (*body).as_ref().ok()?.part.extension;
                let range = (-start, element.length() + end);
                solve(bodies, bodies.model.joint(joint)?, *id, range).err()
            });
            found.collect()
        };
        let mut found = Vec::new();
        for (joint, old, now) in self.touched_bores(before) {
            let known = issues(&bodies.0, joint.id, old);
            for kind in issues(&bodies.1, joint.id, now) {
                let issue = JointIssue {
                    joint: joint.id,
                    kind,
                };
                if !known.contains(&issue.kind) && !found.contains(&issue) {
                    found.push(issue);
                }
            }
        }
        found
    }
}
