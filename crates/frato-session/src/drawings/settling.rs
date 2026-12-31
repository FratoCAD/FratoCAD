//! Check the holds once at the end of the model command. Read only the affected stations, never
//! draw a page for a notice. Stored numbers can date from a much earlier plan edit.

mod features;
use features::Features;
use std::cell::{OnceCell, RefCell};
use std::collections::BTreeMap;
use std::sync::Arc;

use crate::engine::Engine;
use frato_command::Message;
use frato_drawing::{Direction, OwnShows, OwnWay};

use super::anchor::{Anchor, Away, On};
use super::on_side::Sides;
use super::on_wall::{Lost, Walls};
use super::own::{Kind, Own, whole_in};
use super::picture::language_of;
use super::shortened::{Ways, stations};
use super::stored::{Drawing, Drawings, source_of, view_of};
use crate::dimensions::Edit;
use crate::doc::Doc;
use crate::ground_plan::{Lie, figures};
use crate::tied::Place;

const NAMED: usize = 3;

fn measured(kind: &Kind) -> bool {
    matches!(
        kind,
        Kind::Dimension(_) | Kind::Angle(_) | Kind::Level(_) | Kind::Round(_)
    )
}

impl Drawings {
    pub(crate) fn measures_parts(&self) -> bool {
        self.iter().any(|plan| {
            plan.own.iter().any(|own| measured(&own.kind))
                || plan.changes.values().any(|change| !change.add.is_empty())
        })
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Why {
    Lost,
    Resting,
    Removed,
    Moved,
}

#[derive(Default)]
pub(crate) struct PlanChanges {
    named: Vec<(u64, String, Why)>,
    more: BTreeMap<u64, usize>,
    updated: Vec<Arc<Drawing>>,
}

impl PlanChanges {
    fn record(&mut self, plan: u64, key: String, why: Why) {
        if self.named.len() < NAMED {
            self.named.push((plan, key, why));
        } else {
            *self.more.entry(plan).or_default() += 1;
        }
    }

    pub(crate) fn of(before: &Doc, after: &Doc, edit: &mut Edit<'_>, engine: &Engine) -> Self {
        let mut changes = Self::default();
        if before.drawings.is_empty() {
            return changes;
        }
        let mut features = [before, after].map(|doc| Features::new(doc, engine));
        let house = OnceCell::new();
        let changed = before.constructions != after.constructions;
        let house_change = |anchor: &Anchor| {
            if !changed || !matches!(&**anchor, On::Wall { .. } | On::Side { .. }) {
                return None;
            }
            let sides =
                house.get_or_init(|| [before, after].map(|doc| Sides::all(Arc::new(doc.clone()))));
            let [old, new] = match &**anchor {
                On::Wall { wall } => sides.each_ref().map(|sides| wall.now(sides.walls())),
                On::Side { side } => sides.each_ref().map(|sides| side.now(sides, None)),
                _ => return None,
            };
            // Without a view, Unseen does not say that the face has gone.
            let present = |p| matches!(p, Ok(_) | Err(Lost::Unseen { .. }));
            if present(old) && !present(new) {
                Some(Why::Resting)
            } else if old.ok() != new.ok() {
                Some(Why::Moved)
            } else {
                None
            }
        };
        for plan in after.drawings.iter() {
            if !plan.own.iter().any(|own| measured(&own.kind)) && plan.changes.is_empty() {
                continue;
            }
            // A part sheet can still pass to an equal part after this step.
            if plan
                .part_shown()
                .is_some_and(|id| !after.contains(frato_timber::ElementId(id)))
            {
                continue;
            }
            let needs = |anchor: &Anchor| match &**anchor {
                On::Part(place) => place.part().is_some_and(|id| {
                    before.contains(id)
                        && (edit.needs_follow(id)
                            || place.now(&before.model) != place.now(&after.model))
                }),
                On::Cut { .. } | On::Hole { .. } | On::Crossing { .. } => {
                    anchor.parts().into_iter().any(|id| edit.needs_follow(id))
                }
                _ => house_change(anchor).is_some(),
            };
            let own = plan.own.iter().filter(|own| measured(&own.kind));
            let others = plan.changes.values().flat_map(|c| &c.add);
            if !own
                .flat_map(|own| own.kind.places())
                .chain(others)
                .any(needs)
            {
                continue;
            }
            let mut next = Drawing::clone(plan);
            let mut gone = Vec::new();
            for own in &mut next.own {
                if !measured(&own.kind) {
                    continue;
                }
                let places = own.kind.places();
                let deleted = |anchor: &&Anchor| match &***anchor {
                    On::Part(place) => {
                        place.part().is_some_and(|id| before.contains(id))
                            && place.is_gone(&after.model)
                    }
                    _ => false,
                };
                if !places.is_empty() && places.iter().all(deleted) {
                    gone.push(own.id);
                    changes.record(plan.id, own.key(), Why::Removed);
                    continue;
                }
                let mut hold = Holds {
                    edit,
                    features: &mut features,
                    plan,
                    view: &own.view,
                    before,
                    after,
                };
                let mut moved_feature = false;
                let resting = places.iter().any(|a| {
                    match house_change(a).or_else(|| hold.feature_change(a)) {
                        Some(Why::Resting) => true,
                        Some(_) => {
                            moved_feature = true;
                            false
                        }
                        None => false,
                    }
                });
                let free = places.iter().any(|a| a.is_free());
                let lost = hold.settle(own.kind.places_mut());
                if moved_feature
                    && !resting
                    && let Some(sides) = house.get()
                    && let Kind::Dimension(line) = &mut own.kind
                    && line.way == OwnWay::Straight
                    && line.beside_points().next().is_none()
                    && let [first, last] = line.points.as_mut_slice()
                    && let (On::Side { side: from }, On::Side { side: to }) =
                        (&*first.place, &mut *last.place)
                    && let Some(sight) = fixed(plan, &own.view, after).and_then(Direction::toward)
                    && to.across_roof(from, sides, sight).is_some()
                {
                    line.go_by_points();
                }
                if resting {
                    changes.record(plan.id, own.key(), Why::Resting);
                } else if lost {
                    changes.record(plan.id, own.key(), Why::Lost);
                } else if free
                    && let Some(old) = before.drawings.get(plan.id)
                    && let Some(was) = old.own.iter().find(|was| was.id == own.id)
                    && (moved_feature || moved(before, after, was, own))
                {
                    let then = numbers(before, old, was, engine);
                    if then.is_none() || then != numbers(after, plan, own, engine) {
                        changes.record(plan.id, own.key(), Why::Moved);
                    }
                }
            }
            for id in gone {
                next.remove_own(id);
            }
            for (key, change) in &mut next.changes {
                let mut hold = Holds {
                    edit,
                    features: &mut features,
                    plan,
                    view: view_of(key),
                    before,
                    after,
                };
                let changed = change.add.iter().any(|a| {
                    house_change(a).or_else(|| hold.feature_change(a)) == Some(Why::Resting)
                });
                if hold.settle(&mut change.add) || changed {
                    changes.record(
                        plan.id,
                        key.clone(),
                        if changed { Why::Resting } else { Why::Lost },
                    );
                }
            }
            if next != **plan {
                changes.updated.push(Arc::new(next));
            }
        }
        changes
    }

    pub(crate) fn apply(&mut self, drawings: &mut Drawings) {
        for plan in self.updated.drain(..) {
            drawings.put(plan);
        }
    }

    pub(crate) fn notice(self, before: &Doc, after: &Doc, engine: &Engine) -> Option<Message> {
        if self.named.is_empty() {
            return None;
        }
        let mut english = Vec::new();
        let mut german = Vec::new();
        for (id, key, why) in self.named {
            let Some(plan) = before.drawings.get(id) else {
                continue;
            };
            let mut line = format!("Plan {id} „{}“, {key}", plan.name);
            let mut different = false;
            if let Some(number) = whole_in(&key)
                && let Some(old) = plan.own.iter().find(|own| own.id == number)
                && let Some(was) = numbers(before, plan, old, engine)
            {
                line.push_str(&format!(": {was}"));
                if let Some(next) = after.drawings.get(id)
                    && let Some(own) = next.own.iter().find(|own| own.id == number)
                    && let Some(now) = numbers(after, next, own, engine)
                    && now != was
                {
                    line.push_str(&format!(" → {now}"));
                    different = true;
                }
            }
            let (en, de) = match why {
                Why::Removed => (" (removed)", " (entfernt)"),
                Why::Resting if !different => (" (resting)", " (ruht)"),
                Why::Lost if !different => (
                    " (a point no longer lies on the timber)",
                    " (ein Punkt liegt nicht mehr am Holz)",
                ),
                _ => ("", ""),
            };
            english.push(format!("{line}{en}"));
            german.push(format!("{line}{de}"));
        }
        for (id, count) in self.more {
            english.push(format!("+{count} on plan {id}"));
            german.push(format!("+{count} auf Plan {id}"));
        }
        Some(Message::new(
            format!(
                "Check these dimensions. A point lost its hold or moved: {}.",
                english.join("; ")
            ),
            format!(
                "Diese Maße prüfen. Ein Punkt hat seinen Halt verloren oder sich verschoben: {}.",
                german.join("; ")
            ),
        ))
    }
}

fn moved(before: &Doc, after: &Doc, was: &Own, now: &Own) -> bool {
    was.kind
        .places()
        .iter()
        .zip(now.kind.places())
        .any(|(a, b)| match (&***a, &**b) {
            (On::Part(a), On::Part(b)) => a.now(&before.model) != b.now(&after.model),
            _ => false,
        })
}

struct Holds<'a, 'doc, 'parts> {
    edit: &'a mut Edit<'doc>,
    features: &'a mut [Features<'parts>; 2],
    plan: &'a Drawing,
    view: &'a str,
    before: &'a Doc,
    after: &'a Doc,
}

