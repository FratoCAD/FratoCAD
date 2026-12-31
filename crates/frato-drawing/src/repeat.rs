//! Equal recesses at equal distances, such as the housings in the string of a stair. The first one is
//! dimensioned fully, the others only where they begin; more than that and nobody finds the number that
//! counts.

use std::collections::{BTreeMap, BTreeSet};

use frato_geom::DVec3;

use crate::body::{Corner, Group};
use crate::row::shape_faces;
use crate::view::ONE_VALUE;

/// Fewer than this are dimensioned one by one, and so are those with fewer places along the part: a
/// mortise has two.
const LEAST: usize = 4;
const PLACES: usize = 3;
/// Recesses of more kinds than this are not compared.
const KINDS: usize = 50;

/// Recesses that differ only by their place along the part.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Repeat {
    /// The groups from the left, and how far each lies from the first one.
    members: Vec<(usize, f64)>,
    /// From one to the next.
    step: f64,
}

impl Repeat {
    /// The groups from the left.
    pub(crate) fn groups(&self) -> impl Iterator<Item = usize> + '_ {
        self.members.iter().map(|(group, _)| *group)
    }

    fn first(&self) -> Option<usize> {
        self.members.first().map(|(group, _)| *group)
    }
}

/// A recess: its group, its place along the part, and its faces seen from there.
struct Recess {
    group: usize,
    at: f64,
    faces: Vec<[f64; 4]>,
}

impl Recess {
    fn is_like(&self, other: &Self) -> bool {
        let mut pairs = self
            .faces
            .iter()
            .flatten()
            .zip(other.faces.iter().flatten());
        self.faces.len() == other.faces.len() && pairs.all(|(a, b)| (a - b).abs() < 1e-3)
    }
}

/// The rows of equal recesses among the cuts of a part with these corners.
pub(crate) fn find(groups: &[Group], corners: &[Corner]) -> Vec<Repeat> {
    let mut kinds: Vec<Vec<Recess>> = Vec::new();
    for (group, shape) in groups
        .iter()
        .enumerate()
        .filter_map(|(index, group)| Some((index, group.shape.as_ref()?)))
    {
        let at = shape.frame().origin().x;
        let faces = shape_faces(shape).into_iter().map(|plane| {
            let normal = plane.normal();
            [
                normal.x,
                normal.y,
                normal.z,
                normal.dot(plane.origin()) - normal.x * at,
            ]
        });
        let recess = Recess {
            group,
            at,
            faces: faces.collect(),
        };
        let has_room = kinds.len() < KINDS;
        let is_like = |kind: &&mut Vec<Recess>| kind.first().is_some_and(|f| f.is_like(&recess));
        match kinds.iter_mut().find(is_like) {
            Some(kind) => kind.push(recess),
            None if has_room => kinds.push(vec![recess]),
            None => {}
        }
    }
    let mut found: Vec<Repeat> = kinds.into_iter().flat_map(rows).collect();
    let places = places(corners.iter());
    found.retain(|row| {
        let first = row.first().and_then(|first| places.get(&first));
        first.is_some_and(|places| places.len() >= PLACES)
    });
    found
}

/// The different places at which each recess has corners, in rising order.
fn places<'a>(corners: impl Iterator<Item = &'a Corner>) -> BTreeMap<usize, Vec<f64>> {
    let mut places: BTreeMap<usize, Vec<f64>> = BTreeMap::new();
    for corner in corners {
        for group in &corner.groups {
            places.entry(*group).or_default().push(corner.point.x);
        }
    }
    for places in places.values_mut() {
        places.sort_by(f64::total_cmp);
        places.dedup_by(|a, b| (*a - *b).abs() < ONE_VALUE);
    }
    places
}

