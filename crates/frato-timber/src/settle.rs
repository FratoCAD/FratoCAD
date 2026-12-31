//! Lets what has a place of its own follow after elements were changed.
//!
//! A joint names ends and faces, so its cuts follow by themselves. Some things are kept as places
//! instead: fasteners in the frame of their first timber, and plane cuts and
//! notches without a partner in the frame of their timber. A bolt or a peg belongs to the joint of its
//! timbers, not to one of them. So it goes where that joint goes: by as much as the place of the joint
//! in the world. Bores need nothing of this: see `anchor.rs`.

use std::collections::{BTreeMap, BTreeSet};

use frato_geom::{DVec3, Frame};

use crate::chamfer::Chamfer;
use crate::crossing::{is_cut, shift_beside_cut};
use crate::element::{Element, ElementId, Kind};
use crate::error::ModelError;
use crate::fastener::{Axes, Fastener};
use crate::joint::{End, Joint, JointId, JointParams, PlaneCut};
use crate::model::Model;
use crate::place::{crossing, joint_place};
use crate::recess::{Recess, RecessSide, across};

/// Places and directions closer than this are the same.
const SAME: f64 = 1e-9;
/// A cut plane whose normal has a smaller share than this along the timber runs along it.
const ALONG: f64 = 0.1;
/// An end that went less than this along the axis stayed there, in millimetres.
const STAYS: f64 = 1e-6;

/// The frame of a timber as it was, and where it was moved or turned to before an end got longer.
pub(crate) type Motion = (Frame, Frame);

/// The axis of a fastener.
#[derive(Clone, Copy)]
struct Line {
    point: DVec3,
    direction: DVec3,
}

/// How a place in the world goes along with the timbers it belongs to.
enum Way<'a> {
    /// Like something fixed to a body that went from the one frame to the other.
    With(&'a Frame, &'a Frame),
    /// Like something at the nearer end of this beam, which got another length or section.
    AtEnd(&'a Element, &'a Element),
    By(DVec3),
}

impl Way<'_> {
    fn of<'a>(before: &'a Element, after: &'a Element) -> Way<'a> {
        if before.kind == after.kind {
            Way::With(&before.frame, &after.frame)
        } else {
            Way::AtEnd(before, after)
        }
    }

    /// Maps places near `at`, all by the same end.
    fn point(&self, at: DVec3, point: DVec3) -> DVec3 {
        match self {
            Way::With(was, is) => moved(was, is, point),
            Way::AtEnd(before, after) => {
                let (was, is) = (&before.frame, &after.frame);
                let (old, new) = (before.length(), after.length());
                let at_end = was.point_to_local(at).x > old / 2.0;
                let turned = was.x().distance(is.x()) > SAME;
                let is_alike = before.section().is_some() && before.section() == after.section();
                if is_alike || turned {
                    let mut local = was.point_to_local(point);
                    local.x += if at_end { new - old } else { 0.0 };
                    is.point_to_world(local)
                } else {
                    // What got thicker stays where it is but for the length.
                    let end = |frame: &Frame, length: f64| {
                        let x = if at_end { length } else { 0.0 };
                        was.x().dot(frame.point_to_world(DVec3::X * x))
                    };
                    point + was.x() * (end(is, new) - end(was, old))
                }
            }
            Way::By(shift) => point + *shift,
        }
    }

    fn vector(&self, vector: DVec3) -> DVec3 {
        match self {
            Way::With(was, is) => is.vector_to_world(was.vector_to_local(vector)),
            Way::AtEnd(before, after) => Way::With(&before.frame, &after.frame).vector(vector),
            Way::By(_) => vector,
        }
    }
}

fn moved(was: &Frame, is: &Frame, point: DVec3) -> DVec3 {
    is.point_to_world(was.point_to_local(point))
}

/// Whether two elements, each before and after a change, were moved or turned as one piece.
fn went_alike(one: (&Element, &Element), other: (&Element, &Element)) -> bool {
    let same = |point: DVec3| {
        let by_one = moved(&one.0.frame, &one.1.frame, point);
        by_one.distance(moved(&other.0.frame, &other.1.frame, point)) <= 1e-6
    };
    let (origin, reach) = (other.0.frame.origin(), 1000.0);
    same(origin)
        && same(origin + other.0.frame.x() * reach)
        && same(origin + other.0.frame.y() * reach)
}

