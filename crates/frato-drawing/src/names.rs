//! What the places on the sheet of a part are called: by the joint that makes them and which of its faces, never by where
//! they are. How the keys are made up is described in `docs/specs/part-sheets.md`.

use std::collections::{BTreeMap, BTreeSet};

use frato_geom::DVec3;

use crate::body::{Body, Corner};
use crate::row::{Blank, MadeBy, OutlineEdge, PartRow};
use crate::things::{MOST_ALSO, Named, tidy};
use crate::view::{ONE_VALUE, Side};

/// A face with less than this share across a line does not say where the line ends.
const ALONG: f64 = 1e-6;
/// In place of a cut, for what belongs to the part itself.
const NO_CUT: MadeBy = MadeBy {
    joint: u64::MAX,
    partner: None,
    role: 0,
};

/// How well a source says what a place is. The first ones go before the others.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Rank {
    /// A face of one cut at the surface.
    Face,
    /// The same within the wood.
    Inside,
    /// Where two cuts meet.
    Shared,
    /// The same place of another recess in a row of equal ones.
    Alike,
    /// The end of the part, whatever makes it.
    End,
}

/// One thing that makes a place, as a piece of a key.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Source {
    rank: Rank,
    made_by: MadeBy,
    key: String,
}

impl Source {
    fn of_part(key: &str) -> Self {
        Self {
            rank: Rank::End,
            made_by: NO_CUT,
            key: key.to_owned(),
        }
    }

    /// A hole at its middle.
    pub(crate) fn hole(made_by: MadeBy) -> Self {
        Self {
            rank: Rank::Face,
            made_by,
            key: format!("{}.1", made_by.key()),
        }
    }

    pub(crate) fn key(&self) -> &str {
        &self.key
    }

    /// A place that is marked on the wood.
    pub(crate) fn point(label: &str) -> Self {
        Self {
            rank: Rank::Face,
            made_by: NO_CUT,
            key: mark_key(label),
        }
    }
}

/// The piece of a key that names a face of a cut by the way it looks. A single plane has no word.
pub(crate) fn face_key(made_by: MadeBy, words: Option<&str>) -> String {
    let own = made_by.key();
    words.map_or_else(|| own.clone(), |words| format!("{own}/{words}"))
}

/// The same for a mark by its text.
pub(crate) fn mark_key(label: &str) -> String {
    format!("point-{}", tidy(label))
}

/// Several things that make one: the first gives the key, the others give further ones. Without any it is as far from the
/// low end of its view as it is.
pub(crate) fn several(keys: impl IntoIterator<Item = String>, kind: &str, from_low: f64) -> Named {
    let mut known = BTreeSet::new();
    let mut keys = keys.into_iter().filter(|key| known.insert(key.clone()));
    let key = keys.next().unwrap_or_else(|| by_place(from_low));
    Named {
        key: format!("{kind}/{key}"),
        also: keys.map(|key| format!("{kind}/{key}")).collect(),
        parts: Vec::new(),
    }
}

fn by_place(from_low: f64) -> String {
    format!("p{:.0}", from_low.abs())
}

/// The name of every place in one direction of a view.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Names(Vec<(f64, Named)>);

