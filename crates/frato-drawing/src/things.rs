//! What stands on a plan as things of their own. Each has a key that stays the same as long as it says the same of the
//! same parts, so that a change by hand finds it again on the next drawing. How the keys are made up is described in
//! `docs/specs/drawings.md`.

use std::collections::{BTreeMap, BTreeSet};

use frato_geom::{DVec2, DVec3};
use serde::{Deserialize, Serialize};

use crate::plan::OwnForm;

/// A longer piece of a key is cut.
const LONGEST: usize = 40;
/// The same for a key of the caller.
const LONGEST_KEY: usize = 150;
/// So many further keys a thing has at most.
pub(crate) const MOST_ALSO: usize = 16;
/// Two places closer than this, in mm of the view, are one: only rounding could tell them apart.
const SAME_PLACE: f64 = 0.01;
/// Of each end of a length so many keys count, and its last one.
const EACH_END: usize = 3;

/// A side of a view on the paper.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Beside {
    Below,
    Right,
    Above,
    Left,
    Inside,
}

/// What a thing on a sheet is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThingKind {
    View,
    /// The name over a view and its scale.
    Name,
    /// The edges and cut faces of a part.
    Part,
    /// Lines that are no edges of a part, such as the swing of a door.
    Lines,
    Ground,
    /// A dimension line with its values.
    Chain(Beside),
    /// One value of a chain that counts from one end, with the line from the part.
    Value,
    /// The length between two places of a chain.
    Length,
    /// The width or the height of the whole view.
    Overall,
    /// The angle of a slanting part.
    Slope,
    Height,
    /// An axis of the building grid.
    Axis,
    /// The distance of two axes.
    Spacing,
    /// Where another view is cut.
    Trace,
    /// The letter at one end of it, or beside a ring.
    Letter,
    /// The line around what is drawn larger elsewhere.
    Ring,
    /// The number of a part.
    Number,
    Note,
    /// How many holes there are and how wide.
    Bore,
    /// The fasteners of a joint, and what is written beside them.
    Fastener,
    Fastening,
    /// A row of staples, nails or screws on sheathing.
    Fixing,
    /// A place that is marked for the crane, and its text.
    Spot,
    SpotText,
    North,
    Frame,
    TitleBlock,
    PartList,
    /// The lines of text under the views.
    Remarks,
    /// What somebody put there, see [`Own`](crate::Own).
    OwnDimension,
    OwnAngle,
    OwnRound,
    OwnLevel,
    OwnShape(OwnForm),
    OwnArea,
    OwnText,
    OwnNote,
    OwnSign,
    OwnPicture,
    /// The value of an angle that somebody put there.
    Figure,
}

impl ThingKind {
    /// Whether it can be hidden by hand.
    pub fn can_hide(self) -> bool {
        !matches!(
            self,
            Self::Part
                | Self::Lines
                | Self::Ground
                | Self::Spot
                | Self::Frame
                | Self::TitleBlock
                | Self::PartList
                | Self::Remarks
        )
    }
}

/// In which directions a thing can be moved by hand.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Moves {
    #[default]
    Not,
    Freely,
    /// Only up and down, such as a level dimension line.
    Up,
    /// Only to the right and left.
    Right,
}

impl Moves {
    /// What of a move it can follow.
    pub fn along(self, by: DVec2) -> DVec2 {
        match self {
            Self::Not => DVec2::ZERO,
            Self::Freely => by,
            Self::Up => DVec2::new(0.0, by.y),
            Self::Right => DVec2::new(by.x, 0.0),
        }
    }
}

/// The room that a text belongs to.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct OfRoom {
    pub name: String,
    /// In mm².
    pub area: f64,
}

/// Something on a sheet that can be chosen as one.
#[derive(Debug, Clone, PartialEq)]
pub struct Thing {
    pub key: String,
    /// Keys under which it can be found as well, such as those of the other parts that end at the same place.
    pub also: Vec<String>,
    pub kind: ThingKind,
    pub moves: Moves,
    /// Its place among the things of the sheet: it goes along with that one.
    pub within: Option<u32>,
    /// The parts it shows or measures, by [`PlanPart::id`](crate::PlanPart::id).
    pub parts: Vec<u64>,
    /// What is written there, such as the value of a dimension.
    pub text: String,
    pub room: Option<OfRoom>,
    pub low: DVec2,
    pub high: DVec2,
    /// The change by hand that it got, by its place in the list. Of several that meet in one label the first.
    pub change: Option<usize>,
    /// How far it was moved by hand itself.
    pub moved: DVec2,
    /// Hidden by hand, or with what it is within. It keeps its place then.
    pub is_hidden: bool,
    /// The places that a dimension measures: for one that somebody put there its points, for the others all places on
    /// their line, also those in a row of equal lengths.
    pub points: Vec<DVec2>,
    /// It stands for several equal ones that can grow, part and grow together: a change belongs to every such thing that
    /// holds any of those it knows.
    pub is_row: bool,
}

