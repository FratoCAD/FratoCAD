//! Things on a plan that belong together, their order, and copies of them on the same plan or on another one.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use frato_command::{CommandError, Message, Outcome, plural};
use frato_geom::{DVec2, DVec3};
use serde_json::json;

use super::drawn::SignOf;
use super::placing::{Base, base_in, fine, need_room};
use super::{Kind, Own, own_key, whole_in};
use crate::commands::refused;
use crate::drawings::anchor::{Anchor, Away, On};
use crate::drawings::commands::{find, unknown_key};
use crate::drawings::own_commands::full;
use crate::drawings::picture::Page;
use crate::drawings::stored::{Change, Drawing};
use crate::params::{Args, bad, need};
use crate::session::Session;
use crate::tied::Place;

/// A copy on the same plan lies so far beside what it is a copy of, in mm on the paper.
const BESIDE: f64 = 5.0;

/// The number in the key of a group, `group/3`.
fn group_in(key: &str) -> Option<u64> {
    let id = key.strip_prefix("group/")?.parse().ok()?;
    (key == format!("group/{id}")).then_some(id)
}

/// Keys with those of the things of a group in the place of its own.
pub(in crate::drawings) fn with_members(
    drawing: &Drawing,
    keys: &[String],
) -> Result<Vec<String>, CommandError> {
    let mut all = Vec::with_capacity(keys.len());
    for key in keys {
        let Some(group) = group_in(key) else {
            all.push(key.clone());
            continue;
        };
        let count = all.len();
        let own = drawing.own.iter().filter(|own| own.group == Some(group));
        all.extend(own.map(Own::key));
        if all.len() == count {
            return Err(unknown_key(key));
        }
    }
    Ok(all)
}

/// How many things lost what they hung on, and how many could not come along at all.
#[derive(Debug, Default)]
struct Lost {
    loose: usize,
    left: usize,
}

impl Lost {
    fn said(&self) -> impl Iterator<Item = Message> {
        let Self { loose, left } = *self;
        let loose = (loose > 0).then(|| {
            Message::new(
                format!(
                    "{loose} {} on no part there and will not follow the model.",
                    plural(loose, "of them hangs", "of them hang")
                ),
                format!(
                    "Ohne Teil, an dem sie dort hängen: {loose}. Das bleibt stehen, wenn sich das Modell ändert.",
                ),
            )
        });
        let left = (left > 0).then(|| {
            Message::new(
                format!(
                    "{left} left out: that plan does not show what {} about.",
                    plural(left, "it is", "they are")
                ),
                format!(
                    "{left} {} nicht mit: Der Plan zeigt nicht, worum es dabei geht.",
                    plural(left, "kam", "kamen")
                ),
            )
        });
        loose.into_iter().chain(left)
    }
}

impl Kind {
    /// Puts its points elsewhere. `ratio` is how much longer a length in its plane becomes.
    pub(super) fn carry(&mut self, to: impl Fn(DVec2) -> DVec2, ratio: f64) {
        for at in self.points_mut() {
            *at = fine(to(DVec2::from_array(*at)));
        }
        if let Self::Picture(own) = self {
            own.width *= ratio;
        }
    }
}

/// The view of another plan in which the same is seen in the same way as in `from`.
fn same_view(from: &Base, there: &Page, near: DVec2) -> Option<Base> {
    let Base::View(view) = from else {
        return Some(Base::Sheet);
    };
    let is_alike = |a: DVec3, b: DVec3| a.dot(b) > 1.0 - 1e-9;
    let alike = there.sheet.views.iter();
    let alike = alike.filter(|own| is_alike(own.right, view.right) && is_alike(own.up, view.up));
    let mut alike: Vec<_> = alike.collect();
    // The one that shows the place goes before one that only looks the same way.
    alike.sort_by_key(|own| {
        let at = Base::View(Box::new((*own).clone())).paper_of(near);
        let is_in = at.cmpge(own.low).all() && at.cmple(own.high).all();
        (own.key != view.key, !is_in)
    });
    let own = alike.first()?;
    Some(Base::View(Box::new((*own).clone())))
}

