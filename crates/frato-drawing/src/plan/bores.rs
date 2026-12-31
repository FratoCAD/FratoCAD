//! The round holes along a view: which of them are seen, where they are and what is said of them.

use std::collections::{BTreeMap, BTreeSet};

use frato_geom::DVec2;

use super::block::Block;
use super::drawn::say;
use super::input::{Note, Section};
use super::picture::{End, Owner, Placed};
use super::section::ON_PLANE;
use crate::canvas::Canvas;
use crate::error::Result;
use crate::hidden::{Budget, Surface, Viewer};
use crate::row::MadeBy;
use crate::sheet::{Language, LineKind};
use crate::things::{Moves, Named, ThingKind};
use crate::view::ONE_VALUE;
use crate::words::number;

/// So much a cross reaches beyond its hole, on the paper.
const BEYOND: f64 = 1.0;
/// The wood is looked for so far beside a hole.
const BESIDE: f64 = 0.5;
/// Depths closer than this are equal.
const SAME: f64 = 0.01;

/// A label is tried at so many places.
const MOST_PLACES: usize = 32;

/// A hole of a part.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Hole {
    /// Its place among those of the part, from 1 on.
    pub(crate) number: usize,
    made_by: Option<MadeBy>,
}

impl Hole {
    /// All holes of a part, in their order.
    fn all(placed: &Placed) -> Vec<Self> {
        let all = (1..).zip(placed.bores()).map(|(number, bore)| Self {
            number,
            made_by: bore.made_by,
        });
        all.collect()
    }

    /// The piece of a key that names it behind its part. Without a joint, as in a body from a file, only its place among the
    /// others tells it from them.
    pub(crate) fn key(self) -> String {
        match self.made_by {
            Some(made_by) => made_by.hole_key(),
            None => format!("o{}", self.number),
        }
    }
}

/// The holes on one axis.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Bored {
    pub(crate) at: DVec2,
    /// The widest first, each once.
    pub(crate) diameters: Vec<f64>,
    /// The part among all and which of its holes it is, of a few of the parts.
    parts: Vec<(usize, Hole)>,
}

/// So many parts are kept of those that one bolt goes through.
const MOST_KEPT: usize = 8;

impl Bored {
    pub(crate) fn radius(&self) -> f64 {
        self.diameters.first().map_or(0.0, |widest| widest / 2.0)
    }

    /// Whether one of its holes is this one of a part.
    pub(crate) fn is_of(&self, part: usize, number: usize) -> bool {
        self.parts
            .iter()
            .any(|own| own.0 == part && own.1.number == number)
    }

    /// The part it is drawn on, by its number among all.
    fn index(&self) -> usize {
        self.parts.first().map_or(0, |part| part.0)
    }

    /// Its parts by their own numbers.
    pub(crate) fn owners(&self, ids: &[u64]) -> Vec<Owner> {
        let parts = self.parts.iter().filter_map(|(index, hole)| {
            let part = ids.get(*index).copied().filter(|id| *id != 0)?;
            let end = End::Bore(*hole);
            Some(Owner { part, end })
        });
        parts.collect()
    }
}