impl Thing {
    /// Whether there is anything of it. A number that found no room is counted on the sheet and not drawn.
    pub fn is_drawn(&self) -> bool {
        self.kind != ThingKind::Number || !self.text.is_empty()
    }

    /// All keys under which it can be found, its own first.
    pub fn keys(&self) -> impl Iterator<Item = &str> {
        std::iter::once(&self.key)
            .chain(&self.also)
            .map(String::as_str)
    }
}

/// A view on a sheet and how its paper belongs to the world.
#[derive(Debug, Clone, PartialEq)]
pub struct SheetView {
    pub key: String,
    pub name: String,
    /// 1 to this number.
    pub scale: f64,
    /// The corners of the picture without its dimensions.
    pub low: DVec2,
    pub high: DVec2,
    /// The point of the world at `low`, on the plane through its origin.
    pub origin: DVec3,
    /// Where right and up on the paper go in the world.
    pub right: DVec3,
    pub up: DVec3,
    /// The places of [`Marks::further`](crate::Marks::further) are left out of it, because the scale would have been
    /// smaller with them.
    pub is_bare: bool,
    /// The pieces that are drawn if a long timber is shortened by breaks, from the left. Without a break none.
    pub pieces: Vec<ViewPiece>,
}

/// A piece of a view between two breaks.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ViewPiece {
    /// From where to where it goes, in mm to the right of [`SheetView::origin`].
    pub from: f64,
    pub to: f64,
    /// Where it begins on the paper.
    pub at: f64,
}

/// How far a place lies outside of a stretch.
fn beside(at: f64, from: f64, to: f64) -> f64 {
    (from - at).max(at - to).max(0.0)
}

impl SheetView {
    /// The place on the paper of a point that is so far to the right of the origin and above it, in mm of the building. What
    /// lies in a break goes to the nearer piece.
    pub fn on_paper(&self, at: DVec2) -> DVec2 {
        let from = |own: &&ViewPiece| beside(at.x, own.from, own.to);
        let nearest = self.nearest(from);
        let x = nearest.map_or(self.low.x + at.x / self.scale, |own| {
            own.at + (self.on_piece(own, at.x) - own.from) / self.scale
        });
        DVec2::new(x, self.low.y + at.y / self.scale)
    }

    /// The same the other way round.
    pub fn from_paper(&self, place: DVec2) -> DVec2 {
        let end = |own: &ViewPiece| own.at + (own.to - own.from) / self.scale;
        let nearest = self.nearest(|own| beside(place.x, own.at, end(own)));
        let x = nearest.map_or((place.x - self.low.x) * self.scale, |own| {
            self.on_piece(own, own.from + (place.x - own.at) * self.scale)
        });
        DVec2::new(x, (place.y - self.low.y) * self.scale)
    }

    /// Where a point of the world is seen on the paper.
    pub fn see(&self, point: DVec3) -> DVec2 {
        let from = point - self.origin;
        self.on_paper(DVec2::new(from.dot(self.right), from.dot(self.up)))
    }

    /// The point on the plane of the view that is seen at a place of the paper.
    pub fn point(&self, place: DVec2) -> DVec3 {
        let at = self.from_paper(place);
        self.origin + self.right * at.x + self.up * at.y
    }

    fn nearest(&self, from: impl Fn(&&ViewPiece) -> f64) -> Option<&ViewPiece> {
        let pieces = self.pieces.iter();
        pieces.min_by(|a, b| from(a).total_cmp(&from(b)))
    }

    /// No piece goes on into a break, but the outer ends do.
    fn on_piece(&self, own: &ViewPiece, right: f64) -> f64 {
        let is_end = |end: Option<&ViewPiece>| end == Some(own);
        let least = (!is_end(self.pieces.first())).then_some(own.from);
        let most = (!is_end(self.pieces.last())).then_some(own.to);
        let right = least.map_or(right, |least| right.max(least));
        most.map_or(right, |most| right.min(most))
    }
}

/// What stands where it cannot be read or is cut off. The numbers are places among the views of the sheet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Clash {
    /// Something of the view lies beyond the frame of the sheet.
    OverEdge(usize),
    /// The view reaches into the part list and the title block.
    OverTitle(usize),
    Overlap(usize, usize),
}

