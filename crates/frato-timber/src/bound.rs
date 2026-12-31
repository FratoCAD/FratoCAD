//! What a cut or a notch that somebody made at a rafter belongs to: the foot, the head, or a place in the building. It is kept
//! when it is made or changed by hand. Once the roof is worked out anew it can no longer be told from where things lie.
//!
//! What belongs to an end stays as far from it as it was given. A place in the building is as far in plan from the line
//! of the wall or from the ridge, whichever was nearer. So it does not matter in how many steps a roof was changed.

use std::collections::{BTreeMap, BTreeSet};
use std::num::NonZeroU32;

use frato_geom::{DVec3, Frame, Plane};
use serde::{Deserialize, Serialize};

use crate::chamfer::Chamfer;
use crate::element::{Element, ElementId, Kind};
use crate::ends::{
    ALONG, ELSEWHERE, KeptCut, NEAR, OwnPlumb, Roof, SAME, Stops, TRUE, is_sloping, outward,
};
use crate::ends::{end_towards, straightened, turned};
use crate::geometry::Beam;
use crate::joint::{End, EndCut, Face, Joint, JointId, JointParams, MAX_END_ANGLE};
use crate::model::Model;
use crate::part::{IssueKind, Part};
use crate::recess::{Recess, RecessMeasures};

/// A place moves only by more than this, in mm. Less comes from the arithmetic.
const MOVES: f64 = 1e-7;
/// A line in plan is crossed by a timber that runs at least so much across it (sine of the angle).
const ACROSS: f64 = 0.2;

/// The forms are disjoint: old roof words never take a second end.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged, deny_unknown_fields)]
pub enum Binding {
    Roof(Bound),
    Edge { to: Stop, far: Stop },
    Single { to: Stop },
}

/// No joint can have a stop without a name, so opening a file takes it away and tells.
impl frato_geom::Unfit for Binding {
    const UNFIT: Self = Self::Single {
        to: Stop::Joint {
            name: String::new(),
            side: Side::Before,
        },
    };
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Side {
    Before,
    After,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Stop {
    Free,
    LineStart,
    LineEnd,
    Opening { number: NonZeroU32, side: Side },
    Dormer { number: NonZeroU32, side: Side },
    Girder { number: NonZeroU32, side: Side },
    Joint { name: String, side: Side },
}

/// What a cut or a notch at a sloping timber goes with.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Bound {
    pub to: BoundTo,
    /// Of a cut that is plumb or level. It is so again as soon as the pitch allows it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lie: Option<Lie>,
    /// Whether somebody said themselves from which end they count. It holds until they name another one.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub is_named: bool,
}

/// The first three are as somebody made it. With the first change of the roof they become one of the others, by what the
/// timber ended at until then.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BoundTo {
    Start,
    End,
    Place,
    /// The eaves, or another line across the timber at which it begins.
    Foot,
    Ridge,
    /// The high edge of a lean-to roof, or another line across the timber at which it ends.
    High,
    /// The line at which the roof goes on with another pitch.
    Break,
    /// A place so far from the line of the wall.
    FromWall,
    /// A place so far from the ridge.
    FromRidge,
}

impl BoundTo {
    pub(crate) fn end(self) -> Option<End> {
        match self {
            Self::Start | Self::Foot => Some(End::Start),
            Self::End | Self::Ridge | Self::High | Self::Break => Some(End::End),
            Self::Place | Self::FromWall | Self::FromRidge => None,
        }
    }
}