impl Holds<'_, '_, '_> {
    fn feature_change(&mut self, anchor: &Anchor) -> Option<Why> {
        if !matches!(
            &**anchor,
            On::Cut { .. } | On::Hole { .. } | On::Crossing { .. }
        ) || !anchor
            .parts()
            .into_iter()
            .any(|id| self.edit.needs_follow(id))
        {
            return None;
        }
        let [old, new] = &mut *self.features;
        let direction = fixed(self.plan, self.view, self.after);
        let was = old.at(anchor, direction)?;
        match new.at(anchor, direction) {
            None => Some(Why::Resting),
            Some(now) if now != was => Some(Why::Moved),
            _ => None,
        }
    }

    fn settle<'a>(self, anchors: impl IntoIterator<Item = &'a mut Anchor>) -> bool {
        let mut lost = false;
        let toward = OnceCell::new();
        for anchor in anchors {
            let On::Part(place) = &mut **anchor else {
                continue;
            };
            let Some(id) = place.part() else { continue };
            if !self.before.contains(id) || !self.edit.needs_follow(id) {
                continue;
            }
            let Some(was) = place.now(&self.before.model) else {
                continue;
            };
            let sight =
                || *toward.get_or_init(|| fixed(self.plan, self.view, self.after)?.toward());
            let [old, new] = &mut *self.features;
            // If only the depth of a rebuilt part changed, the very same point is still
            // there on the plan. Do not hand it to the new skin in front of it.
            if self.edit.lost(id)
                && let Some(now) = place.now(&self.after.model)
                && sight().is_some_and(|way| (now - was).cross(way).length() < 1e-6)
                && let Some(surfaces) = new.measured.surfaces(place, sight())
            {
                lost |= old
                    .measured
                    .surfaces(place, sight())
                    .is_some_and(|n| n > surfaces);
                continue;
            }
            let Some(mut next) = self.edit.follow(place) else {
                continue;
            };
            if next.part() != Some(id) {
                lost = true;
                if let Some(other) = next.part()
                    && !self.shows(other.0)
                {
                    next = Place::free(was);
                }
            } else if next
                .now(&self.after.model)
                .is_some_and(|at| at.distance(was) < 1e-6)
            {
                lost |=
                    old.measured.surfaces(place, sight()) > new.measured.surfaces(&next, sight());
            }
            *place = next;
        }
        lost
    }

    fn shows(&self, id: u64) -> bool {
        if self
            .plan
            .view(self.view)
            .is_some_and(|v| v.show.without.contains(&id))
        {
            return false;
        }
        let source = source_of(self.view).0;
        let request = if source == 1 {
            self.plan.request()
        } else {
            self.plan.request_from(source, &self.after.model)
        };
        request.is_some_and(|r| {
            r.scope
                .parts_in(self.after)
                .contains(&frato_timber::ElementId(id))
        })
    }
}