/// Where the timbers of a fastener are joined.
enum Seat<'a> {
    Joint(&'a JointParams),
    /// They have no joint there but cross each other.
    Crossing(ElementId, ElementId),
}

impl Seat<'_> {
    fn place(&self, model: &Model) -> Option<DVec3> {
        match self {
            Self::Joint(params) => joint_place(model, params),
            Self::Crossing(a, b) => crossing(model, *a, *b),
        }
    }
}

/// The model before a change, and after it.
struct Change<'a> {
    before: &'a Model,
    after: &'a Model,
    /// The joints of each element that have a place, before the change.
    seats: BTreeMap<ElementId, Vec<&'a Joint>>,
    /// Those that were cut off by a plane, as rafters are at the ridge.
    cut_off: BTreeSet<ElementId>,
}

impl<'a> Change<'a> {
    fn new(before: &'a Model, after: &'a Model) -> Self {
        Self::of(before, after, None)
    }

    /// The same for a place among these elements alone, if some are given.
    fn of(before: &'a Model, after: &'a Model, only: Option<&[ElementId]>) -> Self {
        let mut seats: BTreeMap<ElementId, Vec<&Joint>> = BTreeMap::new();
        let mut cut_off = BTreeSet::new();
        for joint in before.joints().filter(|joint| joint.enabled) {
            let elements = joint.params.elements();
            if is_cut(&joint.params) {
                cut_off.extend(elements.iter().copied());
            }
            let is_meant = || only.is_none_or(|only| elements.iter().all(|id| only.contains(id)));
            let is_seat = elements.len() == 2 && !matches!(joint.params, JointParams::Fastener(_));
            if is_seat && is_meant() {
                for element in elements {
                    seats.entry(element).or_default().push(joint);
                }
            }
        }
        Self {
            before,
            after,
            seats,
            cut_off,
        }
    }

    fn pair(&self, id: ElementId) -> Option<(&'a Element, &'a Element)> {
        Some((self.before.element(id)?, self.after.element(id)?))
    }

    fn is_changed(&self, id: ElementId) -> bool {
        self.pair(id).is_some_and(|(before, after)| {
            !std::ptr::eq(before, after)
                && (before.frame != after.frame || before.kind != after.kind)
        })
    }

    /// Whether all of them were moved or turned as one piece, and none got other measures.
    fn in_one_piece(&self, elements: &[ElementId]) -> bool {
        let mut pairs = elements.iter().map(|id| self.pair(*id));
        let Some(Some(first)) = pairs.next() else {
            return false;
        };
        first.0.kind == first.1.kind
            && pairs.all(|pair| {
                pair.is_some_and(|(before, after)| {
                    before.kind == after.kind && went_alike(first, (before, after))
                })
            })
    }