impl From<End> for BoundTo {
    fn from(end: End) -> Self {
        match end {
            End::Start => Self::Start,
            End::End => Self::End,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Lie {
    Plumb,
    Level,
}

impl Lie {
    fn of(world: DVec3) -> Option<Self> {
        if world.truncate().length() <= TRUE {
            return Some(Self::Level);
        }
        (world.z.abs() <= TRUE).then_some(Self::Plumb)
    }
}

/// What became of the cuts and notches at the timbers of a roof that was worked out anew.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Turned {
    /// Cuts at ends that keep their angle to a timber with another pitch.
    pub kept: Vec<KeptCut>,
    /// Cuts and notches that stay where they belong and do not work there any more, mostly because the timber does not reach
    /// there. The part tells the reason.
    pub off: Vec<(JointId, ElementId)>,
    /// An end lay in a groove before, but there is wood on both sides again.
    pub grooves: Vec<(JointId, ElementId)>,
    /// Cuts at a ridge or a break that the roof no longer has, where a timber runs through now. They are to be taken out.
    pub gone: Vec<(JointId, ElementId)>,
}

impl Joint {
    /// The editor sees only the short piece. When only the bevel changes,
    /// keep the real limits, even beyond the piece.
    pub fn remeasure(&self, model: &Model, new: &mut JointParams) -> [bool; 2] {
        let (JointParams::Recess(a), JointParams::Recess(b)) = (&self.params, &mut *new) else {
            let changed = match (&self.params, &*new) {
                (JointParams::Drilling(a), JointParams::Drilling(b)) => {
                    a.origin != b.origin || a.elements != b.elements
                }
                (JointParams::Fastener(a), JointParams::Fastener(b)) => {
                    a.axes != b.axes || a.elements != b.elements || a.parts.kind != b.parts.kind
                }
                _ => false,
            };
            return [changed; 2];
        };
        let reach = |p: &Recess| {
            let wood = model.element(p.element)?;
            if matches!(self.bound, Some(Binding::Single { .. })) {
                p.whole_reach(wood)
            } else {
                p.reach(wood)
            }
        };
        if a.element == b.element
            && let Some(((l, r), (x, y))) = reach(a).zip(reach(b))
        {
            let changed = [(l - x).abs() > 1e-6, (r - y).abs() > 1e-6];
            if matches!(self.bound, Some(Binding::Edge { .. })) && a != b {
                for (sign, edit) in [1., -1.].into_iter().zip(changed) {
                    if !edit {
                        b.sides.retain(|s| s.away.x * sign <= SAME);
                        b.sides
                            .extend(a.sides.iter().filter(|s| s.away.x * sign > SAME));
                    }
                }
            }
            return changed;
        }
        [true; 2]
    }

    pub fn carrier(&self) -> Option<ElementId> {
        if let JointParams::Drilling(bore) = &self.params
            && let Some(anchor) = &bore.anchor
        {
            return Some(anchor.element());
        }
        self.params.elements().first().copied()
    }

    pub fn on_line(&self) -> bool {
        use crate::FastenerKind::{Bore, Screw};
        match &self.params {
            JointParams::Drilling(_) | JointParams::Recess(_) => true,
            // A screw joining several timbers follows their joint, not one line.
            JointParams::Fastener(p) => {
                matches!(p.parts.kind, Bore) || (p.parts.kind == Screw && p.elements.len() == 1)
            }
            _ => false,
        }
    }

    pub fn divided_roof(&self, model: &Model) -> bool {
        matches!(self.bound, Some(Binding::Roof(_)))
            && matches!(&self.params, JointParams::Recess(_))
            && crate::line::reference(&self.params, model).is_none()
    }

    pub fn tied(&self) -> bool {
        matches!(
            self.bound,
            Some(Binding::Edge { .. } | Binding::Single { .. })
        )
    }

    /// What this joint belongs to if somebody makes it now, or changes it from `was`. `named` is the end from which they
    /// say that they count.
    fn bound_by_hand(
        &self,
        model: &Model,
        was: Option<(&Self, &Model)>,
        named: Option<End>,
    ) -> Option<Bound> {
        let id = *self.params.elements().first()?;
        let element = model.element(id).filter(|element| is_sloping(element))?;
        let was = was.filter(|(was, _)| was.params.elements() == self.params.elements());
        let old = was.and_then(|(was, before)| {
            let Binding::Roof(bound) = was.bound.as_ref()? else {
                return None;
            };
            Some((was, *bound, before.element(id)?))
        });
        let (to, lie, is_named) = match &self.params {
            // It runs along the edge, wherever that goes.
            JointParams::Recess(p) if Chamfer::of(p, element).is_some() => return None,
            JointParams::Recess(p) => {
                let known = old.map(|(_, bound, _)| bound.to);
                let is_named = old.is_some_and(|(_, bound, _)| bound.is_named);
                let stays = old.is_some_and(|(was, bound, before)| {
                    let JointParams::Recess(old) = &was.params else {
                        return false;
                    };
                    // An end from which it took nothing was named.
                    let end = bound.to.end();
                    let was_named = bound.is_named || end.is_some() && old.end(before) != end;
                    was_named || same_reach(old.reach(before), p.reach(element))
                });
                let end = named.or(if stays { None } else { p.end(element) });
                let to = match end {
                    Some(end) => known
                        .filter(|to| to.end() == Some(end))
                        .unwrap_or(end.into()),
                    None => known.filter(|_| stays).unwrap_or(BoundTo::Place),
                };
                (to, None, named.is_some() || is_named)
            }
            JointParams::PlaneCut(_) | JointParams::EndCut(_) => {
                let (_, out) = outward(&self.params)?;
                let to = BoundTo::from(end_towards(out)?);
                let lie = Lie::of(element.frame.vector_to_world(out));
                // One that somebody put elsewhere belongs to what the timber ends at now.
                let old = old.filter(|(was, ..)| was.params == self.params);
                (old.map_or(to, |(_, bound, _)| bound.to), lie, false)
            }
            _ => return None,
        };
        Some(Bound { to, lie, is_named })
    }
}

fn same_reach(was: Option<(f64, f64)>, is: Option<(f64, f64)>) -> bool {
    let near = |a: f64, b: f64| (a - b).abs() <= SAME.max(1e-6);
    was.zip(is)
        .is_some_and(|(was, is)| near(was.0, is.0) && near(was.1, is.1))
}

impl Model {
    /// Keeps what a cut or a notch belongs to that somebody just made, or changed since `before`. `named` is the end
    /// from which they say that they count.
    pub fn bind(&mut self, id: JointId, before: Option<&Self>, named: Option<End>) {
        let Some(joint) = self.joint(id) else {
            return;
        };
        let was = before.and_then(|before| Some((before.joint(id)?, before)));
        // Nothing of it was touched, so an old drawing keeps its rule.
        if named.is_none() && was.is_some_and(|(was, _)| was.params == joint.params) {
            return;
        }
        let bound = joint.bound_by_hand(self, was, named);
        self.set_bound(id, bound.map(Binding::Roof));
    }

    pub fn ridge_in_plan(
        &self,
        id: ElementId,
        own: impl Fn(JointId) -> bool,
    ) -> Option<frato_geom::DVec2> {
        let p = Sight::new(self, Box::new(own)).ridge(id)?;
        Some(self.element(id)?.frame.point_to_world(p).truncate())
    }

    /// Moves what has been bound to where it belongs. The answer has the joints that are done with that; the others go by
    /// the older rule, see [`Self::turn_ends`].
    pub(crate) fn follow_bound(
        &mut self,
        before: &Self,
        is_meant: &impl Fn(JointId) -> bool,
        wall: &impl Fn(ElementId) -> Option<[Frame; 2]>,
        done: &mut Turned,
    ) -> crate::Result<BTreeSet<JointId>> {
        let mut followed = BTreeSet::new();
        let mut next = Vec::new();
        {
            let is_gone = |id| self.joint(id).is_none();
            let mut sights: Option<(Sight<'_>, Sight<'_>)> = None;
            for joint in self.joints().filter(|joint| is_meant(joint.id)) {
                let (Some(Binding::Roof(bound)), Some(id)) = (
                    joint.bound.as_ref(),
                    joint.params.elements().first().copied(),
                ) else {
                    continue;
                };
                if before.transferred(joint.id, id) {
                    continue;
                }
                let (Some(was), Some(is), Some(wall)) =
                    (before.element(id), self.element(id), wall(id))
                else {
                    continue;
                };
                let is_beam = |own: &Element| matches!(own.kind, Kind::Beam { .. });
                if !is_beam(was) || !is_beam(is) || !is_sloping(was) || !is_sloping(is) {
                    continue;
                }
                followed.insert(joint.id);
                // A ridge or a high edge can move away from a timber that a window or a break ends below it.
                let is_low = matches!(bound.to, BoundTo::Start | BoundTo::Foot | BoundTo::FromWall);
                if is_low && was.kind == is.kind && was.frame == is.frame {
                    continue;
                }
                let (old, new) = sights.get_or_insert_with(|| {
                    let own = move |id| is_gone(id) || !is_meant(id);
                    (
                        Sight::new(before, Box::new(own)),
                        Sight::new(self, Box::new(move |id| !is_meant(id))),
                    )
                });
                for (sight, own, wall) in [(&mut *old, was, wall[0]), (&mut *new, is, wall[1])] {
                    let along = wall.vector_to_local(own.frame.x()).truncate();
                    if along.normalize_or_zero().abs().min_element() > ACROSS / 2.0 {
                        sight.slanting.insert(id);
                    }
                }
                let mut change = Change {
                    id,
                    was,
                    is,
                    wall,
                    old,
                    new,
                };
                let to = change.resolved(*bound, &joint.params);
                let bound = Bound { to, ..*bound };
                next.push((joint.id, id, bound, change.follow(&joint.params, bound)));
            }
        }
        for (joint, id, bound, way) in next {
            let was = before.misfit_at(joint, id);
            self.set_bound(joint, Some(Binding::Roof(bound)));
            let out = self.joint(joint).and_then(|own| outward(&own.params));
            let end = out.and_then(|(_, out)| end_towards(out));
            let end = end.unwrap_or(End::Start);
            let kept = |was_true| KeptCut {
                joint,
                element: id,
                end,
                was_true,
            };
            match way {
                Way::Stays => {}
                Way::To(params) => {
                    self.replace_joint(joint, params)?;
                }
                Way::Askew(params, was_true) => {
                    if let Some(params) = params {
                        self.replace_joint(joint, params)?;
                    }
                    done.kept.push(kept(was_true));
                }
                Way::Gone => {
                    done.gone.push((joint, id));
                    continue;
                }
            }
            let kind = |issue: &Option<IssueKind>| issue.as_ref().map(std::mem::discriminant);
            let is = self.misfit_at(joint, id);
            if is.is_some() && kind(&is) != kind(&was) {
                done.off.push((joint, id));
            }
        }
        Ok(followed)
    }

    /// Why a cut or a notch does not work in its timber.
    fn misfit_at(&self, joint: JointId, id: ElementId) -> Option<IssueKind> {
        let own = self.joint(joint).filter(|own| own.enabled)?;
        if !matches!(
            own.params,
            JointParams::PlaneCut(_) | JointParams::Recess(_)
        ) {
            return None;
        }
        let mut issues = self.part(id).ok()?.issues.into_iter();
        let issue = issues.find(|issue| issue.joint == joint && !issue.kind.is_advice());
        issue.map(|issue| issue.kind)
    }
}

/// What becomes of a joint.
enum Way {
    Stays,
    To(JointParams),
    /// It keeps its angle to the timber, and whether it was plumb or level.
    Askew(Option<JointParams>, bool),
    Gone,
}

/// A model with what the roof itself made in it.
struct Sight<'a> {
    roof: Roof<'a>,
    is_own: Box<dyn Fn(JointId) -> bool + 'a>,
    parts: BTreeMap<ElementId, Option<Part>>,
    /// Hip and valley rafters, which run slanting to their wall. They may cross the eaves of one side only.
    slanting: BTreeSet<ElementId>,
}

/// A line at which timbers of a roof end, seen from one of them: the timber that ends there, and how it lies to that one.
#[derive(Clone, Copy)]
struct Edge {
    of: ElementId,
    seen: Seen,
}

#[derive(Clone, Copy)]
enum Seen {
    /// In the same surface. Its origin lies so much further along.
    Beside(f64),
    /// At another pitch, over a break above this timber. The edge lies where the line of this one gets there in plan.
    Over(ElementId),
}

impl Edge {
    fn beside(of: ElementId, ahead: f64) -> Self {
        let seen = Seen::Beside(ahead);
        Self { of, seen }
    }
}

/// The corners at which a timber ends. Those of the plumb cut are only compared with the same.
struct Corner {
    /// As the roof cuts it plumb.
    plumb: Option<DVec3>,
    /// As it was before the roof cut it.
    blank: DVec3,
}

impl<'a> Sight<'a> {
    fn new(model: &'a Model, is_own: Box<dyn Fn(JointId) -> bool + 'a>) -> Self {
        Self {
            roof: Roof::new(model, &is_own),
            is_own,
            parts: BTreeMap::new(),
            slanting: BTreeSet::new(),
        }
    }

