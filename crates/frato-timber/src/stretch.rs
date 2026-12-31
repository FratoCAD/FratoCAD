//! Moves one side of a frame and takes the rest along: some timbers move, some stay, and those that
//! reach from one to the other get longer. Rafters that meet at a ridge are a hinge: if only one of the
//! two feet moves, the ridge goes to its place in between with the pitch or the height kept, or it stays
//! where it is.

mod frame;
mod ridge;
mod roof;
mod shape;

use std::collections::{BTreeMap, BTreeSet};

use frato_geom::DVec3;

use crate::element::{Element, ElementId, Kind};
use crate::ends::KeptCut;
use crate::error::{ModelError, Result};
use crate::joint::End;
use crate::model::Model;
use crate::settle::Motion;
use frame::{Ends, Joined, Link, Touched, inside};
use shape::{lengthened, moved_by, reaching, turned, widened};

/// A timber can only follow along its axis. More than this across it is too much, in millimetres.
const ACROSS: f64 = 0.1;
/// What rises by less than this share of its length lies level, and stands if it goes sideways by less.
const LEVEL: f64 = 0.02;
/// Lengths closer than this are the same.
const SAME: f64 = 1e-6;

/// What moves.
#[derive(Debug, Clone, PartialEq)]
pub enum Side {
    /// All that lies between two corners. Timbers with one end inside get longer there. In a direction
    /// in which the corners do not differ there is no limit.
    Box(DVec3, DVec3),
    /// These elements, and what is joined to nothing else. Timbers that are joined to them near one end
    /// and to something else beyond get longer, and so do posts that stand free if all goes up or down.
    Elements(BTreeSet<ElementId>),
}

/// What a roof keeps if only one of its sides moves.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Slope {
    /// The pitch of both sides. The ridge goes where the rafters meet then.
    Pitch,
    /// The height of the ridge. It goes sideways in the ratio of the two sides, and both get another
    /// pitch.
    Height,
    /// The place of the ridge. Only the side that moves gets another pitch.
    Ridge,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Stretch {
    pub side: Side,
    pub by: DVec3,
    pub slope: Slope,
    /// These are left alone.
    pub untouched: BTreeSet<ElementId>,
}

/// Why a timber was left as it was.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Left {
    /// It slants and would have to change its pitch.
    Slants,
    /// It would have to go askew.
    Across,
    /// It slants and would slide on `on`, which gets longer, but `past` is firm there and in its way.
    InTheWay { on: ElementId, past: ElementId },
    /// What moves and what stays are joined to it in turns, not one at each end.
    Mixed,
    /// It is joined to a timber at the ridge that moved, and to something that did not.
    Ridge,
    /// It is joined to a rafter that moved, and to something that did not.
    Rafter,
    /// A panel or a shape from another program.
    Shape,
}

/// What became of the elements.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Stretched {
    pub moved: Vec<ElementId>,
    /// They got longer or shorter, and may have moved as well.
    pub longer: Vec<ElementId>,
    /// They have another pitch, and may be longer or shorter.
    pub turned: Vec<ElementId>,
    /// They went with a ridge or a rafter, not by the distance given.
    pub carried: Vec<ElementId>,
    /// Of those that moved, the purlins that nobody chose and that went with the rafters on them, and what is joined
    /// to nothing else, such as their posts.
    pub under_rafters: Vec<ElementId>,
    /// By how much each ridge went between two sides of which one moved.
    pub ridges: Vec<DVec3>,
    pub left: Vec<(ElementId, Left)>,
    /// Cuts at the ends of timbers with another pitch that were neither plumb nor level and keep their angle.
    pub cuts: Vec<KeptCut>,
}

/// The work on one model: how it was, how it is so far, and what still has to move.
struct Work<'a> {
    before: &'a Model,
    after: &'a mut Model,
    stretch: &'a Stretch,
    joined: &'a Joined<'a>,
    /// The ends that go by the given distance and are not done yet.
    ends: BTreeMap<ElementId, Ends>,
    left: BTreeMap<ElementId, Left>,
    /// The frames of the rafters that moved or turned, before and after.
    motions: BTreeMap<ElementId, Motion>,
    /// These have their place, or the rafters keep their distance to them: they go with no rafter.
    settled: BTreeSet<ElementId>,
    done: Stretched,
}