    /// Where a line goes that belongs to these elements: with all of them, or with the place where
    /// they are joined or cross. `None` if there is no such place.
    fn way(&self, elements: &[ElementId], line: &Line) -> Option<Way<'a>> {
        if self.in_one_piece(elements) {
            let (before, after) = self.pair(*elements.first()?)?;
            return Some(Way::of(before, after));
        }
        let pair = <[ElementId; 2]>::try_from(elements).ok();
        let pair = pair.filter(|pair| pair.iter().any(|id| self.cut_off.contains(id)));
        let beside = pair.and_then(|pair| {
            shift_beside_cut(
                (self.before, self.after),
                pair,
                (line.point, line.direction),
            )
        });
        let mut shift = match beside {
            Some(shift) => shift,
            None => {
                let seat = self.seat(elements, line)?;
                seat.place(self.after)? - seat.place(self.before)?
            }
        };
        let mut pairs = elements.iter().filter_map(|id| self.pair(*id));
        if pairs.any(|(before, after)| before.section() != after.section()) {
            // What gets thicker does so along the fastener, too, but that moves nothing.
            shift = shift.reject_from(line.direction);
        }
        Some(Way::By(shift))
    }

    /// Where these elements are joined or cross, nearest to the line.
    fn seat(&self, elements: &[ElementId], line: &Line) -> Option<Seat<'a>> {
        let nearest = |seats: Vec<Seat<'a>>| {
            let placed = seats.into_iter().filter_map(|seat| {
                let from = seat.place(self.before)? - line.point;
                Some((from.reject_from(line.direction).length(), seat))
            });
            placed.min_by(|a, b| a.0.total_cmp(&b.0))
        };
        let joints = || {
            let joints = elements.iter().filter_map(|id| self.seats.get(id));
            let joints = joints.flatten().copied().filter(|joint| {
                let own = joint.params.elements();
                own.iter().all(|id| elements.contains(id))
            });
            joints.map(|joint| Seat::Joint(&joint.params)).collect()
        };
        let crossings = || {
            let pairs = elements.iter().enumerate().flat_map(|(at, a)| {
                let others = elements.iter().skip(at + 1);
                others.map(|b| Seat::Crossing(*a, *b))
            });
            pairs.collect()
        };
        let (_, seat) = nearest(joints()).or_else(|| nearest(crossings()))?;
        Some(seat)
    }

    fn fastener(&self, old: &Fastener) -> Option<Fastener> {
        let axes = old.world_axes(self.before)?;
        let direction = axes.direction.try_normalize()?;
        let line = Line {
            point: axes.middle(),
            direction,
        };
        let (carrier, now) = self.pair(*old.elements.first()?)?;
        let way = self.way(&old.elements, &line);
        let way = way.unwrap_or_else(|| Way::of(carrier, now));
        if matches!(way, Way::With(..)) {
            // It is given in the frame of the first timber and went with it.
            return None;
        }
        let axes = axes.mapped(|p| way.point(line.point, p), |v| way.vector(v));
        let mut new = Fastener {
            axes: axes.to_local(&now.frame),
            ..old.clone()
        };
        // The plate is measured from the face where the fastener enters, and that can have moved.
        if let Some(at) = new.parts.plate.and_then(|plate| plate.at) {
            let was = self.before.plate_level(old)?;
            let is = self.after.plate_level(&new)?;
            let at = at + was - is;
            if let Some(plate) = new.parts.plate.as_mut().filter(|_| at > 0.0) {
                plate.at = Some(at);
            }
        }
        // What only rounds differently is no change.
        let is_same = new.parts == old.parts && new.axes.is_near(&old.axes);
        (!is_same).then_some(new)
    }
}

/// A cut or a notch that is kept in the frame of its element, after that element was changed. `None`
/// if it went along by itself, and for joints that are given otherwise.
pub(crate) fn cut(
    old: &JointParams,
    (before, after): (&Element, &Element),
    motion: Option<&Motion>,
) -> Option<JointParams> {
    match old {
        JointParams::PlaneCut(p) => plane_cut(p, before, after).map(JointParams::PlaneCut),
        JointParams::Recess(p) => recess(p, (before, after), motion).map(JointParams::Recess),
        _ => None,
    }
}

fn plane_cut(old: &PlaneCut, before: &Element, after: &Element) -> Option<PlaneCut> {
    let way = Way::of(before, after);
    if matches!(way, Way::With(..)) {
        return None;
    }
    // It belongs to the end that it cuts off, however little is left. One that runs along the timber cuts off none.
    let normal = old.normal.try_normalize()?;
    let mut at = old.point;
    if normal.x.abs() > ALONG {
        let keeps_start = normal.x * normal.dot(old.keep - old.point) < 0.0;
        at = DVec3::X * if keeps_start { before.length() } else { 0.0 };
    }
    let at = before.frame.point_to_world(at);
    let point = |local: DVec3| {
        let world = way.point(at, before.frame.point_to_world(local));
        after.frame.point_to_local(world)
    };
    Some(PlaneCut {
        point: point(old.point),
        normal: after
            .frame
            .vector_to_local(way.vector(before.frame.vector_to_world(old.normal))),
        keep: point(old.keep),
        ..*old
    })
}