    fn ends_at(&self, id: ElementId, to: BoundTo) -> bool {
        let Some(end) = to.end() else {
            return false;
        };
        let stops = self.roof.stops(id, end);
        let Stops {
            at_ridge,
            at_timber,
            cuts,
            ..
        } = &stops;
        match to {
            BoundTo::Foot => !at_timber && (stops.is_across() || self.slanting.contains(&id)),
            BoundTo::Ridge => *at_ridge,
            BoundTo::High | BoundTo::Break => {
                let is_line = !at_ridge && !at_timber && !cuts.is_empty() && stops.is_across();
                is_line && self.goes_on(id) == (to == BoundTo::Break)
            }
            _ => false,
        }
    }

    /// The end of this timber if it lies there, else that of the nearest one beside it in the same surface.
    fn edge(&self, id: ElementId, to: BoundTo) -> Option<Edge> {
        if self.ends_at(id, to) {
            return Some(Edge::beside(id, 0.0));
        }
        let own = self.roof.model.element(id)?;
        let top = |element: &Element| Some(DVec3::Z * element.section()?.height());
        let at = own.frame.point_to_world(top(own)?);
        let beside = self.roof.model.elements().filter_map(|(other, element)| {
            let is_alike = matches!(element.kind, Kind::Beam { .. })
                && element.section() == own.section()
                && element.attributes.group == own.attributes.group
                && element.frame.x().distance(own.frame.x()) <= 1e-6
                && element.frame.z().distance(own.frame.z()) <= 1e-6;
            if other == id || !is_alike {
                return None;
            }
            let away = element.frame.point_to_world(top(element)?) - at;
            let is_in_surface = away.dot(own.frame.z()).abs() <= NEAR;
            is_in_surface.then(|| {
                let aside = away.dot(own.frame.y()).abs();
                (aside, other, away.dot(own.frame.x()))
            })
        });
        let mut beside: Vec<_> = beside.collect();
        beside.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut beside = beside.into_iter();
        let found = beside.find(|(_, other, _)| self.ends_at(*other, to));
        found
            .map(|(_, of, ahead)| Edge::beside(of, ahead))
            .or_else(|| self.edge_over(id, to))
    }