/// A change by hand of one thing.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ByHand {
    pub key: String,
    /// The further keys the thing had when it was changed.
    pub also: Vec<String>,
    /// How large its room was then, in mm², if it belonged to one.
    pub area: Option<f64>,
    /// How far it is moved on the paper, to the right and up.
    pub by: DVec2,
    pub is_hidden: bool,
    /// Points of the world that a dimension line measures as well, and those that it leaves out. It is for
    /// [`ThingKind::Chain`].
    pub add: Vec<DVec3>,
    pub drop: Vec<DVec3>,
}

/// Which parts say a thing, and the piece of its key that comes from them.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Named {
    pub(crate) key: String,
    pub(crate) also: Vec<String>,
    pub(crate) parts: Vec<u64>,
}

impl Named {
    pub(crate) fn plain(key: &str) -> Self {
        Self {
            key: key.to_owned(),
            ..Self::default()
        }
    }

    pub(crate) fn part(id: u64) -> Self {
        Self {
            key: part_key(id),
            parts: if id == 0 { Vec::new() } else { vec![id] },
            ..Self::default()
        }
    }

    /// What lies between two places. It has the same name from either side, so that it is found again when the parts were
    /// turned and are seen the other way round.
    pub(crate) fn between(from: &Self, to: &Self) -> Self {
        // The last key is the end of the view, if the place has that.
        let keys = |own: &Self| -> Vec<String> {
            let first = std::iter::once(&own.key).chain(&own.also).take(EACH_END);
            let last = own.also.iter().skip(EACH_END - 1).last();
            first.chain(last).cloned().collect()
        };
        let (starts, ends) = (keys(from), keys(to));
        let pairs = starts.iter().flat_map(|a| ends.iter().map(move |b| (a, b)));
        let mut pairs = pairs.map(|(a, b)| {
            let (a, b) = if rank(b) < rank(a) { (b, a) } else { (a, b) };
            format!("{a}/{b}")
        });
        let mut parts = from.parts.clone();
        parts.extend(to.parts.iter().filter(|part| !from.parts.contains(part)));
        Self {
            key: pairs.next().unwrap_or_default(),
            also: pairs.take(MOST_ALSO).collect(),
            parts,
        }
    }
}

/// The order of two places in a key: the part with the lower number first.
fn rank(key: &str) -> (u64, &str) {
    let digits = key.strip_prefix('e').unwrap_or_default();
    let end = digits.find(|letter: char| !letter.is_ascii_digit());
    let number = digits.get(..end.unwrap_or(digits.len()));
    let number = number.and_then(|number| number.parse().ok());
    (number.unwrap_or(u64::MAX), key)
}

/// The piece of a key that names a part. Things without a number of their own, such as bolts, share one.
pub(crate) fn part_key(id: u64) -> String {
    if id == 0 {
        "other".to_owned()
    } else {
        format!("e{id}")
    }
}

/// A text as a piece of a key: without blanks, without what parts keys from each other, and without what tells twins apart.
pub(crate) fn tidy(text: &str) -> String {
    tidy_to(text, LONGEST)
}

/// The same for a key that the caller made up, such as that of a room by its walls. It may be longer.
pub(crate) fn tidy_key(key: &str) -> String {
    tidy_to(key, LONGEST_KEY)
}

fn tidy_to(text: &str, longest: usize) -> String {
    let is_apart = |c: char| c.is_whitespace() || c.is_control() || matches!(c, '/' | ',' | ';');
    let pieces = text.split(is_apart).filter(|piece| !piece.is_empty());
    let whole = pieces.collect::<Vec<_>>().join("_");
    if whole.is_empty() {
        "-".to_owned()
    } else {
        let shown = whole.chars().take(longest);
        shown.map(|c| if c == TWIN { '_' } else { c }).collect()
    }
}

/// Stands before the number of a thing that has its key in common with others, and nowhere else in a key.
pub(crate) const TWIN: char = '~';

/// The key of one of several things that would have the same, or of some that even their place does not tell apart.
fn twin_key(key: &str, [first, last]: [usize; 2], of: usize) -> String {
    if first == last {
        format!("{key}{TWIN}{first}of{of}")
    } else {
        format!("{key}{TWIN}{first}-{last}of{of}")
    }
}