/// A notch that takes something from one end belongs to that end. Any other one was made for
/// something that lies there: it goes as its timber went before that got longer or shorter. With another
/// section every notch keeps its measures from the sides that they are counted from.
fn recess(
    old: &Recess,
    (before, after): (&Element, &Element),
    motion: Option<&Motion>,
) -> Option<Recess> {
    let mut way = Way::of(before, after);
    if matches!(way, Way::With(..)) {
        return None;
    }
    if let Some(next) = Chamfer::kept(old, before, after) {
        return Some(next);
    }
    let along = match old.end(before) {
        Some(End::Start) => 0.0,
        Some(End::End) => before.length(),
        None => {
            if let Some((was, is)) = motion {
                way = Way::With(was, is);
            } else if let Some(by) = went(before, after) {
                way = Way::By(by);
            }
            let reach = old.reach(before);
            reach.map_or(before.length() / 2.0, |(from, to)| (from + to) / 2.0)
        }
    };
    let at = before.frame.point_to_world(DVec3::X * along);
    let beside = old.beside(before, after);
    let [across, up] = beside.unwrap_or_default();
    let side = |side: &RecessSide| {
        let point = way.point(at, before.frame.point_to_world(side.point));
        let away = way.vector(before.frame.vector_to_world(side.away));
        let mut point = after.frame.point_to_local(point);
        point.y = across.map_or(point.y, |by| side.point.y + by);
        point.z = up.map_or(point.z, |by| side.point.z + by);
        let away = match beside {
            Some(_) => side.away,
            None => after.frame.vector_to_local(away),
        };
        RecessSide { point, away }
    };
    Some(Recess {
        sides: old.sides.iter().map(side).collect(),
        ..old.clone()
    })
}

/// Where a timber went that did not turn and of which one end stayed where it was along the axis. What
/// gets thicker goes nowhere. `None` for any other: the change does not tell what moved and what grew.
fn went(before: &Element, after: &Element) -> Option<DVec3> {
    let along = before.frame.x();
    if along.distance(after.frame.x()) > SAME {
        return None;
    }
    if before.section() != after.section() {
        return Some(DVec3::ZERO);
    }
    let start = after.frame.origin() - before.frame.origin();
    let end = start + along * (after.length() - before.length());
    let mut ends = [start, end].into_iter();
    ends.find(|went| went.dot(along).abs() <= STAYS)
}

impl Axes {
    pub(crate) fn is_near(&self, other: &Self) -> bool {
        let near = |a: DVec3, b: DVec3| a.distance(b) <= 1e-7;
        near(self.start, other.start)
            && near(self.direction, other.direction)
            && near(self.step, other.step)
            && near(self.row_step, other.row_step)
            && match (self.slot, other.slot) {
                (Some(own), Some(other)) => near(own, other),
                (own, other) => own == other,
            }
    }

    /// The middle of the field.
    pub fn middle(&self) -> DVec3 {
        let half = |count: u32| f64::from(count.saturating_sub(1)) / 2.0;
        self.start + self.step * half(self.count) + self.row_step * half(self.rows)
    }
}

impl Model {
    /// How far the middle of the steel plate lies from the middle of the field along the fasteners.
    pub(crate) fn plate_level(&self, fastener: &Fastener) -> Option<f64> {
        let axes = fastener.world_axes(self)?;
        let plate = self.placed_plate(fastener)?;
        let middle = plate.frame.origin() + plate.frame.z() * (plate.size.z / 2.0);
        let direction = axes.direction.try_normalize()?;
        Some(direction.dot(middle - axes.middle()))
    }

    /// Whether these elements have a joint, or cross each other, so that what goes through them has its place there.
    pub(crate) fn has_seat(&self, elements: &[ElementId], point: DVec3, direction: DVec3) -> bool {
        let change = Change::of(self, self, Some(elements));
        change.seat(elements, &Line { point, direction }).is_some()
    }

    /// How far the place went where these elements are joined or cross, nearest to a line through `point`. `None` without such a place,
    /// and if they went as one piece.
    pub(crate) fn seat_shift(
        &self,
        before: &Self,
        elements: &[ElementId],
        point: DVec3,
        direction: DVec3,
    ) -> Option<DVec3> {
        let change = Change::of(before, self, Some(elements));
        match change.way(elements, &Line { point, direction })? {
            Way::By(shift) => Some(shift),
            Way::With(..) | Way::AtEnd(..) => None,
        }
    }

    /// Whether those of these elements that were there before were moved or turned as one piece since then. One of another
    /// length counts only if `any_length` is set.
    pub(crate) fn went_as_one(
        &self,
        before: &Self,
        elements: &[ElementId],
        any_length: bool,
    ) -> bool {
        let pairs = elements.iter();
        let pairs = pairs.filter_map(|id| Some((before.element(*id)?, self.element(*id)?)));
        let mut pairs = pairs.peekable();
        let Some(first) = pairs.peek().copied() else {
            return false;
        };
        pairs.all(|pair| (any_length || pair.0.kind == pair.1.kind) && went_alike(first, pair))
    }