    /// The timbers that rise the same way in plan, at whatever pitch: how far each begins aside and further along in plan.
    fn same_way(&self, id: ElementId) -> impl Iterator<Item = (f64, f64, ElementId)> + '_ {
        let plan = |element: &Element| element.frame.x().truncate().normalize_or_zero();
        let own = self.roof.model.element(id);
        let way = own.map(plan).unwrap_or_default();
        let others = self.roof.model.elements();
        others.filter_map(move |(other, element)| {
            let own = own?;
            let is_alike = other != id
                && matches!(element.kind, Kind::Beam { .. })
                && is_sloping(element)
                && element.attributes.group == own.attributes.group
                && plan(element).distance(way) <= 1e-6;
            let away = (element.frame.origin() - own.frame.origin()).truncate();
            is_alike.then(|| (away.perp_dot(way).abs(), away.dot(way), other))
        })
    }

    /// Whether another rafter goes on in the same line where this one ends, as at a break of the roof.
    fn goes_on(&self, id: ElementId) -> bool {
        let Some(own) = self.roof.model.element(id) else {
            return false;
        };
        let end = own.length() * own.frame.x().truncate().length();
        let mut others = self.same_way(id);
        others.any(|(aside, along, _)| aside <= NEAR && (along - end).abs() <= ELSEWHERE)
    }