/// The holes of a view that are open towards it. `owners` says to which part each face of the surface belongs. Only the
/// parts in `counted` have holes, and only they lie over those of others: the head of a bolt is in its hole.
pub(crate) fn find<'a>(
    parts: impl Iterator<Item = (usize, &'a Placed)>,
    counted: &[usize],
    cut: Option<&Section>,
    viewer: &Viewer,
    (surface, owners): (&Surface, &[usize]),
    budget: &mut Budget,
) -> Result<Vec<Bored>> {
    let counted: BTreeSet<usize> = counted.iter().copied().collect();
    let owner = |face: u32| owners.get(usize::try_from(face).ok()?).copied();
    let mut found: Vec<Bored> = Vec::new();
    let mut by_place: BTreeMap<[i64; 2], usize> = BTreeMap::new();
    for (index, placed) in parts.filter(|(index, _)| counted.contains(index)) {
        for (hole, bore) in Hole::all(placed).into_iter().zip(placed.bores()) {
            let frame = &placed.part.frame;
            let into = frame.vector_to_world(bore.direction).dot(viewer.toward);
            if into.abs() < 1.0 - 1e-9 {
                continue;
            }
            let ends = [bore.entry, bore.tip].map(|at| frame.point_to_world(at));
            let [entry, tip] = ends.map(|at| viewer.see(at));
            let at = entry.truncate();
            let (low, high) = (entry.z.min(tip.z), entry.z.max(tip.z));
            // A cut takes away what lies in front of it, and opens what it goes through. So do the sides of a box, of
            // which others take away what lies behind or beside them.
            let planes = placed.bounds().iter().chain(cut.map(|cut| &cut.plane));
            let (mut low, mut cut, mut is_gone) = (low, f64::MAX, false);
            for plane in planes {
                let over = plane.signed_distance(ends[0]);
                let facing = plane.normal().dot(viewer.toward);
                if facing.abs() < 1e-9 {
                    is_gone |= over > -ON_PLANE;
                } else if facing > 0.0 {
                    cut = cut.min(entry.z - over / facing);
                } else {
                    low = low.max(entry.z - over / facing);
                }
            }
            if is_gone {
                continue;
            }
            let is_open = into < 0.0 || bore.depth.is_none() || cut < high - SAME;
            // The wood around the hole can begin lower than the blank, in a notch.
            let mut wood = f64::MIN;
            for way in [
                DVec2::ONE,
                DVec2::NEG_ONE,
                DVec2::X - DVec2::Y,
                DVec2::Y - DVec2::X,
            ] {
                let beside = at + way.normalize() * (bore.diameter / 2.0 + BESIDE);
                let faces = surface.faces_at(beside, budget)?;
                let own = faces.iter().filter(|face| owner(face.1) == Some(index));
                wood = own.fold(wood, |wood, face| wood.max(face.0));
            }
            let mouth = wood.min(high).min(cut);
            if !is_open || mouth <= low + SAME {
                continue;
            }
            let over = surface.faces_at(at, budget)?;
            let is_over = |(near, face): &(f64, u32)| {
                let other = owner(*face).filter(|other| *other != index);
                *near > mouth + SAME && other.is_some_and(|other| counted.contains(&other))
            };
            if over.iter().any(is_over) {
                continue;
            }
            let [x, y] = [at.x, at.y].map(cell);
            let near = (-1..=1).flat_map(|right| (-1..=1).map(move |up| [x + right, y + up]));
            let mut near = near.filter_map(|key| by_place.get(&key).copied());
            let known = near.find(|index| {
                let other = found.get(*index);
                other.is_some_and(|other| other.at.distance(at) < ONE_VALUE)
            });
            if let Some(own) = known.and_then(|index| found.get_mut(index)) {
                if own.parts.len() < MOST_KEPT {
                    own.parts.push((index, hole));
                }
                let is_other = |d: &f64| (d - bore.diameter).abs() >= SAME;
                if own.diameters.iter().all(is_other) {
                    own.diameters.push(bore.diameter);
                    own.diameters.sort_by(|a, b| b.total_cmp(a));
                }
            } else {
                by_place.insert([x, y], found.len());
                found.push(Bored {
                    at,
                    diameters: vec![bore.diameter],
                    parts: vec![(index, hole)],
                });
            }
        }
    }
    Ok(found)
}

#[expect(clippy::cast_possible_truncation, reason = "places are bounded")]
fn cell(at: f64) -> i64 {
    (at / ONE_VALUE).floor() as i64
}

/// A cross at every hole of a view whose lower left corner is `at`.
pub(super) fn crosses(canvas: &mut Canvas<'_>, block: &Block<'_>, at: DVec2) {
    let picture = block.frame.picture;
    for hole in &picture.bores {
        canvas.draw_part(picture.id(hole.index()));
        let middle = block.place(at, hole.at);
        let arm = hole.radius() / block.scale + BEYOND;
        for way in [DVec2::X, DVec2::Y] {
            let ends = vec![middle - way * arm, middle + way * arm];
            canvas.line(LineKind::Centre, ends);
        }
    }
    canvas.draw_as(None);
}

/// The holes of one diameter, or of the same ones on one axis.
#[derive(Default)]
struct Kind {
    count: usize,
    key: String,
    parts: BTreeSet<u64>,
    /// Where its text could stand, and in which direction from there.
    places: Vec<(DVec2, DVec2)>,
}

/// How many holes of each kind there are, beside one of them.
pub(super) fn labels(canvas: &mut Canvas<'_>, block: &Block<'_>, at: DVec2, language: Language) {
    let mut kinds: BTreeMap<String, Kind> = BTreeMap::new();
    let picture = block.frame.picture;
    for hole in &picture.bores {
        let diameters = hole.diameters.iter();
        let diameters: Vec<String> = diameters.map(|d| number(*d, 1, language)).collect();
        let own = kinds.entry(diameters.join("/")).or_default();
        own.count += 1;
        own.parts.insert(picture.id(hole.index()));
        if own.key.is_empty() {
            // The same in every language.
            let diameters = hole.diameters.iter();
            let diameters = diameters.map(|d| number(*d, 1, Language::English));
            own.key = format!("bore/{}", diameters.collect::<Vec<_>>().join("+"));
        }
        // The first ones are as good as all, and there can be thousands.
        if own.places.len() < MOST_PLACES {
            let middle = block.place(at, hole.at);
            let rim = hole.radius() / block.scale;
            let ways = [DVec2::Y, DVec2::NEG_Y, DVec2::X, DVec2::NEG_X];
            own.places.extend(ways.map(|way| (middle + way * rim, way)));
        }
    }
    for (diameters, own) in kinds {
        let note = Note {
            lines: vec![format!("{}× Ø{diameters}", own.count)],
            ..Note::default()
        };
        let mut name = Named::plain(&own.key);
        name.parts = own.parts.into_iter().filter(|id| *id != 0).collect();
        canvas.begin(ThingKind::Bore, Moves::Freely, name);
        say(canvas, &note, &own.places);
    }
    canvas.draw_as(None);
}
