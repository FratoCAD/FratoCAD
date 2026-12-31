//! What goes with a ridge or a rafter: ridge purlins and the posts under them, collar beams, battens.

use std::collections::{BTreeMap, BTreeSet};

use frato_geom::DVec3;

use super::frame::{Joined, Link};
use super::roof::Ridge;
use super::shape::{is_level, is_upright, lengthened, moved_by, sign, slants};
use super::{ACROSS, Left, SAME, Work};
use crate::element::{Element, ElementId};
use crate::error::Result;
use crate::joint::{End, JointParams};

/// How something goes with a ridge: as a whole, and a post also at its upper end.
#[derive(Clone, Copy)]
struct Goes {
    by: DVec3,
    up: f64,
}

/// The upper end of a post.
fn top(element: &Element) -> End {
    if element.frame.x().z > 0.0 {
        End::End
    } else {
        End::Start
    }
}

impl Joined<'_> {
    fn is_post(&self, id: ElementId) -> bool {
        let element = self.model.element(id);
        element.is_some_and(|e| e.has_free_length() && is_upright(e.frame.x()))
    }

    /// What goes along with timbers at a ridge, and what is joined to them and cannot. A post slides
    /// along the beam it stands on, a brace between the post and the ridge purlin goes with both.
    fn hangs_on(
        &self,
        tops: &BTreeSet<ElementId>,
        went: DVec3,
        untouched: &BTreeSet<ElementId>,
    ) -> (BTreeMap<ElementId, Goes>, Vec<ElementId>) {
        let aside = went.with_z(0.0);
        let at_top = |id: ElementId| self.links(id).iter().any(|l| tops.contains(&l.to));
        // Along these something can slide.
        let is_rail = |id: ElementId| {
            let along = self.model.element(id).map(|element| element.frame.x());
            if tops.contains(&id) {
                false
            } else if aside.length() <= ACROSS {
                !at_top(id)
            } else {
                along.is_some_and(|x| is_level(x) && aside.reject_from(x).length() <= ACROSS)
            }
        };
        let rafters = self.pairs.iter().flat_map(|p| [p.first.0, p.second.0]);
        let rafters: BTreeSet<ElementId> = rafters.collect();
        let mut hung = BTreeSet::new();
        let mut open: Vec<ElementId> = tops.iter().copied().collect();
        while let Some(id) = open.pop() {
            for link in self.links(id) {
                let to = link.to;
                let is_apart = tops.contains(&to) || rafters.contains(&to);
                if !is_apart && !untouched.contains(&to) && !is_rail(to) && hung.insert(to) {
                    open.push(to);
                }
            }
        }
        // What is held by something that stays cannot go, but a strut holds no post.
        let is_strut = |id: ElementId| {
            let element = self.model.element(id);
            element.is_some_and(|e| slants(e.frame.x()))
        };
        let mut stuck = Vec::new();
        loop {
            let is_held = |link: &Link| {
                let to = link.to;
                let is_firm = !hung.contains(&to) && !tops.contains(&to) && !is_rail(to);
                is_firm && (rafters.contains(&to) || !is_strut(to))
            };
            let held = hung.iter().copied();
            let held = held.filter(|id| self.links(*id).iter().any(is_held));
            let held: Vec<ElementId> = held.collect();
            if held.is_empty() {
                break;
            }
            for id in held {
                hung.remove(&id);
                stuck.push(id);
            }
        }
        stuck.retain(|id| {
            let mut links = self.links(*id).iter();
            links.any(|link| hung.contains(&link.to) || tops.contains(&link.to))
        });

        let post = Goes {
            by: aside,
            up: went.z,
        };
        let whole = Goes { by: went, up: 0.0 };
        let mut goes: BTreeMap<ElementId, Goes> = BTreeMap::new();
        let mut open = Vec::new();
        for id in tops {
            goes.insert(*id, if self.is_post(*id) { post } else { whole });
            if !self.is_post(*id) {
                open.push(*id);
            }
        }
        while let Some(id) = open.pop() {
            for link in self.links(id) {
                if !hung.contains(&link.to) || goes.contains_key(&link.to) {
                    continue;
                }
                let element = self.model.element(link.to);
                let stands_under = self.is_post(link.to)
                    && element.is_some_and(|post| {
                        let along = post.frame.point_to_local(link.place).x;
                        (along > post.length() / 2.0) == (top(post) == End::End)
                    });
                if stands_under {
                    goes.insert(link.to, post);
                } else if went.z.abs() > ACROSS
                    && self.links(link.to).iter().any(|link| is_rail(link.to))
                {
                    // It would have to go up and stay on its beam.
                    hung.remove(&link.to);
                    stuck.push(link.to);
                } else {
                    goes.insert(link.to, whole);
                    open.push(link.to);
                }
            }
        }
        for id in hung {
            goes.entry(id).or_insert(Goes { by: aside, up: 0.0 });
        }
        (goes, stuck)
    }
}