    /// The ridge or the high edge of a roof with a break, seen from a rafter that ends below that.
    fn edge_over(&self, id: ElementId, to: BoundTo) -> Option<Edge> {
        if !matches!(to, BoundTo::Ridge | BoundTo::High) {
            return None;
        }
        let mut over: Vec<_> = self
            .same_way(id)
            .filter(|(_, along, _)| *along > 0.0)
            .collect();
        over.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut over = over.into_iter();
        let (.., of) = over.find(|(.., other)| self.ends_at(*other, to))?;
        Some(Edge {
            of,
            seen: Seen::Over(id),
        })
    }

    /// Where a timber crosses the upright plane, square to it in plan, through a point of another one.
    fn under(&self, id: ElementId, at: DVec3, (y, z): (f64, f64)) -> Option<DVec3> {
        let frame = &self.roof.model.element(id)?.frame;
        let along = frame.x().truncate();
        let line = DVec3::new(0.0, y, z);
        let away = (at - frame.point_to_world(line)).truncate();
        (along.length() > ALONG)
            .then(|| line + DVec3::X * (away.dot(along) / along.length_squared()))
    }

    /// Where the timber ends that is not cut yet.
    fn end_x(&self, edge: Edge, end: End) -> Option<f64> {
        let element = self.roof.model.element(edge.of)?;
        let x = Beam::of(element)?.end_x(end);
        match edge.seen {
            Seen::Beside(ahead) => Some(x + ahead),
            Seen::Over(id) => {
                // Its upper corner lies at the ridge.
                let top = |element: &Element| Some(element.section()?.height());
                let at = element
                    .frame
                    .point_to_world(DVec3::new(x, 0.0, top(element)?));
                let z = top(self.roof.model.element(id)?)?;
                Some(self.under(id, at, (0.0, z))?.x)
            }
        }
    }

    fn part(&mut self, id: ElementId) -> Option<&Part> {
        let model = self.roof.model;
        let part = self.parts.entry(id).or_insert_with(|| model.part(id).ok());
        part.as_ref()
    }

    /// The corners at which a timber ends, the plumb one at `z` over its underside. `normal` is that of a cut that is measured
    /// from them, in the frame of the timber.
    fn corner(
        &mut self,
        edge: Edge,
        end: End,
        z: f64,
        normal: DVec3,
        lie: Option<Lie>,
    ) -> Option<Corner> {
        let element = self.roof.model.element(edge.of)?;
        let own = match edge.seen {
            Seen::Beside(_) => element,
            Seen::Over(id) => self.roof.model.element(id)?,
        };
        let (beam, own) = (Beam::of(element)?, Beam::of(own)?);
        self.part(edge.of)?;
        let part = self.parts.get(&edge.of)?.as_ref()?;
        let plumb = OwnPlumb::of((element, part), end, |_, joint| (self.is_own)(joint));
        let plumb = match edge.seen {
            Seen::Beside(ahead) => plumb.tip(beam.width(), z).map(|tip| tip + DVec3::X * ahead),
            Seen::Over(id) => plumb.tip(beam.width(), 0.0).and_then(|tip| {
                let at = element.frame.point_to_world(tip);
                self.under(id, at, (tip.y, z))
            }),
        };
        // The corner of the square end that a cut like this reaches last, or first if it is level.
        let x = self.end_x(edge, end)?;
        let last = [0.0, own.width()].into_iter().flat_map(|y| {
            let at = move |z| DVec3::new(x, y, z);
            [at(0.0), at(own.height())]
        });
        let by = |corner: &DVec3| normal.dot(*corner);
        let blank = if lie == Some(Lie::Level) {
            last.max_by(|a, b| by(a).total_cmp(&by(b)))
        } else {
            last.min_by(|a, b| by(a).total_cmp(&by(b)))
        };
        Some(Corner {
            plumb,
            blank: blank?,
        })
    }

