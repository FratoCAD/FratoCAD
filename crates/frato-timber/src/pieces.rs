//! Joints that reach more than one piece of a timber. When a timber is split where a joint is, the joint names both
//! pieces, as a notch may name several hosts. What it takes is worked out for the timber as it was before the split, from
//! where the other timber is now, and each piece loses what of that lies in its wood. So nothing has to be
//! brought up to date when something moves, and a piece that is not reached loses nothing.

use std::borrow::Cow;
use std::collections::BTreeSet;

use frato_geom::{Convex, Cut};
use serde::{Deserialize, Serialize};

use crate::element::{Element, ElementId, Kind};
use crate::error::{ModelError, Result};
use crate::fastener::Bodies;
use crate::geometry::{ALIGNED, Solve, recut};
use crate::joint::{End, Face, Joint, JointParams, RidgeCut};
use crate::model::Model;
use crate::part::IssueKind;
use crate::solve::{Contribution, solve};
use crate::wood::{shares, taken, wood_between};

/// More further pieces than this no joint has. Files are hostile, and each piece is worked out with all others.
pub(crate) const MOST_PIECES: usize = 8;
/// Pieces whose sides are nearer to each other than this lie in one line (mm).
const IN_LINE: f64 = 0.1;

/// A further piece of a timber that a joint names, after that was split.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct FurtherPiece {
    /// The piece that the parameters of the joint name.
    pub of: ElementId,
    pub id: ElementId,
}

/// Whether a joint of this kind may have further pieces. The others name their timbers in lists, or are cuts of one timber
/// alone, which go with it wherever it goes.
fn may_have_pieces(params: &JointParams) -> bool {
    matches!(
        params,
        JointParams::EndCut(_)
            | JointParams::Trim(_)
            | JointParams::Tenon(_)
            | JointParams::Step(_)
            | JointParams::Dovetail(_)
            | JointParams::Hanger(_)
            | JointParams::Splice(_)
            | JointParams::Bridle(_)
            | JointParams::RidgeCut(_)
            | JointParams::HalfLap(_)
            | JointParams::Birdsmouth(_)
    )
}

/// The end of a timber at which a joint is, if it is at one. Only the piece with this end can have the joint there.
pub(crate) fn end_of(params: &JointParams, id: ElementId) -> Option<End> {
    let meeting = |guest: ElementId, end: End, face: Face| match face {
        _ if guest == id => Some(end),
        Face::XMin => Some(End::Start),
        Face::XMax => Some(End::End),
        _ => None,
    };
    let either = |first: ElementId, ends: [End; 2]| {
        let [own, other] = ends;
        Some(if first == id { own } else { other })
    };
    match params {
        JointParams::EndCut(p) => Some(p.end),
        JointParams::Head(p) => Some(p.end),
        JointParams::RidgeCut(RidgeCut::Plumb { end, .. }) => Some(*end),
        JointParams::Trim(p) => meeting(p.guest, p.guest_end, p.host_face),
        JointParams::Tenon(p) => meeting(p.guest, p.guest_end, p.host_face),
        JointParams::Step(p) => meeting(p.guest, p.guest_end, p.host_face),
        JointParams::Dovetail(p) => meeting(p.guest, p.guest_end, p.host_face),
        JointParams::Hanger(p) => meeting(p.guest, p.guest_end, p.host_face),
        JointParams::Splice(p) => either(p.first, [p.first_end, p.second_end]),
        JointParams::Bridle(p) => either(p.first, [p.first_end, p.second_end]),
        JointParams::RidgeCut(RidgeCut::Pair {
            first,
            first_end,
            second_end,
            ..
        }) => either(*first, [*first_end, *second_end]),
        // A rafter can rest on the end of a post.
        JointParams::Birdsmouth(p) if p.purlin == id => {
            let mut ends = [p.seat, p.heel].into_iter();
            ends.find_map(|face| match face {
                Face::XMin => Some(End::Start),
                Face::XMax => Some(End::End),
                _ => None,
            })
        }
        _ => None,
    }
}

impl Joint {
    /// All elements the joint refers to: those of its parameters, then the further pieces.
    pub fn elements(&self) -> Vec<ElementId> {
        let mut all = self.params.elements();
        all.extend(self.pieces.iter().map(|piece| piece.id));
        all
    }