impl Names {
    /// Places closer than a value of its own are one. `low` is where the view begins.
    pub(crate) fn new(mut found: Vec<(f64, Option<Source>)>, low: f64) -> Self {
        found.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut places: Vec<(f64, BTreeSet<Source>)> = Vec::new();
        for (at, source) in found {
            match places.last_mut() {
                Some((last, sources)) if at - *last < ONE_VALUE => sources.extend(source),
                _ => places.push((at, source.into_iter().collect())),
            }
        }
        let mut count: BTreeMap<&str, usize> = BTreeMap::new();
        for source in places.iter().flat_map(|(_, sources)| sources) {
            *count.entry(&source.key).or_default() += 1;
        }
        // What is there twice does not tell one place from the other.
        let main = |sources: &BTreeSet<Source>| {
            let is_single = |own: &&Source| count.get(own.key.as_str()) == Some(&1);
            let is_own = |own: &&Source| own.rank < Rank::Alike;
            let mut own = sources.iter().filter(is_own);
            let own = own.clone().find(is_single).or_else(|| own.next());
            let own = own.or_else(|| sources.iter().find(|own| own.rank == Rank::End));
            own.map(|own| own.key.clone())
        };
        let mains = places.iter().map(|(at, sources)| {
            let main = main(sources);
            main.unwrap_or_else(|| by_place(at - low))
        });
        let mains: Vec<String> = mains.collect();
        let taken: BTreeSet<&str> = mains.iter().map(String::as_str).collect();
        let named = places.iter().zip(&mains).map(|((at, sources), key)| {
            let others = sources
                .iter()
                .filter(|own| !taken.contains(own.key.as_str()));
            let (ends, others): (Vec<_>, Vec<_>) = others.partition(|own| own.rank == Rank::End);
            let room = MOST_ALSO.saturating_sub(ends.len());
            let also = others.into_iter().take(room).chain(ends);
            let own = Named {
                key: key.clone(),
                also: also.map(|own| own.key.clone()).collect(),
                parts: Vec::new(),
            };
            (*at, own)
        });
        Self(named.collect())
    }

    /// The name of what lies nearest to a place, where `place` turns a value of the part into one.
    pub(crate) fn at(&self, at: f64, place: impl Fn(f64) -> f64) -> Named {
        let away = |own: &&(f64, Named)| (place(own.0) - at).abs();
        let nearest = self.0.iter().min_by(|a, b| away(a).total_cmp(&away(b)));
        nearest.map(|own| own.1.clone()).unwrap_or_default()
    }
}

/// What the ends of a view are called: the left and the right one, the lower and the upper one.
pub(crate) fn ends(side: Side, blank: &Blank) -> [[Source; 2]; 2] {
    let names = if matches!(blank, Blank::Panel { .. }) {
        match side {
            Side::Top => [["start", "end"], ["low", "high"]],
            Side::Bottom => [["start", "end"], ["high", "low"]],
            Side::Front => [["start", "end"], ["reverse", "face"]],
            Side::Back => [["start", "end"], ["face", "reverse"]],
            Side::Left => [["high", "low"], ["reverse", "face"]],
            Side::Right => [["low", "high"], ["reverse", "face"]],
        }
    } else {
        match side {
            Side::Front => [["start", "end"], ["under", "top"]],
            Side::Top => [["start", "end"], ["front", "back"]],
            Side::Back => [["start", "end"], ["top", "under"]],
            Side::Bottom => [["start", "end"], ["back", "front"]],
            Side::Left => [["back", "front"], ["under", "top"]],
            Side::Right => [["front", "back"], ["under", "top"]],
        }
    };
    names.map(|pair| pair.map(Source::of_part))
}

/// The face of the blank that a side shows, by its place among [`Blank::faces`].
fn face_of(side: Side, blank: &Blank) -> Option<usize> {
    let is_panel = matches!(blank, Blank::Panel { .. });
    match side {
        Side::Bottom if is_panel => Some(0),
        Side::Top if is_panel => Some(1),
        _ if is_panel => None,
        Side::Front => Some(Blank::FRONT),
        Side::Back => Some(Blank::BACK),
        Side::Bottom => Some(Blank::UNDER),
        Side::Top => Some(Blank::TOP),
        Side::Left => Some(Blank::START),
        Side::Right => Some(Blank::END),
    }
}

/// What makes an edge of a panel, given by its place among [`Blank::faces`], and which number it has there.
fn edge_of(face: usize, row: &PartRow) -> (MadeBy, usize) {
    match row.edge(face.saturating_sub(2)) {
        OutlineEdge::Drawn(number) => (NO_CUT, (number as usize).saturating_add(1)),
        OutlineEdge::Made(made_by) => (made_by, 1),
    }
}