impl Work<'_> {
    fn is_free(&self, id: ElementId) -> bool {
        !self.stretch.untouched.contains(&id)
    }

    /// Whether what is joined there goes by the given distance.
    fn goes_along(&self, link: &Link) -> bool {
        let Some(ends) = self.ends.get(&link.to) else {
            return false;
        };
        let Some(end) = ends.single() else {
            return true;
        };
        let to = self.before.element(link.to);
        to.is_some_and(|to| {
            let at_end = to.frame.point_to_local(link.place).x > to.length() / 2.0;
            at_end == (end == End::End)
        })
    }

    fn put(&mut self, id: ElementId, next: Element) -> Result<()> {
        if next.has_free_length()
            && next.length() <= 0.0
            && let Some(was) = self.before.element(id)
        {
            let (length, by) = (was.length(), was.length() - next.length());
            return Err(ModelError::NothingLeft { id, length, by });
        }
        self.ends.remove(&id);
        self.left.remove(&id);
        self.settled.insert(id);
        self.after.replace_element(id, next)?;
        Ok(())
    }

    /// How far the place where a timber is joined to another went, seen from the one.
    fn went(&self, id: ElementId, link: &Link) -> Option<DVec3> {
        let of = |model| self.joined.place(model, id, link);
        Some(of(&*self.after)? - of(self.before)?)
    }

    /// Slanting timbers without a partner at a ridge turn about the end that stays.
    fn turn_single(&mut self) -> Result<()> {
        if self.stretch.slope == Slope::Pitch {
            return Ok(());
        }
        let by = self.stretch.by;
        let single = self.ends.iter().filter_map(|(id, ends)| {
            let (element, end) = (self.before.element(*id)?, ends.single()?);
            let is_beam = element.has_free_length();
            let along = element.frame.x();
            let is_askew = shape::slants(along) && by.reject_from(along).length() > ACROSS;
            if !is_beam || !is_askew {
                return None;
            }
            let goes = |link: &Link| self.goes_along(link);
            let moving = self.joined.support(*id, end, &goes)?;
            let fixed = self
                .joined
                .support(*id, end.opposite(), &|link| !goes(link))?;
            let turned = turned(element, (fixed.place, DVec3::ZERO), (moving.place, by))?;
            let places = (moving.place, moving.place + by);
            let next = reaching(element, &turned, end, places);
            // The one stays and the other goes by the given distance, not with the rafter that turns between them.
            let held = [moving.at, fixed.at];
            Some((*id, (element.frame, turned.frame), next, held))
        });
        let single: Vec<_> = single.collect();
        for (id, motion, next, held) in single {
            self.settled.extend(held.into_iter().flatten());
            self.motions.insert(id, motion);
            self.put(id, next?)?;
            self.done.turned.push(id);
        }
        Ok(())
    }

    /// What goes as a whole moves, what reaches out gets longer along its axis.
    fn move_ends(&mut self) -> Result<()> {
        let by = self.stretch.by;
        for (id, ends) in std::mem::take(&mut self.ends) {
            let Some(element) = self.before.element(id) else {
                continue;
            };
            let Some(end) = ends.single() else {
                self.put(id, moved_by(element, by)?)?;
                self.done.moved.push(id);
                continue;
            };
            let along = element.frame.x();
            if !element.has_free_length() {
                self.left.insert(id, Left::Shape);
            } else if by.reject_from(along).length() > ACROSS {
                let why = if shape::slants(along) {
                    Left::Slants
                } else {
                    Left::Across
                };
                self.left.insert(id, why);
            } else {
                // What is joined to a rafter that turned goes to where that is now.
                let last = self.joined.outermost(id, end, &|_| true);
                let last = last.filter(|link| self.motions.contains_key(&link.to));
                let went = last.and_then(|link| self.went(id, &link)).unwrap_or(by);
                let next = lengthened(element, end, shape::sign(end) * went.dot(along))?;
                self.put(id, next)?;
                self.done.longer.push(id);
            }
        }
        Ok(())
    }

    /// Panels with some of their corners in the box get wider.
    fn widen_panels(&mut self) -> Result<()> {
        let Side::Box(a, b) = self.stretch.side else {
            return Ok(());
        };
        let panels = self.left.iter().filter(|(_, why)| **why == Left::Shape);
        let panels: Vec<ElementId> = panels.map(|(id, _)| *id).collect();
        for id in panels {
            let element = self.before.element(id);
            let is_in = |point| inside(point, a, b);
            let Some((element, next)) =
                element.and_then(|e| Some((e, widened(e, self.stretch.by, &is_in)?)))
            else {
                continue;
            };
            // If all corners go, at one face or the other, it moves and gets no other size.
            let is_whole = matches!(&element.kind, Kind::Panel { outline, thickness }
                if outline.outer().iter().all(|c| shape::is_chosen(element, *c, *thickness, &is_in)));
            if is_whole {
                self.put(id, moved_by(element, self.stretch.by)?)?;
                self.done.moved.push(id);
            } else {
                self.put(id, next)?;
                self.done.longer.push(id);
            }
        }
        Ok(())
    }

    fn finish(self) -> Stretched {
        let mut done = self.done;
        for list in [
            &mut done.moved,
            &mut done.longer,
            &mut done.turned,
            &mut done.carried,
        ] {
            list.sort_unstable();
            list.dedup();
        }
        done.left = self.left.into_iter().collect();
        done
    }
}

impl Model {
    /// Moves one side of a frame. Timbers between it and what stays get longer or shorter along their
    /// axis; fasteners, bores and cuts go with the place where they belong. What cannot follow is left as
    /// it was and named.
    pub fn stretch(&mut self, stretch: &Stretch) -> Result<Stretched> {
        let mut next = self.clone();
        let joined = Joined::of(self);
        let Touched {
            mut ends,
            mut left,
            under_rafters,
        } = match &stretch.side {
            Side::Box(a, b) => joined.in_box(&|point| inside(point, *a, *b)),
            Side::Elements(chosen) => joined.along_with(chosen, stretch),
        };
        ends.retain(|id, _| !stretch.untouched.contains(id));
        left.retain(|id, _| !stretch.untouched.contains(id));
        let mut work = Work {
            before: self,
            after: &mut next,
            stretch,
            joined: &joined,
            ends,
            left,
            motions: BTreeMap::new(),
            settled: BTreeSet::new(),
            done: Stretched::default(),
        };
        let ridges = work.bend_roofs()?;
        work.turn_single()?;
        work.move_ridges(&ridges)?;
        work.fit_collars(&ridges)?;
        work.carry()?;
        work.move_ends()?;
        work.widen_panels()?;
        let motions = std::mem::take(&mut work.motions);
        let mut done = work.finish();
        done.under_rafters.extend(under_rafters);
        let moved = &done.moved;
        done.under_rafters.retain(|id| moved.contains(id));
        next.settle_after(self, &motions)?;
        done.cuts = next.hold_ends(self, |_| true, &BTreeSet::new())?;
        next.hold_wood_after(self, &motions)?;
        *self = next;
        Ok(done)
    }
}