    /// The pieces of a timber that the parameters name, that one first.
    pub(crate) fn pieces_of(&self, name: ElementId) -> impl Iterator<Item = ElementId> + '_ {
        let further = self.pieces.iter().filter(move |piece| piece.of == name);
        std::iter::once(name).chain(further.map(|piece| piece.id))
    }

    /// The name that the parameters have for the timber that this is a piece of.
    pub(crate) fn name_of(&self, piece: ElementId) -> ElementId {
        let own = self.pieces.iter().find(|own| own.id == piece);
        own.map_or(piece, |own| own.of)
    }

    /// The elements two by two, but for the pieces of one timber.
    pub fn pairs(&self) -> Vec<(ElementId, ElementId)> {
        let all = self.elements();
        let whole = |id: ElementId| self.name_of(id);
        let pairs = all.iter().enumerate().flat_map(|(at, a)| {
            let others = all.iter().skip(at + 1);
            others.map(|b| (*a, *b))
        });
        pairs.filter(|(a, b)| whole(*a) != whole(*b)).collect()
    }

    /// Checks the numbers and which elements the joint names; whether they exist is the model's job.
    pub(crate) fn validate(&self) -> Result<()> {
        self.params.validate()?;
        if !self.stop_fits() {
            return Err(ModelError::Invalid("invalid stop for joint"));
        }
        if self.pieces.is_empty() {
            return Ok(());
        }
        if !may_have_pieces(&self.params) || self.pieces.len() > MOST_PIECES {
            return Err(ModelError::Invalid("this joint cannot have these pieces"));
        }
        let mut known = self.params.elements();
        let named = known.clone();
        for piece in &self.pieces {
            if !named.contains(&piece.of) {
                return Err(ModelError::Invalid("this joint cannot have these pieces"));
            }
            if known.contains(&piece.id) {
                return Err(ModelError::Invalid("an element is named twice"));
            }
            known.push(piece.id);
        }
        Ok(())
    }

    /// Whether work of this kind, on so many timbers, can have the stop that it has.
    pub(crate) fn stop_fits(&self) -> bool {
        use crate::{Binding, EdgeStop};
        let notch = matches!(self.params, JointParams::Recess(_));
        let named = |stop: &EdgeStop| {
            let valid = |b: u8| b.is_ascii_lowercase() || b.is_ascii_digit();
            let EdgeStop::Joint { name, .. } = stop else {
                return true;
            };
            (1..=16).contains(&name.len()) && name.bytes().all(valid)
        };
        match &self.bound {
            None => true,
            Some(Binding::Edge { to, far }) => notch && named(to) && named(far),
            Some(Binding::Single { to }) => self.on_line() && named(to),
            Some(Binding::Roof(_)) => notch || !self.on_line(),
        }
    }

    /// Without the pieces and without the stop that do not go with these parameters. Every change of the timbers of a
    /// joint comes through here.
    pub(crate) fn tidied(mut self) -> Self {
        if !self.stop_fits() {
            self.bound = None;
        }
        let named = self.params.elements();
        let mut known = named.clone();
        let fits = may_have_pieces(&self.params);
        self.pieces.retain(|piece| {
            let stays = fits && named.contains(&piece.of) && !known.contains(&piece.id);
            known.push(piece.id);
            stays
        });
        self
    }

    /// The same joint with other numbers for its elements. Pieces that are one now are named once.
    pub fn remapped(&self, map: &dyn Fn(ElementId) -> ElementId) -> Self {
        let pieces = self.pieces.iter().map(|piece| FurtherPiece {
            of: map(piece.of),
            id: map(piece.id),
        });
        let next = Self {
            params: self.params.remapped(map),
            pieces: pieces.collect(),
            ..self.clone()
        };
        next.tidied()
    }

    /// The joint after one of its timbers, or a piece of one, was split into itself and a new one. `hit` says from which of
    /// the two it takes wood, and `is_second` which one is at the place of the joint. It has both if it takes wood from both. If
    /// it is at another piece now, it may come back to any of them, so it has both as well. More than
    /// [`MOST_PIECES`] it does not get.
    pub fn split(&self, ids: [ElementId; 2], hit: [bool; 2], is_second: bool) -> Self {
        let ([whole, new], [first, second]) = (ids, hit);
        let further = self.pieces.iter().find(|piece| piece.id == whole);
        let has_others = self.pieces.iter().any(|piece| piece.of == whole);
        let (is_second, has_both) = if further.is_some() {
            (second && !first, first == second)
        } else {
            let other = if is_second { first } else { second };
            (is_second, other || has_others && !first && !second)
        };
        let (home, rest) = if is_second {
            (new, whole)
        } else {
            (whole, new)
        };
        let mut next = self.remapped(&|id| if id == whole { home } else { id });
        if has_both && next.pieces.len() < MOST_PIECES {
            let of = further.map_or(home, |piece| piece.of);
            next.pieces.push(FurtherPiece { of, id: rest });
        }
        next
    }

    /// The joint with only those of its elements that are there. A piece takes the place of its timber where the joint can
    /// be at any of them. `None` if a timber is gone altogether, or the end that has the joint.
    pub fn within(&self, is_there: &dyn Fn(ElementId) -> bool) -> Option<Self> {
        let mut heirs = Vec::new();
        for timber in self.params.elements() {
            if is_there(timber) {
                continue;
            }
            let mut own = self.pieces.iter().filter(|piece| piece.of == timber);
            let heir = own.find(|piece| is_there(piece.id))?;
            if end_of(&self.params, timber).is_some() {
                return None;
            }
            heirs.push((timber, heir.id));
        }
        let mut next = self.remapped(&|id| {
            let mut heirs = heirs.iter();
            heirs
                .find(|(of, _)| *of == id)
                .map_or(id, |(_, heir)| *heir)
        });
        next.pieces.retain(|piece| is_there(piece.id));
        Some(next)
    }
}