impl Session {
    /// The things that somebody put on a plan with these keys, in their order there.
    pub(super) fn own_ids(
        &mut self,
        drawing: &Arc<Drawing>,
        args: &Args,
    ) -> Result<BTreeSet<u64>, CommandError> {
        let mut ids = BTreeSet::new();
        for key in with_members(drawing, need(args.keys("things"), "things")?)? {
            let id = whole_in(&key).filter(|id| drawing.own.iter().any(|own| own.id == *id));
            if let Some(id) = id {
                ids.insert(id);
                continue;
            }
            let page = self.page_now(drawing)?;
            find(&page.sheet, &key).ok_or_else(|| unknown_key(&key))?;
            return Err(bad(
                "things",
                format!(
                    "“{key}” is drawn by the program; this goes only with what was put there by hand"
                ),
                format!(
                    "„{key}“ zeichnet das Programm; das geht nur mit Dingen, die von Hand gesetzt sind"
                ),
            ));
        }
        if ids.is_empty() {
            return Err(bad(
                "things",
                "name at least one",
                "Mindestens eines nennen",
            ));
        }
        Ok(ids)
    }

    pub(in crate::drawings) fn drawing_group(
        &mut self,
        args: &Args,
    ) -> Result<Outcome, CommandError> {
        let old = self.drawing_of(args)?;
        let ids = self.own_ids(&old, args)?;
        let mut next = Drawing::clone(&old);
        let is_apart = args.flag("apart") == Some(true);
        let group = (!is_apart).then(|| free_group(&next));
        if ids.len() < 2 && !is_apart {
            return Err(bad(
                "things",
                "a group needs at least two things",
                "Eine Gruppe braucht mindestens zwei Dinge",
            ));
        }
        for own in next.own.iter_mut().filter(|own| ids.contains(&own.id)) {
            own.group = group;
        }
        if next == *old {
            return Err(refused(
                "None of them is in a group.",
                "Keines davon ist in einer Gruppe.",
            ));
        }
        let label = if is_apart {
            Message::new("Take a group apart", "Gruppe auflösen")
        } else {
            Message::new("Group on the plan", "Gruppe im Plan")
        };
        let mut outcome = self.put_drawing(label, &old, next)?;
        let keys: Vec<String> = ids.into_iter().map(own_key).collect();
        outcome.value = json!({
            "drawing": old.id,
            "things": keys,
            "group": group.map(|group| format!("group/{group}")),
        });
        Ok(outcome)
    }

    pub(in crate::drawings) fn drawing_order(
        &mut self,
        args: &Args,
    ) -> Result<Outcome, CommandError> {
        let old = self.drawing_of(args)?;
        let ids = self.own_ids(&old, args)?;
        let mut next = Drawing::clone(&old);
        let is_back = args.choice("to") == Some("back");
        // A stable order: false goes first.
        next.own.sort_by_key(|own| ids.contains(&own.id) != is_back);
        if next == *old {
            return Err(refused("It lies there already.", "Da liegt es schon."));
        }
        let label = Message::new("Order on the plan", "Reihenfolge im Plan");
        self.put_drawing(label, &old, next)
    }

