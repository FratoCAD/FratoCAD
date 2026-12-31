//! What the places on the sheet of a part are called when the timber lies in its frame another way than before while a cut
//! stays in the wood where it was: its start and its end were exchanged, it was turned about its axis or mirrored. The words
//! for the faces go by that frame, so what was changed by hand at one face would be at another one.

use std::collections::BTreeMap;

use frato_geom::{DVec3, Frame, Plane};

use crate::looks::{cut_faces, is_same, sides_of};
use crate::row::{Blank, Feature, MadeBy};

/// The three planes of a point put by hand. Unlike an edit key it has no
/// aliases. A tie, even between two ways the same cut can have moved, loses it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CornerKey {
    pub maker: MadeBy,
    pub faces: Vec<String>,
    pub sides: Vec<String>,
}

/// Before a word that no face has. What is known by it sleeps.
const LOST: &str = "was-";

/// A part in one state of the drawing: its cuts in its own frame.
#[derive(Debug, Clone)]
pub struct PartThen {
    pub frame: Frame,
    pub blank: Blank,
    pub cuts: Vec<(MadeBy, Feature)>,
}

/// What a cut does while its timber gets another frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum CutMoves {
    /// It stays where it is in the building.
    Stays,
    /// It goes along with the timber.
    Goes,
    /// It is mirrored in this plane.
    Mirrored(Plane),
}

/// What the names of the places at one cut become.
#[derive(Debug, Clone, Default)]
struct Cut {
    key: String,
    words: BTreeMap<String, String>,
    /// The other sides of the timber. Empty if they are the same.
    sides: BTreeMap<&'static str, &'static str>,
    goes: bool,
}

/// What the keys on the sheet of a part become.
#[derive(Debug, Clone, Default)]
pub struct Renamed {
    cuts: BTreeMap<String, Cut>,
    is_panel: bool,
}

/// The faces of a cut in the building, with their words.
fn faces(part: &PartThen, feature: &Feature) -> Vec<(Plane, String)> {
    let faces = match feature {
        Feature::EndCut(plane) | Feature::Trim(plane) => vec![(*plane, String::new())],
        Feature::Removed(shape) => cut_faces(shape, &part.blank)
            .into_iter()
            .filter(|own| own.is_in_wood)
            .map(|own| (own.plane, own.words))
            .collect(),
        _ => Vec::new(),
    };
    let placed = faces.into_iter().filter_map(|(plane, words)| {
        let origin = part.frame.point_to_world(plane.origin());
        let normal = part.frame.vector_to_world(plane.normal());
        Some((Plane::new(origin, normal).ok()?, words))
    });
    placed.collect()
}

fn only<T>(mut all: impl Iterator<Item = T>) -> Option<T> {
    let own = all.next()?;
    all.next().is_none().then_some(own)
}

fn blank_sides(part: &PartThen) -> Vec<(Plane, String)> {
    let sides = part.blank.faces().into_iter().zip(sides_of(false).concat());
    sides
        .filter_map(|(plane, word)| {
            let origin = part.frame.point_to_world(plane.origin());
            let normal = part.frame.vector_to_world(plane.normal());
            Some((Plane::new(origin, normal).ok()?, word.to_owned()))
        })
        .collect()
}

fn plane_words(part: &PartThen, feature: &Feature) -> Vec<(Plane, String)> {
    let mut list = faces(part, feature);
    for (_, word) in &mut list {
        if word.is_empty() {
            *word = "plane".to_owned();
        }
    }
    list
}

impl CornerKey {
    /// A unique image of every plane, not the best overlap of two tools.
    pub fn turned(&self, before: &PartThen, after: &PartThen, moves: &[CutMoves]) -> Option<Self> {
        let (_, was) = only(before.cuts.iter().filter(|(maker, _)| *maker == self.maker))?;
        let (_, now) = only(after.cuts.iter().filter(|(maker, _)| *maker == self.maker))?;
        let old = plane_words(before, was);
        let new = plane_words(after, now);
        // The only plane of this maker and role cannot trade places with
        // another face when its partner changes pitch. Blank sides still
        // need a unique image, even for this cut.
        let single = |planes: &[(Plane, String)]| matches!(planes, [(_, word)] if word == "plane");
        let follows_plane = single(&old)
            && single(&new)
            && matches!(self.faces.as_slice(), [word] if word == "plane");
        let near = blank_sides(before);
        let far = blank_sides(after);
        let mut result = None;
        for &motion in moves {
            let map = |words: &[String], from: &[(Plane, String)], to: &[(Plane, String)]| {
                let one = |word: &String| {
                    let (plane, _) = only(from.iter().filter(|(_, s)| s == word))?;
                    let target = moved(plane, motion, (before, after))?;
                    let (plane, name) = only(to.iter().filter(|(p, _)| is_same(p, &target)))?;
                    let back = from
                        .iter()
                        .filter_map(|(p, _)| moved(p, motion, (before, after)));
                    only(back.filter(|p| is_same(p, plane)))?;
                    Some(name.clone())
                };
                words.iter().map(one).collect::<Option<Vec<_>>>()
            };
            let mut faces = if follows_plane {
                self.faces.clone()
            } else if let Some(words) = map(&self.faces, &old, &new) {
                words
            } else {
                continue;
            };
            let Some(mut sides) = map(&self.sides, &near, &far) else {
                continue;
            };
            faces.sort_unstable();
            let order = sides_of(false).concat();
            sides.sort_by_key(|name| order.iter().position(|word| word == name));
            let key = Self {
                maker: self.maker,
                faces,
                sides,
            };
            if result.as_ref().is_some_and(|known| known != &key) {
                return None;
            }
            result = Some(key);
        }
        result
    }

