//! What something drawn on a ground plan goes along with: the wall that it stands at, or an opening in that. The studs
//! come and go with every change of a wall, the wall and its openings keep their numbers.

use frato_geom::DVec2;
use frato_wall::{Opening, Wall};
use serde::{Deserialize, Serialize};

use crate::doc::Doc;
use crate::one_level::{NEXT_ONE, is_in_storey, storey_height};
use crate::recipe::Recipe;
use crate::wall_plan::{direction, inward};

/// What stands in front of an opening goes with it up to this far from the wall, and with the wall from there on, in mm.
const IN_FRONT: f64 = 500.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum From {
    Start,
    End,
    /// The middle of an opening, wherever its wall is.
    Opening(u32),
}

/// A place beside a wall or in it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct ByWall {
    wall: u32,
    from: From,
    /// Across it counts from the outer face and not from the inner one.
    is_outer: bool,
    /// Along the wall from its start to its end, and across it from the inside to the outside.
    by: [f64; 2],
}

fn all(doc: &Doc) -> impl Iterator<Item = (&Wall, &[Opening])> {
    let plans = doc
        .constructions
        .iter()
        .filter_map(|own| match &own.recipe {
            Recipe::Walls(plan) => Some(&plan.set),
            _ => None,
        });
    plans.flat_map(|set| {
        let openings = set.openings.as_slice();
        set.walls.iter().map(move |wall| (wall, openings))
    })
}

/// Where a place is along a wall and across it.
fn within(wall: &Wall, at: DVec2) -> DVec2 {
    let off = at - wall.start;
    DVec2::new(off.dot(direction(wall)), off.dot(inward(wall)))
}

fn distance(wall: &Wall, at: DVec2) -> f64 {
    let own = within(wall, at);
    let size = DVec2::new(wall.length(), wall.thickness());
    own.distance(own.clamp(DVec2::ZERO, size))
}

fn nearest<'a>(
    walls: impl Iterator<Item = (&'a Wall, &'a [Opening])>,
    at: DVec2,
) -> Option<(&'a Wall, &'a [Opening])> {
    walls.min_by(|(a, _), (b, _)| {
        let by_place = distance(a, at).total_cmp(&distance(b, at));
        by_place.then(a.id.cmp(&b.id))
    })
}

impl ByWall {
    fn on(wall: &Wall, openings: &[Opening], at: DVec2) -> Self {
        let own = within(wall, at);
        let (length, thick) = (wall.length(), wall.thickness());
        let is_in_front = (-IN_FRONT..=thick + IN_FRONT).contains(&own.y);
        let mut openings = openings.iter().filter(|opening| opening.wall == wall.id);
        let opening = openings.find(|opening| {
            let to = opening.position + opening.width;
            is_in_front && (opening.position..=to).contains(&own.x)
        });
        let (from, along) = match opening {
            Some(opening) => (
                From::Opening(opening.id.0),
                own.x - opening.position - opening.width / 2.0,
            ),
            None if own.x <= length / 2.0 => (From::Start, own.x),
            None => (From::End, own.x - length),
        };
        let is_outer = own.y > thick / 2.0;
        let across = if is_outer { own.y - thick } else { own.y };
        Self {
            wall: wall.id.0,
            from,
            is_outer,
            by: [along, across],
        }
    }

    /// The place at the nearest of the walls that a plan shows. None without walls.
    pub fn of(shown: impl Fn(u32) -> bool, doc: &Doc, at: DVec2) -> Option<Self> {
        let (wall, openings) = nearest(all(doc).filter(|(wall, _)| shown(wall.id.0)), at)?;
        Some(Self::on(wall, openings, at))
    }

    /// The same at this wall, and at none of its openings.
    pub fn at_wall(wall: &Wall, at: DVec2) -> Self {
        Self::on(wall, &[], at)
    }

    /// The numbers of its wall and its opening.
    pub fn numbers(&self) -> (u32, Option<u32>) {
        let opening = match self.from {
            From::Opening(id) => Some(id),
            From::Start | From::End => None,
        };
        (self.wall, opening)
    }

    pub fn is_sound(&self) -> bool {
        let most = 4.0 * frato_timber::MAX_COORDINATE;
        self.by.iter().all(|own| own.abs() <= most)
    }

    /// Where it is now. None if the wall is gone, or the opening.
    pub fn now(&self, doc: &Doc) -> Option<DVec2> {
        self.located(doc).map(|(_, at)| at)
    }

    /// The current host, which may no longer be the wall where an opening was first drawn.
    pub(super) fn located(&self, doc: &Doc) -> Option<(u32, DVec2)> {
        let (wall, along) = match self.from {
            From::Opening(id) => all(doc).find_map(|(wall, openings)| {
                let mut openings = openings.iter();
                let own = openings.find(|own| own.id.0 == id && own.wall == wall.id)?;
                Some((wall, own.position + own.width / 2.0))
            })?,
            from => {
                let (wall, _) = all(doc).find(|(wall, _)| wall.id.0 == self.wall)?;
                let is_end = from == From::End;
                (wall, if is_end { wall.length() } else { 0.0 })
            }
        };
        let [by_along, by_across] = self.by;
        let across = if self.is_outer { wall.thickness() } else { 0.0 };
        let at = wall.start + direction(wall) * (along + by_along);
        Some((wall.id.0, at + inward(wall) * (across + by_across)))
    }

    /// The same place on what is there after a change that took its opening or its wall away: on the wall if that is left,
    /// else on the nearest one of the storey. Without one only the place.
    pub fn anew(&self, before: &Doc, doc: &Doc) -> Option<(DVec2, Option<Self>)> {
        let at = self.now(before)?;
        let old = all(before).find(|(wall, _)| wall.id.0 == self.wall);
        let base = old.map(|(wall, _)| storey_height(wall));
        let same = all(doc).find(|(wall, _)| wall.id.0 == self.wall);
        let near = |wall: &Wall| base.is_some_and(|base| is_in_storey(wall, base, NEXT_ONE));
        let own = same.or_else(|| nearest(all(doc).filter(|(wall, _)| near(wall)), at));
        Some((at, own.map(|(wall, openings)| Self::on(wall, openings, at))))
    }
}