/// Gives the things on a sheet keys of their own. Where nothing lasting tells several from each other, each says
/// how many they are: if one goes, a change by hand finds none of the others, instead of a wrong one. Their numbers go by
/// the places in mm of the view that they belong to, never by where they stand on the paper.
pub(crate) fn tell_twins_apart(things: &mut [Thing], places: &[DVec2]) {
    for (key, own) in alike(things, places) {
        let of = own.iter().map(Vec::len).sum();
        let mut before = 0;
        for same in own {
            let numbers = [before + 1, before + same.len()];
            before += same.len();
            for index in same {
                if let Some(thing) = things.get_mut(index) {
                    thing.key = twin_key(&key, numbers, of);
                    thing.also.clear();
                }
            }
        }
    }
}

/// Which place each of these values has among them, from the lowest on. Those that lie closer than `least` have the same.
pub(crate) fn ranks(values: &[f64], least: f64) -> Vec<usize> {
    let mut steps = values.to_vec();
    steps.sort_by(f64::total_cmp);
    steps.dedup_by(|next, own| *next - *own < least);
    let rank = |value: &f64| steps.partition_point(|step| step <= value);
    values.iter().map(rank).collect()
}

/// The keys that several things have, with those from the left and from below. Those at one place are together.
fn alike(things: &[Thing], places: &[DVec2]) -> Vec<(String, Vec<Vec<usize>>)> {
    let mut same: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
    for (index, thing) in things.iter().enumerate() {
        same.entry(&thing.key).or_default().push(index);
    }
    let several = same.into_iter().filter(|(_, own)| own.len() > 1);
    let several = several.map(|(key, own)| {
        let place = |index: &usize| places.get(*index).copied().unwrap_or_default();
        let [right, up] = [|at: DVec2| at.x, |at: DVec2| at.y].map(|way| {
            let along: Vec<f64> = own.iter().map(|index| way(place(index))).collect();
            ranks(&along, SAME_PLACE)
        });
        let mut at: BTreeMap<(usize, usize), Vec<usize>> = BTreeMap::new();
        for (place, index) in right.into_iter().zip(up).zip(own) {
            at.entry(place).or_default().push(index);
        }
        (key.to_owned(), at.into_values().collect())
    });
    several.collect()
}

/// What the keys of things begin with that are known by the walls around them or along them, whose numbers follow.
const BY_WALLS: [&str; 7] = [
    "room-",
    "height-0-room-",
    "height-1-room-",
    "across-up-",
    "across-right-",
    "storey-",
    "building-",
];

/// Numbers of walls as stretches from the first to the last one, in their order and apart from each other. A file can say
/// `1to4000000000`, so they are never counted out.
struct Walls(Vec<(u32, u32)>);

impl Walls {
    /// Reads `1-2-3` and `1to44-50-52`.
    fn of(text: &str) -> Option<Self> {
        let all = text.split('-').map(|own| {
            let (first, last) = own.split_once("to").unwrap_or((own, own));
            let own: (u32, u32) = (first.parse().ok()?, last.parse().ok()?);
            (own.0 <= own.1).then_some(own)
        });
        let mut all: Vec<(u32, u32)> = all.collect::<Option<_>>()?;
        all.sort_unstable();
        all.dedup_by(|next, own| {
            let is_one = next.0 <= own.1;
            if is_one {
                own.1 = own.1.max(next.1);
            }
            is_one
        });
        Some(Self(all))
    }

    fn count(&self) -> u64 {
        let all = self.0.iter();
        all.map(|(first, last)| u64::from(last - first) + 1).sum()
    }

    fn shared_with(&self, other: &Self) -> u64 {
        let (mut own, mut others) = (self.0.iter().peekable(), other.0.iter().peekable());
        let mut count = 0;
        while let (Some(a), Some(b)) = (own.peek(), others.peek()) {
            let (first, last) = (a.0.max(b.0), a.1.min(b.1));
            if first <= last {
                count += u64::from(last - first) + 1;
            }
            if a.1 <= b.1 {
                own.next();
            } else {
                others.next();
            }
        }
        count
    }
}

/// The walls that a key names a thing by, and the key without them.
fn walls_in(key: &str) -> Option<(String, Walls)> {
    let mut walls = None;
    let steps = key.split('/').map(|step| {
        let begins = BY_WALLS.iter().find(|begins| step.starts_with(**begins));
        let own = begins
            .filter(|_| walls.is_none())
            .and_then(|begins| Some((*begins, Walls::of(step.strip_prefix(*begins)?)?)));
        match own {
            Some((begins, numbers)) => {
                walls = Some(numbers);
                begins
            }
            None => step,
        }
    });
    let rest = steps.collect::<Vec<_>>().join("/");
    Some((rest, walls?))
}