    /// The whole loss must coincide in the two local frames. List equality
    /// alone tolerates differences that matter to an individual dimension.
    pub fn on_equal(&self, before: &PartThen, after: &PartThen) -> Option<MadeBy> {
        if before.blank != after.blank {
            return None;
        }
        let (_, was) = only(before.cuts.iter().filter(|(maker, _)| *maker == self.maker))?;
        let local = |part: &PartThen, feature: &Feature| {
            let all = plane_words(part, feature);
            all.into_iter()
                .filter_map(|(p, word)| {
                    let origin = part.frame.point_to_local(p.origin());
                    let normal = part.frame.vector_to_local(p.normal());
                    Some((Plane::new(origin, normal).ok()?, word))
                })
                .collect::<Vec<_>>()
        };
        let old = local(before, was);
        if old.is_empty()
            || !self
                .faces
                .iter()
                .all(|word| old.iter().any(|(_, s)| s == word))
        {
            return None;
        }
        let candidates = after.cuts.iter().filter_map(|(maker, feature)| {
            let new = local(after, feature);
            let fits = old.len() == new.len()
                && old.iter().all(|(p, w)| {
                    only(new.iter().filter(|(q, v)| {
                        w == v
                            && p.normal().distance(q.normal()) < 1e-9
                            && p.signed_distance(q.origin()).abs() < 1e-6
                    }))
                    .is_some()
                });
            fits.then_some(*maker)
        });
        only(candidates)
    }
}

impl Renamed {
    /// `moves` says for each joint what its cuts may do, the likeliest first. The one that fits most faces counts.
    pub fn new(before: &PartThen, after: &PartThen, moves: impl Fn(u64) -> Vec<CutMoves>) -> Self {
        let now = after.cuts.iter();
        let now = now.map(|(made_by, feature)| (*made_by, faces(after, feature)));
        let now: Vec<(MadeBy, Vec<(Plane, String)>)> = now.collect();
        let is_panel = matches!(before.blank, Blank::Panel { .. });
        let mut cuts = BTreeMap::new();
        for (made_by, feature) in &before.cuts {
            let old = faces(before, feature);
            if old.is_empty() {
                continue;
            }
            let moves = moves(made_by.joint);
            let mut best: Option<((usize, bool), CutMoves, usize)> = None;
            for own in &moves {
                let there: Vec<Plane> = old
                    .iter()
                    .filter_map(|(plane, _)| moved(plane, *own, (before, after)))
                    .collect();
                for (index, (other, faces)) in now.iter().enumerate() {
                    if other.joint != made_by.joint {
                        continue;
                    }
                    let fits = |plane: &&Plane| faces.iter().any(|(face, _)| is_same(face, plane));
                    let rank = (there.iter().filter(fits).count(), other == made_by);
                    if rank.0 > 0 && best.is_none_or(|(most, ..)| rank > most) {
                        best = Some((rank, *own, index));
                    }
                }
            }
            let (own, found) = match best {
                Some((_, own, index)) => (own, now.get(index)),
                None => (moves.first().copied().unwrap_or(CutMoves::Goes), None),
            };
            let goes = own == CutMoves::Goes;
            let word = |(plane, words): &(Plane, String)| {
                let there = moved(plane, own, (before, after));
                let faces = found.map_or(&[][..], |(_, faces)| faces.as_slice());
                let same = faces
                    .iter()
                    .find(|(face, _)| there.as_ref().is_some_and(|there| is_same(face, there)));
                same.map(|(_, new)| (words.clone(), new.clone()))
            };
            let cut = Cut {
                key: found.map_or(made_by, |(made_by, _)| made_by).key(),
                words: old.iter().filter_map(word).collect(),
                sides: if goes {
                    BTreeMap::new()
                } else {
                    sides(own, (before, after), is_panel)
                },
                goes,
            };
            cuts.insert(made_by.key(), cut);
        }
        Self { cuts, is_panel }
    }