    pub(in crate::drawings) fn drawing_copy_things(
        &mut self,
        args: &Args,
    ) -> Result<Outcome, CommandError> {
        let from = self.drawing_of(args)?;
        let is_there = |id: u64| from.own.iter().any(|own| own.id == id);
        let keys = args.keys("things").into_iter().flatten();
        if keys.filter_map(|key| whole_in(key)).any(|id| !is_there(id)) {
            return Err(refused(
                "What was to be copied is no longer on its plan. Undo what took it away, or copy something else.",
                "Was kopiert werden sollte, ist nicht mehr auf seinem Plan. Mach das Entfernen rückgängig, oder kopier etwas anderes.",
            ));
        }
        let ids = self.own_ids(&from, args)?;
        let to = match args.count("to") {
            None => Arc::clone(&from),
            Some(id) => self.drawing_numbered(id, "to")?,
        };
        let is_same = from.id == to.id;
        let given = [args.number("right"), args.number("up")];
        if is_same
            && given.iter().any(Option::is_some)
            && given.iter().flatten().all(|by| *by == 0.0)
        {
            return Err(bad(
                "right",
                "the copy would lie right on what it is a copy of",
                "Die Kopie läge genau auf dem Original",
            ));
        }
        let page = self.page_now(&from)?;
        let there = self.page_now(&to)?;
        let by = if is_same && given == [None, None] {
            DVec2::new(BESIDE, -BESIDE)
        } else {
            DVec2::from_array(given.map(Option::unwrap_or_default))
        };
        let things: Vec<&Own> = from
            .own
            .iter()
            .filter(|own| ids.contains(&own.id))
            .collect();
        need_room(&to, things.iter().map(|own| &own.kind))?;

        let mut next = self.to_put_on(&to);
        let mut groups = BTreeMap::new();
        let mut left_cuts = Vec::new();
        let (mut made, mut lost) = (Vec::new(), Lost::default());
        for own in things {
            let base = base_in(&page, &from, own.id)?;
            let copy = self.carried(own, (&page, &base), &there, &mut lost)?;
            let Some((kind, view)) = copy else {
                if own.has_cut() {
                    let scene = page.seen.scene(&own.view, &self.history.state().model);
                    let cut = own
                        .kind
                        .places()
                        .into_iter()
                        .find(|p| matches!(&***p, On::Cut { .. }));
                    if let Some(cut) = cut {
                        let name = cut.said(frato_drawing::OwnWay::Level, scene);
                        let other = to
                            .part_shown()
                            .is_some_and(|id| !cut.parts().iter().any(|part| part.0 == id));
                        left_cuts.push(if other {
                            Message::new(
                                format!("Not copied: the other sheet shows a different timber. {}.", name.en),
                                format!("Nicht kopiert: Das andere Blatt zeigt ein anderes Holz. {}.", name.de),
                            )
                        } else {
                            Message::new(
                                format!("Not copied: this corner is not visible in both views. {}.", name.en),
                                format!("Nicht kopiert: Diese Ecke ist nicht in beiden Ansichten sichtbar. {}.", name.de),
                            )
                        });
                    }
                }
                lost.left += 1;
                continue;
            };
            let id = next.put_own(view.key(), kind).ok_or_else(full)?;
            let group = own.group.map(|group| {
                let free = free_group(&next);
                *groups.entry(group).or_insert(free)
            });
            if let Some(new) = next.own_mut(id) {
                new.group = group;
                new.rest.clone_from(&own.rest);
            }
            copy_changes(&from, own.id, &mut next, id);
            if by != DVec2::ZERO {
                self.move_copy(&mut next, &there, (id, &view), by)?;
            }
            made.push(id);
        }
        if made.is_empty() {
            if let Some(why) = left_cuts.into_iter().next() {
                return Err(CommandError::Refused(why));
            }
            return Err(refused(
                "None of it can stand there: what it measures or shows is not on that plan.",
                "Nichts davon kann dort stehen: Was es misst oder zeigt, ist nicht auf diesem Plan.",
            ));
        }
        let label = Message::new("Copy on the plan", "Kopie im Plan");
        let mut outcome = self.put_changed(label, &to, next, &made)?;
        outcome.notes.extend(lost.said());
        outcome.notes.extend(left_cuts);
        Ok(outcome)
    }

    /// A thing as it stands on another page at the same place of the building or, where that is not seen, of the paper.
    /// None if there is nothing there for it.
    fn carried(
        &self,
        own: &Own,
        (page, base): (&Page, &Base),
        there: &Page,
        lost: &mut Lost,
    ) -> Result<Option<(Kind, Base)>, CommandError> {
        let around = self.around(&page.seen);
        let model = around.model;
        let here = page.seen.scene(base.key(), model);
        // What sleeps has no place that could be found there, and of what a newer version knows nobody can tell.
        if own.now(here, &around).is_err() {
            return Ok(None);
        }
        let shift = around.shift(&own.view, own.hold.as_deref());
        let mut kind = own.kind.clone();
        let mut places = kind.places().into_iter();
        let tip = places.find_map(|place| place.now(here).ok());
        let near = match (tip, kind.points_mut().first()) {
            (Some(tip), _) => base.flat(tip),
            (None, Some(at)) => DVec2::from_array(**at) + shift,
            (None, None) => return Ok(None),
        };
        let has_cut = own.has_cut();
        let is_drawn = kind.drawn().is_some();
        let Some(view) = same_view(base, there, near) else {
            if !is_drawn || has_cut {
                return Ok(None);
            }
            self.loosen(&mut kind, (page, base), lost);
            kind.carry(|at| base.paper_of(at + shift), 1.0 / base.scale());
            return Ok(self
                .with_north(kind, there, &Base::Sheet)
                .map(|kind| (kind, Base::Sheet)));
        };
        let parts: BTreeSet<u64> = there.seen.parts_of(view.key()).collect();
        let seen_there = there.seen.scene(view.key(), model);
        // A point whose part is gone sleeps there as it does here.
        let is_strange = |place: &Anchor| {
            place.parts().iter().any(|part| !parts.contains(&part.0))
                || !matches!(place.now(seen_there), Ok(_) | Err(Away::Part))
        };
        kind.carry(|at| at + shift, 1.0);
        if kind.places().into_iter().any(&is_strange) {
            if has_cut {
                return Ok(None);
            }
            if is_drawn {
                self.loosen(&mut kind, (page, base), lost);
            } else if matches!(kind, Kind::Round(_)) {
                // Without its hole nothing says how large it is.
                return Ok(None);
            } else {
                for place in kind.places_mut().into_iter().filter(|own| is_strange(own)) {
                    if let Ok(at) = place.now(here) {
                        *place = Place::free(at).into();
                    }
                }
                lost.loose += 1;
            }
        }
        Ok(self.with_north(kind, there, &view).map(|kind| (kind, view)))
    }