/// Whether two beams have one section and lie in one line, as the pieces of a split beam do.
fn in_line(a: &Element, b: &Element) -> bool {
    let (
        Kind::Beam { section: first, .. },
        Kind::Beam {
            section: second, ..
        },
    ) = (&a.kind, &b.kind)
    else {
        return false;
    };
    let is_same = |x: f64, y: f64| (x - y).abs() < IN_LINE;
    let start = a.frame.point_to_local(b.frame.origin());
    std::mem::discriminant(first) == std::mem::discriminant(second)
        && is_same(first.width(), second.width())
        && is_same(first.height(), second.height())
        && a.frame.x().dot(b.frame.x()) > ALIGNED
        && a.frame.y().dot(b.frame.y()) > ALIGNED
        && is_same(start.y, 0.0)
        && is_same(start.z, 0.0)
}

/// A timber of a joint with its pieces put together.
struct Whole {
    /// The name that the parameters have for it.
    name: ElementId,
    element: Element,
    /// The pieces it is made of.
    pieces: Vec<ElementId>,
}

impl Whole {
    /// `piece` with all other pieces that lie in one line with it, or on the inner side of the end that has the joint.
    fn of(model: &Model, joint: &Joint, name: ElementId, piece: ElementId) -> Solve<Self> {
        let missing = || IssueKind::MissingElement(piece);
        let lead = model.element(piece).ok_or_else(missing)?;
        let end = end_of(&joint.params, name);
        let (mut low, mut high) = (0.0_f64, lead.length());
        let mut pieces = vec![piece];
        for id in joint.pieces_of(name).filter(|id| *id != piece) {
            let Some(other) = model.element(id).filter(|other| in_line(lead, other)) else {
                continue;
            };
            let from = lead.frame.point_to_local(other.frame.origin()).x;
            let to = from + other.length();
            let is_inside = match end {
                Some(End::Start) => from > 0.0,
                Some(End::End) => to < lead.length(),
                None => true,
            };
            if is_inside {
                (low, high) = (low.min(from), high.max(to));
                pieces.push(id);
            }
        }
        let mut element = lead.clone();
        if let Kind::Beam { length, .. } = &mut element.kind {
            *length = high - low;
            element.frame = element.frame.moved(element.frame.x() * low)?;
        }
        Ok(Self {
            name,
            element,
            pieces,
        })
    }
}

/// The timbers of a joint as they were before they were split.
pub(crate) struct United {
    wholes: Vec<Whole>,
    model: Model,
}