/// The stretches in which the recesses of one kind follow each other at the same distance.
fn rows(mut kind: Vec<Recess>) -> Vec<Repeat> {
    kind.sort_by(|a, b| a.at.total_cmp(&b.at));
    let mut found: Vec<Repeat> = Vec::new();
    let mut rest = kind.as_slice();
    while let [first, second, ..] = rest {
        let step = second.at - first.at;
        let mut expected = first.at;
        let own = rest.iter().take_while(|recess| {
            let is_there = (recess.at - expected).abs() < ONE_VALUE;
            expected += step;
            is_there
        });
        let members: Vec<_> = own.map(|r| (r.group, r.at - first.at)).collect();
        // The last one may be the first of the next row.
        rest = rest.get(members.len().max(2) - 1..).unwrap_or_default();
        if members.len() >= LEAST && step > ONE_VALUE {
            found.push(Repeat { members, step });
        }
    }
    found
}

/// What one view shows of the rows.
#[derive(Debug, Default)]
pub(crate) struct Shown {
    /// Groups that only show where they begin.
    pub(crate) brief: BTreeSet<usize>,
    /// How many there are and how far apart, by the first group of each row.
    pub(crate) counts: BTreeMap<usize, (usize, f64)>,
}

/// A row as one side of the part shows it.
struct Stretch<'a> {
    row: &'a Repeat,
    /// The extent of the first recess.
    from: f64,
    to: f64,
}

impl Stretch<'_> {
    /// From the first recess to the last one.
    fn length(&self) -> f64 {
        self.row
            .members
            .last()
            .map_or(0.0, |(_, from_first)| *from_first)
    }

    fn is_beside(&self, longer: &Self) -> bool {
        let step = longer.row.step;
        (step - self.row.step).abs() < ONE_VALUE
            && self.from > longer.from - step
            && self.from + self.length() < longer.from + longer.length() + step
    }

    /// Whether a place lies behind the first recess and not behind the last one.
    fn repeats(&self, at: f64) -> bool {
        at > self.to + ONE_VALUE && at < self.to + self.length() + ONE_VALUE
    }
}

/// Takes the corners of a long side away that say again what one lying a step further left says.
pub(crate) fn thin(rows: &[Repeat], corners: &mut Vec<&Corner>) -> Shown {
    let mut shown = Shown::default();
    let places = places(corners.iter().copied());
    let mut stretches: Vec<Stretch<'_>> = rows
        .iter()
        .filter_map(|row| {
            let own = places.get(&row.first()?)?;
            let (from, to) = (*own.first()?, *own.last()?);
            Some(Stretch { row, from, to })
        })
        .collect();
    stretches.sort_by_key(|stretch| std::cmp::Reverse(stretch.row.members.len()));
    stretches.truncate(KINDS);
    let mut begins: BTreeMap<usize, f64> = BTreeMap::new();
    for (index, stretch) in stretches.iter().enumerate() {
        // Rows with the same step go side by side: the places of the longest tell those of the others.
        let mut longer = stretches.iter().take(index);
        let is_told = longer.any(|longer| stretch.is_beside(longer));
        let row = stretch.row;
        for (group, from_first) in &row.members {
            shown.brief.insert(*group);
            if !is_told {
                begins.insert(*group, stretch.from + from_first);
            }
        }
        if let Some(first) = row.first() {
            shown.counts.insert(first, (row.members.len(), row.step));
        }
    }
    // The last one of a row may be the first of the next.
    let counts = &shown.counts;
    shown.brief.retain(|group| !counts.contains_key(group));

    let mut points: Vec<DVec3> = corners.iter().map(|corner| corner.point).collect();
    points.sort_by(|a, b| a.x.total_cmp(&b.x));
    let is_there = |place: DVec3| {
        let first = points.partition_point(|point| point.x < place.x - ONE_VALUE);
        let near = points.iter().skip(first);
        near.take_while(|point| point.x < place.x + ONE_VALUE)
            .any(|point| point.distance(place) < ONE_VALUE)
    };
    corners.retain(|corner| {
        let at = corner.point;
        let begins_here = |group: &usize| {
            let begin = begins.get(group);
            begin.is_some_and(|begin| (at.x - begin).abs() < ONE_VALUE)
        };
        let is_again = |stretch: &Stretch<'_>| {
            stretch.repeats(at.x) && is_there(at - DVec3::X * stretch.row.step)
        };
        corner.groups.iter().any(begins_here) || !stretches.iter().any(is_again)
    });
    shown
}