fn fixed(plan: &Drawing, view: &str, doc: &Doc) -> Option<Direction> {
    let (source, key) = source_of(view);
    let request = if source == 1 {
        plan.request()?
    } else {
        plan.request_from(source, &doc.model)?
    };
    request.fixed_direction(key)
}

/// Measurements which need the actual picture (visibility, layout of running
/// sums, automatic views) are named without guessing a number. The first source sets the units.
fn numbers(doc: &Doc, plan: &Drawing, own: &Own, engine: &Engine) -> Option<String> {
    let first = plan.request()?;
    let (source, key) = source_of(&own.view);
    let further;
    let request = if source == 1 {
        &first
    } else {
        further = plan.request_from(source, &doc.model)?;
        &further
    };
    if first.permit.is_some()
        || request.permit.is_some()
        || plan.changes.iter().any(|(key, change)| {
            change.hidden && (key == &own.view || super::own::id_in(key) == Some(own.id))
        })
        || plan
            .view(&own.view)
            .is_none_or(|view| view.away || view.piece.is_some())
    {
        return None;
    }
    let mut walls = None;
    let direction = if let Some(ground) = &request.ground {
        if key != "ground" {
            return None;
        }
        let parts = request.scope.parts_in(doc);
        let shown = doc.walls_among(&parts);
        let timber = doc.timber_prints_among(|| parts);
        walls = Walls::of(ground, &shown, doc);
        Lie::along_all(&shown, &timber).direction()
    } else {
        request.fixed_direction(key)?
    };
    let [right, up] = direction.axes()?;
    let ways = Ways { right, up };
    let measured = RefCell::new(Features::new(doc, engine));
    let named = |point: &Anchor| measured.borrow_mut().at(point, Some(direction));
    let at = |point: &Anchor| match &**point {
        On::Part(place) => place.now(&doc.model).ok_or(Away::Part),
        On::Wall { wall } => wall
            .now(walls.as_ref().ok_or(Away::Unseen)?)
            .map_err(Away::Wall),
        On::Hole { .. } | On::Cut { .. } | On::Crossing { .. } => {
            named(point).map(|p| p.0).ok_or(Away::Piece)
        }
        _ => Err(Away::Unseen),
    };
    let language = language_of(&first);
    let writing = *plan.writing;
    match &own.kind {
        Kind::Dimension(line) if line.shows == OwnShows::Each => {
            let (_, feet) = stations(line, ways, at).ok()?;
            let units = figures(first.ground.is_some_and(|ask| ask.metres));
            let lengths = feet
                .iter()
                .zip(feet.iter().skip(1))
                .map(|(from, to)| line.text.length(to.0 - from.0, writing, units, language));
            (feet.len() >= 2).then(|| lengths.collect::<Vec<_>>().join(" / "))
        }
        Kind::Angle(angle) => {
            let points = angle
                .points
                .iter()
                .map(at)
                .collect::<Result<Vec<_>, _>>()
                .ok()?;
            let (_, [a, b]) = angle.at_points(&points)?.sides(|p| ways.flat(p))?;
            Some(angle.text.angle(a.angle_to(b), language))
        }
        Kind::Round(mark) => Some(
            mark.text
                .round(named(&mark.at)?.1?, mark.is_radius, language),
        ),
        Kind::Level(mark) if up.z > 1.0 - 1e-6 => {
            Some(mark.text.height(at(&mark.at).ok()?.z, writing, language))
        }
        _ => None,
    }
}
