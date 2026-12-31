//! What a thing in a view goes along with: one point of one part, or on a ground plan the wall or the opening that it
//! stands at. Its form and its size stay, and it is neither turned
//! nor mirrored. Things in a group go along as one. On the sheet itself a thing keeps to the nearest corner of the paper.

use std::collections::{BTreeMap, BTreeSet};

use frato_drawing::{OwnForm, Sheet, SheetView};
use frato_geom::{DVec2, DVec3};
use serde::{Deserialize, Serialize};

use super::drawn::{At, Written};
use super::placing::fine;
use super::{Kind, Own};
use crate::doc::Doc;
use crate::drawings::anchor::{Away, Scene};
use crate::drawings::by_wall::ByWall;
use crate::drawings::hold::{flat, hold_anew, hold_drawn};
use crate::drawings::on_wall::Lost;
use crate::drawings::picture::Page;
use crate::drawings::stored::Drawing;
use crate::named::Named;
use crate::session::Session;
use crate::tied::{Mirrored, Place};

/// How wide a letter is about, and how far it is from one line to the next, in heights of a capital.
const LETTER: f64 = 0.75;
const ROW: f64 = 1.7;

/// The point that a thing holds on, and where that was in the plane of the view when the points of the thing were given.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct Hold {
    on: Place,
    seen: At,
    /// Goes before `on`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    wall: Option<ByWall>,
}

impl Hold {
    pub fn is_sound(&self) -> bool {
        self.on.is_sound()
            && self.seen.iter().all(|own| own.is_finite())
            && self.wall.as_ref().is_none_or(ByWall::is_sound)
    }

    pub fn say_numbers(&self, named: &mut Named) {
        if let Some(wall) = &self.wall {
            let (id, opening) = wall.numbers();
            named.unit("wall", id);
            if let Some(id) = opening {
                named.unit("opening", id);
            }
        }
    }

    pub fn is_gone(&self, doc: &Doc) -> bool {
        match &self.wall {
            Some(wall) => wall.now(doc).is_none(),
            None => self.on.is_gone(&doc.model),
        }
    }

    /// How far the point went in the plane of a view. `flat` gives places in that.
    pub(super) fn shift(
        &self,
        doc: &Doc,
        scene: Scene<'_>,
        flat: impl Fn(DVec3) -> Option<DVec2>,
    ) -> Result<DVec2, Away> {
        let on = match &self.wall {
            Some(wall) => {
                let Some((id, at)) = wall.located(doc) else {
                    if let (wall, Some(opening)) = wall.numbers() {
                        return Err(Away::Wall(Lost::Opening { wall, opening }));
                    }
                    return Ok(DVec2::ZERO);
                };
                if !scene
                    .origins
                    .walls
                    .as_ref()
                    .is_some_and(|walls| walls.has(id))
                {
                    return Err(Away::Wall(Lost::NotHere(id)));
                }
                Some(at.extend(0.0))
            }
            None => self.on.now(&doc.model),
        };
        let now = on.and_then(flat);
        let by = now.map_or(DVec2::ZERO, |now| now - DVec2::from_array(self.seen));
        if by.abs().cmplt(DVec2::splat(1e-6)).all() {
            Ok(DVec2::ZERO)
        } else {
            Ok(by)
        }
    }

    pub fn mirror(&mut self, by: &Mirrored<'_>) {
        self.on.mirror(by);
    }

    /// Goes on at the same place of an equal part.
    pub fn hand_over(&mut self, from: u64, to: u64) {
        self.on.hand_over(from, to);
    }

    /// Holds on what is nearest to its point if the part is gone.
    pub fn let_go(&mut self, before: &Doc, doc: &Doc, shown: impl FnOnce(u32) -> bool) {
        if let Some(wall) = &self.wall {
            if wall.now(doc).is_none()
                // Never reattach a resting label at the position of an opening
                // that was already outside this view before it was deleted.
                && wall.located(before).is_some_and(|(host, _)| shown(host))
                && let Some((at, wall)) = wall.anew(before, doc)
            {
                self.on = Place::free(at.extend(0.0));
                self.wall = wall;
            }
        } else if self.on.is_gone(&doc.model)
            && let Some(at) = self.on.now(&before.model)
        {
            self.on = hold_anew(at, None, &doc.model);
        }
    }
}