impl United {
    /// Where the pieces of a timber do not lie in one line any more, the joint is at the first of them where it fits. Both
    /// timbers of a joint may be in pieces.
    pub fn of(model: &Model, joint: &Joint) -> Solve<Self> {
        let names = joint.params.elements();
        let is_free = |name: &ElementId| {
            end_of(&joint.params, *name).is_none() && joint.pieces.iter().any(|p| p.of == *name)
        };
        let free: Vec<ElementId> = names.iter().copied().filter(is_free).collect();
        let seats = |at: usize| -> Vec<ElementId> {
            let name = free.get(at).copied();
            name.map_or(Vec::new(), |name| joint.pieces_of(name).collect())
        };
        let Some(first) = free.first() else {
            return Self::at(model, joint, &|name| name);
        };
        let second = free.get(1);
        // No joint with pieces has a third timber, and all its pieces are few.
        let others = second.map_or(vec![None], |_| seats(1).into_iter().map(Some).collect());
        let mut tried: Vec<[Vec<ElementId>; 2]> = Vec::new();
        let mut why = None;
        for seat in seats(0) {
            for other in others.iter().copied() {
                let is_known = |[a, b]: &[Vec<ElementId>; 2]| {
                    a.contains(&seat) && other.is_none_or(|other| b.contains(&other))
                };
                if tried.iter().any(is_known) {
                    continue;
                }
                let place = |name: ElementId| match other {
                    _ if name == *first => seat,
                    Some(other) if Some(&name) == second => other,
                    _ => name,
                };
                let found = Self::at(model, joint, &place).and_then(|united| {
                    let own = |name: Option<&ElementId>| {
                        name.map_or(Vec::new(), |name| united.pieces(*name).collect())
                    };
                    tried.push([own(Some(first)), own(second)]);
                    for name in &free {
                        united.reaches(model, joint, *name)?;
                    }
                    united.lies_under(model, joint).map(|()| united)
                });
                match found {
                    Ok(united) => return Ok(united),
                    Err(kind) => why = why.or(Some(kind)),
                }
            }
        }
        Err(why.unwrap_or(IssueKind::DoNotMeet))
    }

    fn at(model: &Model, joint: &Joint, seat: &dyn Fn(ElementId) -> ElementId) -> Solve<Self> {
        let names = joint.params.elements().into_iter();
        let wholes = names.map(|name| Whole::of(model, joint, name, seat(name)));
        let wholes: Vec<Whole> = wholes.collect::<Solve<_>>()?;
        let elements = wholes.iter().map(|own| (own.name, own.element.clone()));
        let model = Model::of(elements);
        Ok(Self { wholes, model })
    }