    /// Where the ridge lies over a timber, in its own frame: the middle of a board, else the plumb cut at its upper side.
    fn ridge(&mut self, id: ElementId) -> Option<DVec3> {
        let edge = self.edge(id, BoundTo::Ridge)?;
        if let Seen::Over(_) = edge.seen {
            let over = self.ridge(edge.of)?;
            let over = self.roof.model.element(edge.of)?.frame.point_to_world(over);
            let section = self.roof.model.element(id)?.section()?;
            return self.under(id, over, (section.width() / 2.0, section.height()));
        }
        let element = self.roof.model.element(id)?;
        let (height, middle) = (
            element.section()?.height(),
            element.section()?.width() / 2.0,
        );
        if let Some(board) = self.roof.board_of(edge.of) {
            let host = self.roof.model.element(board)?;
            let at = host.frame.point_to_world(Beam::of(host)?.centre(0.0));
            let across = host.frame.x().truncate().try_normalize()?.perp();
            let from = element
                .frame
                .point_to_world(DVec3::new(0.0, middle, height))
                .truncate();
            let along = element.frame.x().truncate().dot(across);
            let x = (at.truncate() - from).dot(across) / along;
            return (along.abs() > ALONG).then_some(DVec3::new(x, middle, height));
        }
        let corner = self.corner(edge, End::End, height, DVec3::X, None)?;
        Some(corner.plumb.unwrap_or(corner.blank))
    }
}

/// Where a plane crosses a line along the timber.
fn crossing(plane: &Plane, y: f64, z: f64) -> DVec3 {
    let at = DVec3::new(0.0, y, z);
    at - DVec3::X * (plane.signed_distance(at) / plane.normal().x)
}

/// A timber before and after the change.
struct Change<'a, 'b> {
    id: ElementId,
    was: &'b Element,
    is: &'b Element,
    /// The line of its wall along X and into the house along Y, before and after.
    wall: [Frame; 2],
    old: &'b mut Sight<'a>,
    new: &'b mut Sight<'a>,
}

impl Change<'_, '_> {
    /// By what the timber ended at until now.
    fn resolved(&mut self, bound: Bound, params: &JointParams) -> BoundTo {
        let to = bound.to;
        let own = match to {
            BoundTo::Start => &[BoundTo::Foot][..],
            BoundTo::End => &[BoundTo::Ridge, BoundTo::High, BoundTo::Break],
            BoundTo::Place => &[],
            _ => return to,
        };
        let own = own.iter().find(|to| self.old.ends_at(self.id, **to));
        // At a hip, a valley or another timber the end that somebody named stays the end of the timber.
        if own.is_none() && bound.is_named && to.end().is_some() {
            return to;
        }
        own.copied().unwrap_or_else(|| self.nearer(params))
    }

    /// The nearer one of the wall and the ridge.
    fn nearer(&mut self, params: &JointParams) -> BoundTo {
        let from_wall = self.place(params, BoundTo::FromWall).and_then(|at| {
            let [wall, _] = self.wall;
            let across = wall.vector_to_local(self.was.frame.x()).y;
            let away = wall.point_to_local(self.was.frame.point_to_world(at)).y;
            (across.abs() >= ACROSS).then_some(away.abs())
        });
        let from_ridge = self
            .place(params, BoundTo::FromRidge)
            .and_then(|at| self.before_ridge(at));
        match (from_wall, from_ridge) {
            (Some(wall), Some(ridge)) if ridge.abs() < wall => BoundTo::FromRidge,
            _ => BoundTo::FromWall,
        }
    }

    /// How far a point of the timber lay from the ridge, in plan along the timber.
    fn before_ridge(&mut self, at: DVec3) -> Option<f64> {
        let ridge = self.old.ridge(self.id)?;
        let along = self.was.frame.x().truncate().try_normalize()?;
        let away = self.was.frame.vector_to_world(ridge - at).truncate();
        Some(away.dot(along))
    }

    /// The point by which the place of a cut or a notch is told, in the timber as it was.
    fn place(&self, params: &JointParams, to: BoundTo) -> Option<DVec3> {
        let section = self.was.section()?;
        let (width, height) = (section.width(), section.height());
        match params {
            JointParams::Recess(p) => {
                let (from, stop) = p.whole_reach(self.was)?;
                let x = if to == BoundTo::FromRidge { stop } else { from };
                let z = if opens_upwards(p, self.was) {
                    height
                } else {
                    0.0
                };
                Some(DVec3::new(x, width / 2.0, z))
            }
            _ => {
                let (plane, z, _) = self.cut(params)?;
                Some(crossing(&plane, width / 2.0, z))
            }
        }
    }