/// Whether a room can be the same one with other walls: the smaller of the two areas is more than half of the larger one.
/// When two rooms become one, that can be so for one of them at most.
fn is_like_size(a: f64, b: f64) -> bool {
    a.min(b) * 2.0 > a.max(b)
}

/// Of things that are known by their walls the one that has the most of those in a key, and more than half of them. None
/// if there are two like that: nobody can tell then which one it was.
pub(crate) fn nearest_by_walls<'a>(
    key: &str,
    all: impl Iterator<Item = (usize, &'a str)>,
) -> Option<usize> {
    let (rest, walls) = walls_in(key)?;
    let shared = all.filter_map(|(index, key)| {
        let (own, others) = walls_in(key)?;
        (own == rest).then(|| (walls.shared_with(&others), index))
    });
    let shared: Vec<(u64, usize)> = shared.collect();
    let most = shared.iter().map(|own| own.0).max()?;
    let mut best = shared.iter().filter(|own| own.0 == most);
    let first = best.next()?;
    (best.next().is_none() && most * 2 > walls.count()).then_some(first.1)
}

/// Which things each change belongs to, or none if it is not on the sheet. The main keys count first, then the further
/// ones and at last the walls that a thing is known by, and no thing gets two changes. A change does not go to something that is not drawn: nobody would see it.
///
/// The labels of rows differ from that. Rows of fasteners, holes and equal recesses grow, part and grow together with the model, so
/// a change goes to every label that holds any of those it knows.
pub(crate) fn find(things: &[Thing], changes: &[ByHand]) -> Vec<Vec<usize>> {
    if changes.is_empty() {
        return Vec::new();
    }
    let mut rows: BTreeMap<&str, usize> = BTreeMap::new();
    let labels = things.iter().enumerate();
    for (index, thing) in labels.filter(|(_, own)| own.is_row) {
        for key in thing.keys() {
            rows.entry(key).or_insert(index);
        }
    }
    // What even its place does not tell apart is changed together.
    let mut same: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
    let twins = things.iter().enumerate();
    for (index, thing) in twins.filter(|(_, own)| own.key.contains(TWIN)) {
        same.entry(&thing.key).or_default().push(index);
    }
    let with_same = |index: usize| {
        let same = things.get(index).and_then(|own| same.get(own.key.as_str()));
        same.map_or_else(|| vec![index], Vec::clone)
    };
    let single = find_one(things, changes).into_iter().zip(changes);
    let found = single.map(|(own, change)| {
        let keys = std::iter::once(&change.key).chain(&change.also);
        let own_rows = keys.filter_map(|key| rows.get(key.as_str()).copied());
        let all: BTreeSet<usize> = own_rows.chain(own).flat_map(with_same).collect();
        all.into_iter().collect()
    });
    found.collect()
}

fn find_one(things: &[Thing], changes: &[ByHand]) -> Vec<Option<usize>> {
    let mut found = vec![None; changes.len()];
    let mut mains: BTreeMap<&str, usize> = BTreeMap::new();
    let mut others: BTreeMap<&str, usize> = BTreeMap::new();
    let is_single = |own: &Thing| own.is_drawn() && !own.is_row;
    let drawn = things.iter().enumerate().filter(|(_, own)| is_single(own));
    for (index, thing) in drawn {
        mains.entry(&thing.key).or_insert(index);
        for key in &thing.also {
            others.entry(key).or_insert(index);
        }
    }
    let mut taken = BTreeSet::new();
    for is_further in [false, true] {
        for among in [&mains, &others] {
            for (change, own) in changes.iter().zip(&mut found) {
                if own.is_some() {
                    continue;
                }
                let keys = if is_further {
                    change.also.as_slice()
                } else {
                    std::slice::from_ref(&change.key)
                };
                let things = keys.iter().filter_map(|key| among.get(key.as_str()));
                *own = things.copied().find(|index| !taken.contains(index));
                taken.extend(*own);
            }
        }
    }
    for (change, own) in changes.iter().zip(&mut found) {
        if own.is_none() {
            let fits = |index: usize| {
                let room = things.get(index).and_then(|thing| thing.room.as_ref());
                let areas = change.area.zip(room);
                areas.is_none_or(|(area, room)| is_like_size(area, room.area))
            };
            let mains = mains.iter().map(|(key, index)| (*index, *key));
            let nearest = nearest_by_walls(&change.key, mains);
            *own = nearest.filter(|index| fits(*index) && !taken.contains(index));
            taken.extend(*own);
        }
    }
    found
}