/// The lowest and the highest corner of what lies in a plane.
type Span = (DVec2, DVec2);

fn around(points: impl Iterator<Item = DVec2>) -> Option<Span> {
    let spans = points.map(|at| (at, at));
    spans.reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))
}

impl Written {
    /// About where its letters stand. `scale` is a millimetre of the paper in its plane.
    fn span(&self, scale: f64) -> Span {
        use frato_drawing::Side;
        let height = self.letters.height * scale;
        let longest = self.text.lines().map(|line| line.chars().count()).max();
        let count = |own: usize| f64::from(u32::try_from(own).unwrap_or(u32::MAX));
        let width = count(longest.unwrap_or_default()) * LETTER * height;
        let below = count(self.text.lines().count().saturating_sub(1)) * ROW * height;
        let start = match self.letters.side {
            Side::Left => 0.0,
            Side::Middle => -width / 2.0,
            Side::Right => -width,
        };
        let corners = [DVec2::new(start, -below), DVec2::new(start + width, height)];
        let at = DVec2::from_array(self.at);
        // To be read from the right: what goes to the right goes up, and what goes up goes to the left.
        let [a, b] = corners.map(|own| {
            if self.letters.is_upright {
                own.perp()
            } else {
                own
            }
        });
        (at + a.min(b), at + a.max(b))
    }
}

impl Kind {
    /// From where to where it reaches in its plane, or the place of a sign. None if it hangs on a part by itself.
    fn span(&self, scale: f64) -> Option<Span> {
        let point = DVec2::from_array;
        match self {
            Self::Shape(own) => match (own.form, own.points.as_slice()) {
                (OwnForm::Circle, [middle, on]) => {
                    let middle = point(*middle);
                    let radius = DVec2::splat(middle.distance(point(*on)));
                    Some((middle - radius, middle + radius))
                }
                (_, points) => around(points.iter().map(|at| point(*at))),
            },
            Self::Area(own) => around(own.outlines.iter().flatten().map(|at| point(*at))),
            Self::Text(own) => Some(own.span(scale)),
            Self::Note(own) => own.on.is_none().then(|| (point(own.at), point(own.at))),
            Self::Sign(own) => Some((point(own.at), point(own.at))),
            Self::Picture(own) => {
                let [wide, high] = own.is.as_ref()?.logo.size().map(f64::from);
                let size = DVec2::new(own.width, own.width * high / wide.max(1.0));
                Some((point(own.at), point(own.at) + size))
            }
            _ => None,
        }
    }
}

/// What goes along as one: a thing, or those of a group in the same view.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
enum One {
    Thing(u64),
    Group(String, u64),
}

impl One {
    fn of(own: &Own) -> Self {
        match own.group {
            Some(group) => Self::Group(own.view.clone(), group),
            None => Self::Thing(own.id),
        }
    }
}

/// The middle of all that belongs together, with each thing moved along by this.
fn middle<'a>(own: impl Iterator<Item = (&'a Own, DVec2)>, scale: f64) -> Option<DVec2> {
    let spans = own.filter_map(|(own, by)| {
        let (low, high) = own.kind.span(scale)?;
        Some([low + by, high + by])
    });
    let (low, high) = around(spans.flatten())?;
    Some(low.midpoint(high))
}

impl Drawing {
    /// The things that go along as one, by their places in the list.
    fn ones(&self, is_meant: impl Fn(&Own) -> bool) -> BTreeMap<One, Vec<usize>> {
        let mut ones: BTreeMap<One, Vec<usize>> = BTreeMap::new();
        let own = self.own.iter().enumerate();
        for (at, own) in own.filter(|(_, own)| own.kind.drawn().is_some() && is_meant(own)) {
            ones.entry(One::of(own)).or_default().push(at);
        }
        ones
    }

    /// Lets what stands on the sheet itself keep to the corner of the paper that is nearest to it when that gets another
    /// size.
    pub(in crate::drawings) fn keep_to_corners(&mut self, old: DVec2, new: DVec2) {
        if old == new {
            return;
        }
        for one in self.ones(|own| own.view.is_empty()).into_values() {
            let members = one.iter().filter_map(|at| self.own.get(*at));
            let Some(middle) = middle(members.map(|own| (own, DVec2::ZERO)), 1.0) else {
                continue;
            };
            let far = middle.cmpgt(old / 2.0);
            let by = DVec2::select(far, new - old, DVec2::ZERO);
            for at in one {
                if let Some(own) = self.own.get_mut(at) {
                    own.kind.carry(|at| at + by, 1.0);
                }
            }
        }
    }