    /// Takes a note off its part. Its tip stays where it is, before its thing is carried along.
    fn loosen(&self, kind: &mut Kind, (page, base): (&Page, &Base), lost: &mut Lost) {
        let Kind::Note(own) = kind else { return };
        let here = page.seen.scene(base.key(), &self.history.state().model);
        let tip = own.on.take().and_then(|on| on.now(here).ok());
        if let Some(tip) = tip {
            own.at = fine(base.flat(tip));
            lost.loose += 1;
        }
    }

    /// A north arrow on a sheet says from which view it has its way. None if no view there can say it.
    pub(super) fn with_north(&self, mut kind: Kind, page: &Page, base: &Base) -> Option<Kind> {
        if let Kind::Sign(own) = &mut kind
            && own.sign == SignOf::North
        {
            own.of = self.north_of(page, base).ok()?;
        }
        Some(kind)
    }

    /// Moves a copy as a whole. Unlike `drawing.move` the tip of a note goes along, to the part that is there.
    fn move_copy(
        &self,
        next: &mut Drawing,
        page: &Page,
        (id, base): (u64, &Base),
        by: DVec2,
    ) -> Result<(), CommandError> {
        let here = page.seen.scene(base.key(), &self.history.state().model);
        if let Base::View(view) = base
            && let Some(Own {
                kind: Kind::Note(own),
                ..
            }) = next.own_mut(id)
            && let Some(tip) = own.on.as_ref().and_then(|on| on.now(here).ok())
        {
            let by = base.way(base.flat(tip), by);
            let tip = tip + view.right * by.x + view.up * by.y;
            own.on = self.tip_on(page, base, tip)?;
            own.at = fine(base.flat(tip));
            return Ok(());
        }
        let is_drawn = next
            .own_mut(id)
            .is_some_and(|own| own.kind.drawn().is_some());
        if self.move_own(next, page, id, by) || !is_drawn {
            return Ok(());
        }
        Err(bad(
            "right",
            "that would be more than 10 m off the sheet",
            "Das läge mehr als 10 m neben dem Blatt",
        ))
    }
}

/// What was moved by hand on a thing, such as one of its numbers, is moved on its copy as well.
fn copy_changes(from: &Drawing, id: u64, next: &mut Drawing, new: u64) {
    let (old, new) = (own_key(id), own_key(new));
    let changes = from.changes.iter().filter_map(|(key, change)| {
        let rest = key.strip_prefix(&old)?;
        let is_own = rest.is_empty() || rest.starts_with('/');
        is_own.then(|| (format!("{new}{rest}"), change.clone()))
    });
    let changes: Vec<(String, Change)> = changes.collect();
    next.changes.extend(changes);
}

/// A number that no group of the plan has.
pub(super) fn free_group(drawing: &Drawing) -> u64 {
    let known: BTreeSet<u64> = drawing.own.iter().filter_map(|own| own.group).collect();
    (1..).find(|own| !known.contains(own)).unwrap_or(1)
}