    fn pieces(&self, name: ElementId) -> impl Iterator<Item = ElementId> + '_ {
        let own = self.wholes.iter().filter(move |own| own.name == name);
        own.flat_map(|own| own.pieces.iter().copied())
    }

    /// Whether the joint fits there, and not only where the pieces have gone apart.
    fn reaches(&self, model: &Model, joint: &Joint, host: ElementId) -> Solve<()> {
        let Some(whole) = self.wholes.iter().find(|own| own.name == host) else {
            return Err(IssueKind::MissingElement(host));
        };
        let length = whole.element.length();
        let cuts = self.cuts(joint, host, (0.0, length))?.cuts;
        let is_hit = |id: &ElementId| {
            let Some(piece) = model.element(*id) else {
                return false;
            };
            let there = |cut: &Cut| recut(&whole.element.frame, cut.clone(), &piece.frame).ok();
            let mut cuts = cuts.iter().filter_map(there);
            let wood = wood_between(piece, 0.0, piece.length());
            wood.is_some_and(|wood| cuts.any(|cut| taken(&cut, &wood).is_some()))
        };
        if cuts.is_empty() || whole.pieces.iter().any(is_hit) {
            Ok(())
        } else {
            Err(IssueKind::DoNotMeet)
        }
    }

    /// Whether a piece of the purlin lies in the notch of its rafter. The notch is worked out from the sides of the purlin,
    /// wherever that ends, and takes nothing from it. Any other joint tells by what it takes.
    fn lies_under(&self, model: &Model, joint: &Joint) -> Solve<()> {
        let JointParams::Birdsmouth(p) = &joint.params else {
            return Ok(());
        };
        let of = |name: ElementId| self.wholes.iter().find(|own| own.name == name);
        let missing = || IssueKind::MissingElement(p.purlin);
        let (rafter, purlin) = of(p.rafter).zip(of(p.purlin)).ok_or_else(missing)?;
        let length = rafter.element.length();
        let cuts = self.cuts(joint, p.rafter, (0.0, length))?.cuts;
        let wood = wood_between(&rafter.element, 0.0, length);
        let notch = |cut: &Cut| wood.as_ref().and_then(|wood| taken(cut, wood));
        let notches: Vec<Convex> = cuts.iter().filter_map(notch).collect();
        let is_there = |id: &ElementId| {
            let Some(piece) = model.element(*id) else {
                return false;
            };
            notches
                .iter()
                .any(|notch| shares(&rafter.element, notch, piece))
        };
        if purlin.pieces.iter().any(is_there) {
            Ok(())
        } else {
            Err(IssueKind::DoNotMeet)
        }
    }

    fn cuts(&self, joint: &Joint, name: ElementId, range: (f64, f64)) -> Solve<Contribution> {
        let whole = Joint {
            pieces: Vec::new(),
            ..joint.clone()
        };
        solve(&Bodies::new(&self.model), &whole, name, range)
    }

    /// What the joint does to one of its elements, in the frame of that. `range` is the span of its blank.
    pub fn solve(
        &self,
        joint: &Joint,
        element: Option<&Element>,
        id: ElementId,
        range: (f64, f64),
    ) -> Solve<Contribution> {
        let element = element.ok_or(IssueKind::MissingElement(id))?;
        let named = joint.pieces.iter().find(|piece| piece.id == id);
        let name = named.map_or(id, |piece| piece.of);
        let Some(whole) = self.wholes.iter().find(|own| own.name == name) else {
            return Ok(Contribution::default());
        };
        if !joint.pieces.iter().any(|piece| piece.of == name) {
            return self.cuts(joint, name, range);
        }
        let is_part = whole.pieces.contains(&id);
        // What is cut off at an end is all that lies beyond, so it holds only for what lies in that line.
        if !is_part && end_of(&joint.params, name).is_some() {
            return Ok(Contribution::default());
        }
        let length = whole.element.length();
        let along = if is_part {
            let at = whole.element.frame.point_to_local(element.frame.origin()).x;
            ((at + range.0).min(0.0), (at + range.1).max(length))
        } else {
            (0.0, length)
        };
        let mut found = self.cuts(joint, name, along)?;
        if id != name {
            (found.ext_start, found.ext_end) = (0.0, 0.0);
            found.warnings.clear();
        }
        let mut left = Contribution {
            ext_start: found.ext_start,
            ext_end: found.ext_end,
            warnings: std::mem::take(&mut found.warnings),
            ..Contribution::default()
        };
        let wood = wood_between(element, range.0, range.1);
        let cuts = std::mem::take(&mut found.cuts);
        for (index, cut) in cuts.into_iter().enumerate() {
            let cut = recut(&whole.element.frame, cut, &element.frame)?;
            let is_here = |wood: &_| taken(&cut, wood).is_some();
            if wood.as_ref().is_none_or(is_here) {
                left.next_at(found.place(index));
                left.cuts.push(cut);
            }
        }
        Ok(left)
    }
}

impl Model {
    /// The joint for those of its elements that are among these, wherever they go: [`Joint::within`]. None as well if
    /// it fits here, but the pieces among these are not the ones that carry it.
    pub fn joint_among(&self, joint: &Joint, set: &BTreeSet<ElementId>) -> Option<Joint> {
        let rest = joint.within(&|id| set.contains(&id))?;
        let bodies = Bodies::new(self);
        let fits = |joint: &Joint| {
            joint.elements().into_iter().all(|id| {
                let length = self.element(id).map_or(0.0, Element::length);
                solve(&bodies, joint, id, (0.0, length)).is_ok()
            })
        };
        let is_whole = rest.elements().len() == joint.elements().len();
        (is_whole || fits(&rest) || !fits(joint)).then_some(rest)
    }

    /// The model with the pieces that a joint names put together to the timbers that its parameters name, as the joint
    /// sees them. The same model if there are none, or if the joint does not fit.
    pub fn united(&self, joint: &Joint) -> Cow<'_, Self> {
        if joint.pieces.is_empty() {
            return Cow::Borrowed(self);
        }
        let Ok(united) = United::of(self, joint) else {
            return Cow::Borrowed(self);
        };
        let mut model = self.clone();
        for whole in united.wholes {
            if model.replace_element(whole.name, whole.element).is_err() {
                return Cow::Borrowed(self);
            }
        }
        Cow::Owned(model)
    }
}