    /// What a key becomes.
    pub fn key(&self, key: &str) -> String {
        let (key, twin) = key.split_at(key.find(crate::things::TWIN).unwrap_or(key.len()));
        let mut new: Vec<String> = Vec::new();
        let mut cut: Option<&Cut> = None;
        // The sides that follow each other at the end of the piece of a cut, by their places in the order of the sheet.
        let order: Vec<&str> = sides_of(self.is_panel).concat();
        let mut sides: Vec<&str> = Vec::new();
        for token in key.split('/') {
            let is_cut = |token: &str| {
                let rest = token.strip_prefix('j');
                rest.is_some_and(|rest| rest.starts_with(|own: char| own.is_ascii_digit()))
            };
            let side = cut.and_then(|cut| cut.sides.get(token));
            if let Some(side) = side {
                sides.push(side);
                continue;
            }
            place_sides(&mut sides, &order, &mut new);
            if !is_cut(token) && !(cut.is_some() && token.starts_with("to-")) {
                new.push(token.to_owned());
                continue;
            }
            let pieces = token.split('+').map(|piece| {
                if is_cut(piece) {
                    cut = self.cuts.get(piece);
                    cut.map_or_else(|| piece.to_owned(), |cut| cut.key.clone())
                } else {
                    cut.map_or_else(|| piece.to_owned(), |cut| cut.renamed(piece))
                }
            });
            let pieces: Vec<String> = pieces.collect();
            new.push(pieces.join("+"));
        }
        place_sides(&mut sides, &order, &mut new);
        new.join("/") + twin
    }
}

/// Puts what was collected into the order in which the sheet has it.
fn place_sides(sides: &mut Vec<&str>, order: &[&str], new: &mut Vec<String>) {
    sides.sort_by_key(|side| order.iter().position(|own| own == side));
    new.extend(sides.drain(..).map(str::to_owned));
}

impl Cut {
    fn renamed(&self, words: &str) -> String {
        let own = words.split('.').map(|word| match self.words.get(word) {
            Some(new) => new.clone(),
            // It looks the same way still, and what it was is not there to compare it with.
            None if self.goes => word.to_owned(),
            None => format!("{LOST}{word}"),
        });
        let mut own: Vec<String> = own.collect();
        own.sort_unstable();
        own.join(".")
    }
}

/// Where a face of the building is after that.
fn moved(plane: &Plane, moves: CutMoves, (before, after): (&PartThen, &PartThen)) -> Option<Plane> {
    let (origin, normal) = (plane.origin(), plane.normal());
    let (origin, normal) = match moves {
        CutMoves::Stays => return Some(*plane),
        CutMoves::Goes => (
            after
                .frame
                .point_to_world(before.frame.point_to_local(origin)),
            way_after(normal, moves, (before, after)),
        ),
        CutMoves::Mirrored(mirror) => (
            origin - mirror.normal() * (2.0 * mirror.signed_distance(origin)),
            way_after(normal, moves, (before, after)),
        ),
    };
    Plane::new(origin, normal).ok()
}

fn way_after(way: DVec3, moves: CutMoves, (before, after): (&PartThen, &PartThen)) -> DVec3 {
    match moves {
        CutMoves::Stays => way,
        CutMoves::Goes => (after.frame).vector_to_world(before.frame.vector_to_local(way)),
        CutMoves::Mirrored(mirror) => way - mirror.normal() * (2.0 * mirror.normal().dot(way)),
    }
}

/// Which side of the timber each of its sides is now.
fn sides(
    moves: CutMoves,
    parts: (&PartThen, &PartThen),
    is_panel: bool,
) -> BTreeMap<&'static str, &'static str> {
    let names = sides_of(is_panel);
    let mut sides = BTreeMap::new();
    for (axis, [low, high]) in [DVec3::X, DVec3::Y, DVec3::Z].into_iter().zip(names) {
        let way = way_after(parts.0.frame.vector_to_world(axis), moves, parts);
        let now = parts.1.frame.vector_to_local(way).to_array();
        let nearest = now.into_iter().zip(names);
        let nearest = nearest.max_by(|a, b| a.0.abs().total_cmp(&b.0.abs()));
        if let Some((share, [own_low, own_high])) = nearest {
            let (own_low, own_high) = if share < 0.0 {
                (own_high, own_low)
            } else {
                (own_low, own_high)
            };
            sides.insert(low, own_low);
            sides.insert(high, own_high);
        }
    }
    sides
}