fn blank_name(face: usize, row: &PartRow) -> String {
    let is_panel = matches!(row.blank, Blank::Panel { .. });
    match face {
        0 if is_panel => "reverse".to_owned(),
        1 if is_panel => "face".to_owned(),
        _ if is_panel => match edge_of(face, row) {
            (NO_CUT, number) => format!("o{number}"),
            (made_by, _) => made_by.key(),
        },
        Blank::START => "start".to_owned(),
        Blank::END => "end".to_owned(),
        Blank::FRONT => "front".to_owned(),
        Blank::BACK => "back".to_owned(),
        Blank::UNDER => "under".to_owned(),
        _ => "top".to_owned(),
    }
}

/// The faces of one cut, or of the outline, that meet at a place.
#[derive(Default)]
struct Faces<'a> {
    words: BTreeSet<&'a str>,
    /// Those that only touch the wood there. They say something only if there is no other.
    beside_wood: BTreeSet<&'a str>,
    /// Edges of the outline.
    numbers: BTreeSet<usize>,
}

impl Faces<'_> {
    fn key(&self, made_by: MadeBy) -> String {
        if made_by == NO_CUT {
            let numbers: Vec<String> = self.numbers.iter().map(usize::to_string).collect();
            return format!("o{}", numbers.join("-"));
        }
        let own = if self.words.is_empty() {
            &self.beside_wood
        } else {
            &self.words
        };
        let words: Vec<&str> = own.iter().copied().collect();
        let words = (!words.is_empty()).then(|| words.join("."));
        face_key(made_by, words.as_deref())
    }
}

/// What makes the place of a corner along a direction of a view: the faces there that lie across it. `alike` stands for
/// another one, if the corner is asked for in the name of an equal recess.
pub(crate) fn source(
    corner: &Corner,
    along: DVec3,
    side: Side,
    (row, body): (&PartRow, &Body),
    alike: Option<[usize; 2]>,
) -> Option<Source> {
    let is_across = |normal: DVec3| normal.dot(along).abs() > ALONG;
    let is_panel = matches!(row.blank, Blank::Panel { .. });
    let is_outline = |face: usize| is_panel && face > 1;
    let own_face = face_of(side, &row.blank);
    let mut faces: BTreeMap<MadeBy, Faces> = BTreeMap::new();
    let (mut beside, mut is_at_surface) = (BTreeSet::new(), own_face.is_none());
    for face in &corner.faces {
        let Some(group) = face.group else {
            is_at_surface |= own_face == Some(face.face);
            if !is_across(face.normal) {
                if own_face != Some(face.face) {
                    beside.insert(face.face);
                }
            } else if is_outline(face.face) {
                let (made_by, number) = edge_of(face.face, row);
                faces.entry(made_by).or_default().numbers.insert(number);
            } else {
                // Here the part ends, and nothing else has to say so.
                return Some(Source::of_part(&blank_name(face.face, row)));
            }
            continue;
        };
        // An equal recess has the same faces, whatever the order in which its body has them.
        let called = body.groups.get(group).and_then(|own| {
            let (words, is_in_wood) = own.called.get(face.face)?;
            Some((words.as_str(), *is_in_wood))
        });
        let group = match alike {
            Some([from, to]) if from == group => to,
            _ => group,
        };
        let made_by = body.groups.get(group).and_then(|group| group.made_by);
        if let Some(made_by) = made_by.filter(|_| is_across(face.normal)) {
            let own = faces.entry(made_by).or_default();
            match called {
                Some((words, true)) => own.words.insert(words),
                Some((words, false)) => own.beside_wood.insert(words),
                None => false,
            };
        }
    }
    let made_by = *faces.keys().next()?;
    let pieces = faces.iter().map(|(made_by, faces)| faces.key(*made_by));
    let mut key = pieces.collect::<Vec<_>>().join("+");
    for face in beside {
        key.push('/');
        key.push_str(&blank_name(face, row));
    }
    if !is_at_surface {
        key.push_str("/in");
    }
    let rank = match (alike.is_some(), faces.len() > 1, is_at_surface) {
        (true, ..) => Rank::Alike,
        (_, true, _) => Rank::Shared,
        (.., false) => Rank::Inside,
        _ => Rank::Face,
    };
    Some(Source { rank, made_by, key })
}