    /// Lets fasteners and plane cuts follow after elements were moved, turned, or got other
    /// measures. `before` is the model as it was then.
    ///
    /// A fastener goes with the place where its timbers are joined, or where they cross. With
    /// neither, it goes with its first timber, at one that got longer with the nearer end. A plane cut
    /// stays where it is in the world when its timber gets thicker, and goes with the end that it cuts off
    /// when it gets longer. A notch without a partner goes with an end only if it takes something from it; when
    /// its timber gets thicker it stays as deep as it is.
    pub fn settle(&mut self, before: &Self) -> crate::Result<()> {
        self.settle_after(before, &BTreeMap::new())
    }

    /// [`Self::settle`] for those fasteners alone that are meant, where all other joints are right already.
    pub fn settle_fasteners(
        &mut self,
        before: &Self,
        meant: impl Fn(JointId) -> bool,
    ) -> crate::Result<()> {
        let is_meant =
            |joint: &Joint| matches!(joint.params, JointParams::Fastener(_)) && meant(joint.id);
        self.settle_those(before, &BTreeMap::new(), is_meant)
    }

    /// [`Self::settle`], where it is known how some of the timbers went before they got another length.
    pub(crate) fn settle_after(
        &mut self,
        before: &Self,
        motions: &BTreeMap<ElementId, Motion>,
    ) -> crate::Result<()> {
        self.settle_those(before, motions, |_| true)
    }

    fn settle_those(
        &mut self,
        before: &Self,
        motions: &BTreeMap<ElementId, Motion>,
        meant: impl Fn(&Joint) -> bool,
    ) -> crate::Result<()> {
        let change = Change::new(before, self);
        let mut next: Vec<(JointId, JointParams)> = Vec::new();
        for joint in self.joints().filter(|joint| meant(joint)) {
            // The model may have moved some with their elements already, so all start from the old.
            let Some(old) = before.joint(joint.id) else {
                continue;
            };
            let elements = old.params.elements();
            if !elements.iter().any(|id| change.is_changed(*id)) {
                continue;
            }
            let params = match &old.params {
                JointParams::Fastener(p) => change.fastener(p).map(|mut next| {
                    // Timbers that went since then do not come back.
                    if let JointParams::Fastener(is) = &joint.params
                        && is.elements != next.elements
                    {
                        next = Fastener {
                            axes: next.axes,
                            ..(**is).clone()
                        };
                    }
                    JointParams::Fastener(Box::new(next))
                }),
                other => {
                    let element = elements.first().copied();
                    element.and_then(|id| cut(other, change.pair(id)?, motions.get(&id)))
                }
            };
            next.extend(params.map(|params| (joint.id, params)));
        }
        for (_, params) in &next {
            params.validate()?;
        }
        for (id, params) in next {
            self.replace_joint(id, params)?;
        }
        Ok(())
    }

    /// Lets plane cuts and notches of a beam follow after its length was changed; `before` is the
    /// beam as it was. The rules are those of [`Self::settle`].
    pub fn hold_cuts(&mut self, id: ElementId, before: &Element) -> crate::Result<()> {
        let after = self.element(id).cloned();
        let after = after.ok_or(ModelError::UnknownElement(id))?;
        let of_it = self
            .joints()
            .filter(|joint| joint.params.elements() == [id]);
        let held =
            of_it.filter_map(|joint| Some((joint.id, cut(&joint.params, (before, &after), None)?)));
        for (joint, params) in held.collect::<Vec<_>>() {
            self.replace_joint(joint, params)?;
        }
        Ok(())
    }
}

impl Element {
    /// The element with other measures. `keep` says for the width and the height, or for the
    /// thickness of a panel in `keep.1`, what stays where it is: 0 the side at 0, 0.5 the middle, 1 the
    /// side at the full measure.
    pub fn resized(&self, kind: Kind, keep: (f64, f64)) -> crate::Result<Self> {
        let (was, is) = (across(&self.kind), across(&kind));
        let by = DVec3::new(0.0, keep.0 * (was.0 - is.0), keep.1 * (was.1 - is.1));
        let next = Self {
            frame: self.frame.moved(self.frame.vector_to_world(by))?,
            kind,
            ..self.clone()
        };
        next.validate()?;
        Ok(next)
    }
}