    /// The plane of a cut, the height of the edge on the side that a level one takes off, and how it lies now.
    fn cut(&self, params: &JointParams) -> Option<(Plane, f64, DVec3)> {
        let (_, out) = outward(params)?;
        let at = match params {
            JointParams::PlaneCut(p) => p.point,
            JointParams::EndCut(p) => {
                let beam = Beam::of(self.was)?;
                out * (beam.support_min(beam.end_x(p.end), out) - p.inset)
            }
            _ => return None,
        };
        let world = self.was.frame.vector_to_world(out);
        let is_up = Lie::of(world) == Some(Lie::Level) && world.z > 0.0;
        let z = if is_up {
            self.was.section()?.height()
        } else {
            0.0
        };
        Some((Plane::new(at, out).ok()?, z, world))
    }

    /// Where a point of the timber as it was lies in it now, as far as before in plan from the wall or the ridge.
    fn in_building(&mut self, at: DVec3, to: BoundTo) -> Option<DVec3> {
        let (was, is) = (self.was.section()?, self.is.section()?);
        let beside = |at: f64, was: f64, is: f64| if at >= was - SAME { is } else { at * is / was };
        let y = at.y * is.width() / was.width();
        let line = DVec3::new(0.0, y, beside(at.z, was.height(), is.height()));
        if to == BoundTo::FromRidge
            && let Some(away) = self.before_ridge(at)
            && let Some(ridge) = self.new.ridge(self.id)
        {
            let along = self.is.frame.x().truncate();
            let to_ridge = self.is.frame.vector_to_world(ridge - line).truncate();
            let flat = along.length();
            let x = (to_ridge.dot(along) / flat - away) / flat;
            return Some(line + DVec3::X * x);
        }
        let [old, new] = &self.wall;
        let away = old.point_to_local(self.was.frame.point_to_world(at));
        let from = new.point_to_local(self.is.frame.point_to_world(line));
        let along = new.vector_to_local(self.is.frame.x());
        // A rafter of a dormer with its ridge into the house runs along the front.
        let x = if along.y.abs() >= ACROSS {
            (away.y - from.y) / along.y
        } else {
            (away.x - from.x) / along.x
        };
        (along.truncate().length() > ALONG && x.is_finite()).then_some(line + DVec3::X * x)
    }

    fn follow(&mut self, params: &JointParams, bound: Bound) -> Way {
        match params {
            JointParams::Recess(p) => self.recess(p, bound.to),
            JointParams::EndCut(p) => self.end_cut(p, bound.lie),
            JointParams::PlaneCut(_) => self.plane_cut(params, bound),
            _ => Way::Stays,
        }
    }

    fn recess(&mut self, old: &Recess, to: BoundTo) -> Way {
        let mut by = DVec3::ZERO;
        let params = JointParams::Recess(old.clone());
        let edges = (self.old.edge(self.id, to)).zip(self.new.edge(self.id, to));
        if let Some((was, is)) = edges {
            let end = to.end().unwrap_or(End::Start);
            let ends = self.old.end_x(was, end).zip(self.new.end_x(is, end));
            by.x = ends.map_or(0.0, |(was, is)| is - was);
        } else if matches!(to, BoundTo::Start | BoundTo::End) {
            if to == BoundTo::End {
                by.x = self.is.length() - self.was.length();
            }
        } else {
            let from = if to == BoundTo::FromRidge {
                to
            } else {
                BoundTo::FromWall
            };
            if let Some(at) = self.place(&params, from)
                && let Some(now) = self.in_building(at, from)
            {
                by.x = now.x - at.x;
            }
        }
        if by.x.abs() <= MOVES {
            by.x = 0.0;
        }
        // With another section it is as deep as before from the side that it is open to.
        if let Some([across, up]) = old.beside(self.was, self.is) {
            by += DVec3::new(0.0, across.unwrap_or(0.0), up.unwrap_or(0.0));
        }
        if by == DVec3::ZERO {
            return Way::Stays;
        }
        Way::To(JointParams::Recess(old.shifted(by)))
    }