    /// The things on the sheet and in its views of which nothing is on the paper, or not all.
    pub(in crate::drawings) fn off_paper<'a>(&'a self, sheet: &'a Sheet) -> [Vec<&'a Own>; 2] {
        let mut all = [Vec::new(), Vec::new()];
        let things = sheet.things.iter().filter(|thing| !thing.is_hidden);
        let things: BTreeMap<&str, Span> = things
            .map(|thing| (thing.key.as_str(), (thing.low, thing.high)))
            .collect();
        // Of a view that is not on the paper itself the notice about that says enough.
        let is_in = |span: &Span| span.0.cmplt(sheet.size).all() && span.1.cmpgt(DVec2::ZERO).all();
        let mut views = sheet.views.iter();
        let away: BTreeSet<&str> = views
            .by_ref()
            .filter(|view| !is_in(&(view.low, view.high)))
            .map(|view| view.key.as_str())
            .collect();
        for own in self.own.iter().filter(|own| own.kind.drawn().is_some()) {
            let Some(span) = things.get(own.key().as_str()) else {
                continue;
            };
            let is_whole =
                span.0.cmpge(DVec2::splat(-OVER)).all() && span.1.cmple(sheet.size + OVER).all();
            if is_whole || away.contains(own.view.as_str()) {
                continue;
            }
            let [beside, over] = &mut all;
            if is_in(span) {
                over.push(own);
            } else {
                beside.push(own);
            }
        }
        all
    }
}

/// What reaches this far beyond the edge of the paper is over it, in mm.
const OVER: f64 = 0.5;

impl Session {
    /// What a place in the plane of a view holds on.
    fn hold_at(&self, page: &Page, view: &SheetView, at: DVec2) -> (Place, Option<ByWall>) {
        let doc = self.history.state();
        let walls = page
            .seen
            .scene(&view.key, &doc.model)
            .origins
            .walls
            .as_ref();
        let point = view.right * at.x + view.up * at.y;
        let wall = walls.and_then(|walls| ByWall::of(|id| walls.has(id), doc, point.truncate()));
        match wall {
            Some(wall) => (Place::free(point), Some(wall)),
            None => (hold_drawn(&page.seen, view, at, doc), None),
        }
    }

    /// Lets the things in views that are new or were put elsewhere hold on the part that they stand at now. `page` is the
    /// plan before that.
    pub(in crate::drawings) fn let_hold(&self, next: &mut Drawing, page: &Page) {
        let doc = self.history.state();
        let around = self.around(&page.seen);
        let old: BTreeMap<u64, &Own> = page.drawing.own.iter().map(|own| (own.id, own)).collect();
        let is_changed = |own: &Own| {
            let old = old.get(&own.id);
            old.is_none_or(|old| {
                (old.group, &old.view) != (own.group, &own.view)
                    || old.kind.span(1.0) != own.kind.span(1.0)
            })
        };
        for one in next.ones(|own| !own.view.is_empty()).into_values() {
            let members = || one.iter().filter_map(|at| next.own.get(*at));
            if !members().any(is_changed) {
                continue;
            }
            let mut views = page.sheet.views.iter();
            let view = members()
                .next()
                .and_then(|own| views.find(|view| view.key == own.view));
            let Some(view) = view else { continue };
            let shifts = members().map(|own| around.shift(&own.view, own.hold.as_deref()));
            let shifts: Vec<DVec2> = shifts.collect();
            let place = middle(members().zip(shifts.iter().copied()), view.scale)
                .map(|middle| self.hold_at(page, view, middle));
            let hold = place.and_then(|(on, wall)| {
                let seen = flat(view, on.now(&doc.model)?).to_array();
                Some(Hold { on, seen, wall })
            });
            for (at, by) in one.into_iter().zip(shifts) {
                if let Some(own) = next.own.get_mut(at) {
                    if by != DVec2::ZERO {
                        for at in own.kind.points_mut() {
                            *at = fine(DVec2::from_array(*at) + by);
                        }
                    }
                    own.hold = hold.clone().map(Into::into);
                }
            }
        }
    }
}