impl Work<'_> {
    /// Ridge purlins go where the ridge went, and take along what hangs on them.
    pub(super) fn move_ridges(&mut self, ridges: &[Ridge<'_>]) -> Result<()> {
        // Rafters in a row all have to go the same way.
        let mut ways: BTreeMap<ElementId, Option<DVec3>> = BTreeMap::new();
        for ridge in ridges {
            for top in &ridge.pair.tops {
                let way = ways.entry(*top).or_insert(Some(ridge.went));
                if way.is_some_and(|way| way.distance(ridge.went) > ACROSS) {
                    *way = None;
                }
            }
        }
        let bent = ridges.iter().filter(|ridge| ridge.is_bent);
        let bent: BTreeSet<ElementId> = bent.flat_map(|r| r.pair.tops.iter().copied()).collect();
        let mut groups: Vec<(DVec3, BTreeSet<ElementId>)> = Vec::new();
        for id in bent {
            if !self.is_free(id) {
                continue;
            }
            let Some(way) = ways.get(&id).copied().flatten() else {
                self.ends.remove(&id);
                self.left.insert(id, Left::Ridge);
                continue;
            };
            let known = groups.iter_mut().find(|(w, _)| w.distance(way) <= ACROSS);
            match known {
                Some((_, tops)) => {
                    tops.insert(id);
                }
                None => groups.push((way, BTreeSet::from([id]))),
            }
        }
        for (went, tops) in groups {
            let (goes, stuck) = self.joined.hangs_on(&tops, went, &self.stretch.untouched);
            for (id, goes) in goes {
                let Some(element) = self.before.element(id) else {
                    continue;
                };
                let mut next = moved_by(element, goes.by)?;
                if goes.up.abs() > SAME {
                    next = lengthened(&next, top(element), goes.up)?;
                    self.done.longer.push(id);
                }
                self.put(id, next)?;
                if goes.by.length() > SAME {
                    self.done.carried.push(id);
                }
            }
            if went.length() > ACROSS {
                for id in stuck {
                    if !self.ends.contains_key(&id) && !self.settled.contains(&id) {
                        self.left.insert(id, Left::Ridge);
                    }
                }
            }
        }
        Ok(())
    }

    /// Collar beams reach from the one rafter to the other as before.
    pub(super) fn fit_collars(&mut self, ridges: &[Ridge<'_>]) -> Result<()> {
        for ridge in ridges.iter().filter(|ridge| ridge.is_bent) {
            for id in &ridge.pair.collars {
                let Some(element) = self.before.element(*id).filter(|_| self.is_free(*id)) else {
                    continue;
                };
                let at = |rafter: ElementId| {
                    let link = self.joined.links(*id).iter().find(|l| l.to == rafter)?;
                    let along = self.joined.along(*id, link.place)?;
                    Some((along, self.went(*id, link)?))
                };
                let ends = at(ridge.pair.first.0).zip(at(ridge.pair.second.0));
                let Some((first, second)) = ends else {
                    self.left.insert(*id, Left::Rafter);
                    continue;
                };
                let (start, end) = if first.0 < second.0 {
                    (first.1, second.1)
                } else {
                    (second.1, first.1)
                };
                let along = element.frame.x();
                let mut next = element.clone();
                for (end, went) in [(End::Start, start), (End::End, end)] {
                    let further = sign(end) * went.dot(along);
                    if further.abs() > SAME {
                        next = lengthened(&next, end, further)?;
                    }
                }
                let is_longer = (next.length() - element.length()).abs() > SAME;
                self.put(*id, next)?;
                if is_longer {
                    self.done.longer.push(*id);
                }
            }
        }
        Ok(())
    }

    /// What is joined to nothing but rafters that moved or turned goes with them.
    pub(super) fn carry(&mut self) -> Result<()> {
        let joined = self.joined;
        let on_rafters = self.motions.keys().flat_map(|id| joined.links(*id));
        let on_rafters: BTreeSet<ElementId> = on_rafters.map(|link| link.to).collect();
        for id in on_rafters {
            let is_open = self.is_free(id) && !self.settled.contains(&id);
            let Some(element) = self.before.element(id).filter(|_| is_open) else {
                continue;
            };
            let links = joined.links(id);
            if !links.iter().all(|link| self.motions.contains_key(&link.to)) {
                if !self.ends.contains_key(&id) {
                    self.left.entry(id).or_insert(Left::Rafter);
                }
                continue;
            }
            match self.carried(id, element) {
                Some(next) => {
                    let by = next.frame.origin() - element.frame.origin();
                    let is_turned =
                        next.frame.x() != element.frame.x() || next.frame.y() != element.frame.y();
                    let is_given = by.distance(self.stretch.by) <= SAME && !is_turned;
                    self.put(id, next)?;
                    if is_given {
                        self.done.moved.push(id);
                    } else {
                        self.done.carried.push(id);
                    }
                }
                None => {
                    self.ends.remove(&id);
                    self.left.insert(id, Left::Rafter);
                }
            }
        }
        Ok(())
    }

    /// Where an element is that goes with the rafters it is joined to. `None` if they go different ways.
    fn carried(&self, id: ElementId, element: &Element) -> Option<Element> {
        // A purlin stays upright under its rafters.
        let is_purlin = |link: &Link| {
            let joint = self.before.joint(link.joint).map(|joint| &joint.params);
            matches!(joint, Some(JointParams::Birdsmouth(p)) if p.purlin == id)
        };
        let links = self.joined.links(id);
        let stays_upright = links.iter().any(is_purlin);
        let mut found: Option<Element> = None;
        for link in links {
            if stays_upright && !is_purlin(link) {
                continue;
            }
            let (was, is) = self.motions.get(&link.to)?;
            let frame = if stays_upright {
                let place = is.point_to_world(was.point_to_local(link.place));
                element.frame.moved(place - link.place).ok()?
            } else if was.x() == is.x() && was.y() == is.y() {
                let by = is.origin() - was.origin();
                element.frame.moved(by).ok()?
            } else {
                is.compose(&was.relative(&element.frame).ok()?).ok()?
            };
            let reach = DVec3::splat(1000.0);
            let is_same = |known: &Element| {
                let gap = |local| {
                    let known = known.frame.point_to_world(local);
                    known.distance(frame.point_to_world(local))
                };
                gap(DVec3::ZERO) <= ACROSS && gap(reach) <= ACROSS
            };
            match &found {
                Some(known) if !is_same(known) => return None,
                Some(_) => {}
                None => {
                    found = Some(Element {
                        frame,
                        ..element.clone()
                    });
                }
            }
        }
        found.filter(|next| next.validate().is_ok())
    }
}