    /// An end cut is given by the end itself. Only its angle changes with the pitch.
    fn end_cut(&self, old: &EndCut, lie: Option<Lie>) -> Way {
        if !self.is_turned() {
            return Way::Stays;
        }
        let params = JointParams::EndCut(*old);
        let Some((_, _, world)) = self.cut(&params) else {
            return Way::Stays;
        };
        let Some(lie) = lie else {
            return Way::Askew(None, false);
        };
        let normal = self.upright(world, lie).map(|world| {
            let local = self.is.frame.vector_to_local(world);
            local * Beam::outward(old.end).x
        });
        let angles = normal.map(|n| (n, n.y.clamp(-1.0, 1.0).asin(), (-n.z).atan2(n.x)));
        match angles {
            Some((n, mitre, plumb))
                if n.x > 0.0 && mitre.abs().max(plumb.abs()) <= MAX_END_ANGLE =>
            {
                Way::To(JointParams::EndCut(EndCut {
                    mitre,
                    plumb,
                    ..*old
                }))
            }
            _ => Way::Askew(None, true),
        }
    }

    fn upright(&self, world: DVec3, lie: Lie) -> Option<DVec3> {
        let is_level = lie == Lie::Level;
        straightened(world, is_level, (self.was.frame.x(), self.is.frame.x()))
    }

    fn is_turned(&self) -> bool {
        (self.was.frame.x().z - self.is.frame.x().z).abs() > SAME
    }

    fn plane_cut(&mut self, params: &JointParams, Bound { to, lie, .. }: Bound) -> Way {
        let Some((plane, z, world)) = self.cut(params) else {
            return Way::Stays;
        };
        let was_out = plane.normal();
        let upright = lie.and_then(|lie| self.upright(world, lie));
        let out = upright.map_or(was_out, |world| self.is.frame.vector_to_local(world));
        let ends = (self.old.edge(self.id, to), self.new.edge(self.id, to));
        if let (BoundTo::Ridge | BoundTo::Break, Some(edge), None) = (to, ends.0, ends.1)
            && self.runs_through(edge)
        {
            return Way::Gone;
        }
        let at = self
            .at_end(ends, (to, z, lie), (&plane, was_out, out))
            .or_else(|| {
                let from = if to == BoundTo::FromRidge {
                    to
                } else {
                    BoundTo::FromWall
                };
                let place = self.place(params, from)?;
                self.in_building(place, from)
            });
        let at = at.unwrap_or(plane.origin());
        let is_there = (at - plane.origin()).dot(out).abs() <= MOVES;
        let has_angle = was_out.distance(out) <= SAME;
        let kept_askew = self.is_turned() && was_out.x.abs() > ALONG;
        let next = |out: DVec3| {
            let beam = Beam::of(self.is)?;
            turned(params, &beam, at, out).filter(|next| next.validate().is_ok())
        };
        if lie.is_none() && kept_askew {
            let next = if is_there { None } else { next(was_out) };
            return Way::Askew(next, false);
        }
        if is_there && has_angle {
            return Way::Stays;
        }
        match next(out) {
            Some(next) => Way::To(next),
            None => Way::Askew(next(was_out), true),
        }
    }

    /// Whether the timber goes on now where the edge at its head lay in the building.
    fn runs_through(&mut self, edge: Edge) -> bool {
        let place = || {
            let x = self.old.end_x(edge, End::End)?;
            let section = self.was.section()?;
            let top = DVec3::new(x, section.width() / 2.0, section.height());
            self.in_building(top, BoundTo::FromWall)
        };
        let mut place = place;
        place().is_some_and(|at| self.is.length() > at.x + NEAR)
    }

    /// A point of a cut that keeps its distance from the end of the timber: a level one its height over the corner, every
    /// other one that along the timber.
    fn at_end(
        &mut self,
        ends: (Option<Edge>, Option<Edge>),
        (to, z, lie): (BoundTo, f64, Option<Lie>),
        (plane, was_out, out): (&Plane, DVec3, DVec3),
    ) -> Option<DVec3> {
        let (was, is) = ends.0.zip(ends.1)?;
        let end = to.end()?;
        let now = if z > 0.0 {
            self.is.section()?.height()
        } else {
            0.0
        };
        let old = self.old.corner(was, end, z, was_out, lie)?;
        let new = self.new.corner(is, end, now, out, lie)?;
        let (old, new) = old.plumb.zip(new.plumb).unwrap_or((old.blank, new.blank));
        let up = |element: &Element| element.frame.vector_to_local(DVec3::Z);
        Some(if lie == Some(Lie::Level) {
            // As an upright line from the corner to the plane.
            let up_old = up(self.was);
            let high = -plane.signed_distance(old) / was_out.dot(up_old);
            new + up(self.is) * high
        } else {
            let along = -plane.signed_distance(old) / was_out.x;
            new + DVec3::X * along
        })
    }
}

pub(crate) fn opens_upwards(recess: &Recess, element: &Element) -> bool {
    let face = recess.counted.map(|counted| counted.face);
    let face = face.or_else(|| RecessMeasures::of(recess, element).map(|m| m.face));
    face == Some(Face::ZMax)
}
