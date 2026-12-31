//! Where a view finds room on a plan, and how views that stand in line go on doing so when the plan is laid out anew.

use std::collections::{BTreeMap, BTreeSet};

use frato_command::CommandError;
use frato_drawing::{
    Arrangement, Edits, Sheet, SheetSettings, SheetView, ThingKind, ViewPlace, off_line,
};
use frato_geom::DVec2;

use super::in_line::{LINES, Line, NEAR};
use super::picture::{Page, undrawn};
use super::seen::Seen;
use super::stored::{Drawing, Drawings, Placed};

/// Left between two views, in mm of the paper.
const GAP: f64 = 6.0;
/// Better are so many, because both get two letters above and below as soon as somebody adds a section.
const WIDE_GAP: f64 = 19.0;
/// Left between a view and the frame of the paper.
const EDGE: f64 = 3.0;
/// Left between a view and the title block, the part list or what somebody put on the sheet.
const OFF_FOOT: f64 = 1.0;
/// What found no room is told in a line of this height over the title block.
const NOTE: f64 = 5.0;
/// The steps in which room is looked for.
const STEP: f64 = 5.0;
/// A detail is not larger than this part of the paper.
const SHARE: f64 = 0.35;
/// The scales that the program chooses by itself for a single view.
const SCALES: [f64; 10] = [1.0, 2.0, 5.0, 10.0, 20.0, 25.0, 50.0, 100.0, 200.0, 500.0];

/// A rectangle on the paper.
#[derive(Debug, Clone, Copy)]
struct Room {
    low: DVec2,
    high: DVec2,
}

impl Room {
    fn at(&self, at: DVec2) -> Self {
        Self {
            low: self.low + at,
            high: self.high + at,
        }
    }

    /// The box around both.
    fn with(&self, other: &Self) -> Self {
        Self {
            low: self.low.min(other.low),
            high: self.high.max(other.high),
        }
    }

    fn is_apart(&self, other: &Self, gap: f64) -> bool {
        (self.low.cmpge(other.high + gap) | self.high.cmple(other.low - gap)).any()
    }

    fn is_within(&self, other: &Self) -> bool {
        self.low.cmpge(other.low).all() && self.high.cmple(other.high).all()
    }
}

/// A view and all that belongs to it, on the paper.
#[derive(Debug, Clone)]
struct Spot {
    view: SheetView,
    room: Room,
    is_detail: bool,
}

impl Spot {
    /// The same with the lower left corner of its picture at another place.
    fn moved_to(&self, at: DVec2) -> Self {
        let by = at - self.view.low;
        let mut own = self.clone();
        own.view.low = at;
        own.view.high += by;
        own.room = self.room.at(by);
        own
    }

    /// Where its picture has to lie to be in line with another view.
    fn in_line(&self, other: &Self, line: Line) -> Option<f64> {
        let off = line.of(off_line(&other.view, &self.view))?;
        Some(line.number(self.view.low) - off)
    }
}

/// What lies on a sheet, and where there is still room.
#[derive(Clone)]
struct Table {
    frame: Room,
    taken: Vec<Room>,
    spots: Vec<Spot>,
}

/// The room of everything that somebody put on a sheet, as large as it is drawn. Of lines only the paper that they run over
/// is taken: a frame around the whole sheet leaves room within.
fn put_there(sheet: &Sheet) -> Vec<Room> {
    let kind_of = |thing: Option<u32>| {
        let index = usize::try_from(thing?).ok()?;
        let own = sheet.things.get(index)?;
        own.key.starts_with("own/").then_some((index, own.kind))
    };
    let around = |points: &[DVec2]| {
        let rooms = points.iter().map(|at| Room {
            low: *at,
            high: *at,
        });
        rooms.reduce(|a, b| a.with(&b))
    };
    let mut rooms = Vec::new();
    // A hatching has very many lines, and there is no room between them.
    let mut areas: BTreeMap<usize, Room> = BTreeMap::new();
    for line in &sheet.lines {
        let Some((index, kind)) = kind_of(line.thing) else {
            continue;
        };
        if kind == ThingKind::OwnArea {
            if let Some(own) = around(&line.points) {
                let all = areas.entry(index).or_insert(own);
                *all = all.with(&own);
            }
            continue;
        }
        for (a, b) in line.points.iter().zip(line.points.iter().skip(1)) {
            // A level or upright piece is its own box, and a slanting one is as good as that in short pieces.
            let across = (*b - *a).abs().min_element();
            let count = steps(across).count();
            let at = |own: usize| {
                let part = f64::from(u32::try_from(own).unwrap_or(u32::MAX));
                a.lerp(
                    *b,
                    part / f64::from(u32::try_from(count).unwrap_or(u32::MAX)),
                )
            };
            rooms.extend((0..count).filter_map(|own| around(&[at(own), at(own + 1)])));
        }
    }
    rooms.extend(areas.into_values());
    let fills = sheet.fills.iter().map(|own| (own.thing, &own.points));
    let shades = sheet.shades.iter();
    let shades = shades.flat_map(|own| own.outlines.iter().map(|line| (own.thing, line)));
    let faces = fills.chain(shades).filter(|own| kind_of(own.0).is_some());
    rooms.extend(faces.filter_map(|(_, points)| around(points)));
    let texts = sheet.texts.iter().map(|own| (own.thing, own.bounds()));
    let pictures = sheet.pictures.iter();
    let pictures = pictures.map(|own| (own.thing, (own.at, own.at + own.size)));
    let boxes = texts.chain(pictures).filter(|own| kind_of(own.0).is_some());
    rooms.extend(boxes.map(|(_, (low, high))| Room { low, high }));
    rooms
}

/// So many steps to the right or down, as far as the paper goes.
fn steps(length: f64) -> impl Iterator<Item = f64> {
    let all = (0..=400_u32).map(f64::from).map(|n| n * STEP);
    all.take_while(move |own| *own <= length)
}

impl Table {
    /// `foot` is the height that the title block and the part list take, or may take.
    fn of(sheet: &Sheet, settings: &SheetSettings, drawing: &Drawing, foot: f64) -> Self {
        let (low, high) = settings.frame();
        let frame = Room {
            low: low + EDGE,
            high: high - EDGE,
        };
        let mut things = sheet.things.iter();
        let has_list = things.any(|thing| thing.kind == ThingKind::PartList);
        let mut taken = put_there(sheet);
        for thing in &sheet.things {
            // The list and the title block may grow over all of their strip.
            let from = match thing.kind {
                ThingKind::TitleBlock if !has_list => thing.low.x,
                ThingKind::PartList => low.x,
                ThingKind::Remarks if thing.low != thing.high => {
                    let (low, high) = (thing.low, thing.high);
                    taken.push(Room { low, high });
                    continue;
                }
                _ => continue,
            };
            taken.push(Room {
                low: DVec2::new(from, low.y),
                high: DVec2::new(high.x, low.y + foot),
            });
        }
        let spots = sheet.views.iter().filter_map(|view| {
            let mut things = sheet.things.iter();
            let own = things.find(|thing| {
                thing.kind == ThingKind::View && thing.key == view.key && !thing.is_hidden
            })?;
            let (low, high) = (own.low, own.high);
            Some(Spot {
                view: view.clone(),
                room: Room { low, high },
                is_detail: drawing.view(&view.key).is_some_and(Placed::is_detail),
            })
        });
        Self {
            frame,
            taken,
            spots: spots.collect(),
        }
    }

    fn spot(&self, key: &str) -> Option<&Spot> {
        self.spots.iter().find(|spot| spot.view.key == key)
    }

    fn take(&mut self, key: &str) -> Option<Spot> {
        let at = self.spots.iter().position(|spot| spot.view.key == key)?;
        Some(self.spots.remove(at))
    }

    fn has_room(&self, own: &Spot, gap: f64) -> bool {
        let own = &own.room;
        own.is_within(&self.frame)
            && self.taken.iter().all(|other| own.is_apart(other, OFF_FOOT))
            && self
                .spots
                .iter()
                .all(|other| own.is_apart(&other.room, gap))
    }

    /// The nearest free place in line with a view that is on the paper: below or to the right first.
    fn beside(&self, own: &Spot, other: &Spot, line: Line, gap: f64) -> Option<Spot> {
        let along = own.in_line(other, line)?;
        let before = own.view.low - own.room.low;
        let after = own.room.high - own.view.low;
        let size = self.frame.high - self.frame.low;
        let room = &other.room;
        let places: [Vec<DVec2>; 2] = match line {
            Line::Plumb => [
                steps(size.y)
                    .map(|step| DVec2::new(along, room.low.y - gap - after.y - step))
                    .collect(),
                steps(size.y)
                    .map(|step| DVec2::new(along, room.high.y + gap + before.y + step))
                    .collect(),
            ],
            Line::Level => [
                steps(size.x)
                    .map(|step| DVec2::new(room.high.x + gap + before.x + step, along))
                    .collect(),
                steps(size.x)
                    .map(|step| DVec2::new(room.low.x - gap - after.x - step, along))
                    .collect(),
            ],
        };
        let mut all = places.into_iter().flatten().map(|at| own.moved_to(at));
        all.find(|own| self.has_room(own, gap))
    }

    /// The first free place from the upper left corner on.
    fn anywhere(&self, own: &Spot, gap: f64) -> Option<Spot> {
        let Room { low, high } = self.frame;
        let corner = own.view.low + DVec2::new(low.x - own.room.low.x, high.y - own.room.high.y);
        let size = high - low;
        let mut all = steps(size.y).flat_map(|down| {
            steps(size.x).map(move |right| own.moved_to(corner + DVec2::new(right, -down)))
        });
        all.find(|own| self.has_room(own, gap))
    }

    /// A free place in all of these lines, each with a view that is on the paper already.
    fn in_lines(&self, own: &Spot, lines: &[(Line, String)]) -> Option<Spot> {
        if let [(line, other)] = lines {
            let other = self.spot(other)?;
            return [WIDE_GAP, GAP]
                .into_iter()
                .find_map(|gap| self.beside(own, other, *line, gap));
        }
        let mut at = own.view.low;
        for (line, other) in lines {
            let along = own.in_line(self.spot(other)?, *line)?;
            match line {
                Line::Plumb => at.x = along,
                Line::Level => at.y = along,
            }
        }
        Some(own.moved_to(at)).filter(|own| self.has_room(own, GAP))
    }
}

/// The lines in which a view follows others.
fn lines_of(key: &str, held: &[(String, Line, String)]) -> Vec<(Line, String)> {
    let own = held.iter().filter(|(own, ..)| own == key);
    own.map(|(_, line, other)| (*line, other.clone())).collect()
}

/// Whether a sheet shows a view in line with another one.
fn is_held(table: &Table, (key, line, other): &(String, Line, String)) -> bool {
    let (own, other) = (table.spot(key), table.spot(other));
    let both = own.zip(other);
    let at = both.and_then(|(own, other)| Some((own, own.in_line(other, *line)?)));
    at.is_some_and(|(own, at)| (at - line.number(own.view.low)).abs() < NEAR)
}

/// The lines among these that a sheet does not show, though it has both views.
pub(super) fn lost_lines(
    sheet: &Sheet,
    settings: &SheetSettings,
    drawing: &Drawing,
    held: &[(String, Line, String)],
) -> Vec<(String, Line, String)> {
    let table = Table::of(sheet, settings, drawing, sheet.foot);
    let lost = held.iter().filter(|own| {
        let is_there = table.spot(&own.0).is_some() && table.spot(&own.2).is_some();
        is_there && !is_held(&table, own)
    });
    lost.cloned().collect()
}

/// Other places for the views of a sheet, so that all of these lines hold again. None if there is no room for that.
pub(super) fn lined_up(
    sheet: &Sheet,
    settings: &SheetSettings,
    drawing: &Drawing,
    held: &[(String, Line, String)],
) -> Option<BTreeMap<String, DVec2>> {
    let whole = Table::of(sheet, settings, drawing, sheet.foot);
    let is_there = |own: &&(String, Line, String)| {
        whole.spot(&own.0).is_some() && whole.spot(&own.2).is_some()
    };
    let held: Vec<_> = held.iter().filter(is_there).cloned().collect();
    let places = |table: &Table| {
        let spots = table.spots.iter();
        spots
            .map(|spot| (spot.view.key.clone(), spot.view.low))
            .collect()
    };
    // The views that follow come after those they follow. A ring of them has no first one.
    let mut order: Vec<String> = Vec::new();
    for _ in 0..=whole.spots.len() {
        for spot in &whole.spots {
            let key = &spot.view.key;
            let mut lines = lines_of(key, &held).into_iter();
            if !order.contains(key) && lines.all(|(_, other)| order.contains(&other)) {
                order.push(key.clone());
            }
        }
    }
    if order.len() < whole.spots.len() {
        return None;
    }
    // First only those are moved that lost their line.
    let mut table = whole.clone();
    let is_moved = |key: &str| {
        let mut own = held.iter().filter(|own| own.0 == key);
        own.any(|own| !is_held(&whole, own))
    };
    let moved: Vec<&String> = order.iter().filter(|key| is_moved(key)).collect();
    let taken: Vec<Spot> = moved.iter().filter_map(|key| table.take(key)).collect();
    let is_done = taken.into_iter().all(|own| {
        let place = table.in_lines(&own, &lines_of(&own.view.key, &held));
        place.map(|own| table.spots.push(own)).is_some()
    });
    if is_done && held.iter().all(|own| is_held(&table, own)) {
        return Some(places(&table));
    }
    // Then all of them, first those that others stand in line with.
    let leaders: BTreeSet<&String> = held.iter().map(|(_, _, other)| other).collect();
    let mut table = whole.clone();
    table.spots.clear();
    let is_in_line = |key: &&String| leaders.contains(key) || !lines_of(key, &held).is_empty();
    let (first, rest): (Vec<&String>, Vec<&String>) = order.iter().partition(is_in_line);
    for key in first.into_iter().chain(rest) {
        let own = whole.spot(key)?;
        let lines = lines_of(key, &held);
        let place = if lines.is_empty() {
            table.anywhere(own, GAP)
        } else {
            table.in_lines(own, &lines)
        };
        table.spots.push(place?);
    }
    Some(places(&table))
}

/// Where a view goes, and with which others it is in line there.
pub(super) struct Found {
    pub at: DVec2,
    pub follows: Vec<(Line, String)>,
    /// There is no room on the paper.
    pub is_beside: bool,
}

/// How the view would lie with the lower left corner of its picture in the corner of the paper.
fn alone(page: &Page, seen: &Seen, key: &str, scale: f64) -> Result<Option<Spot>, CommandError> {
    let only = [(key.to_owned(), None)];
    let arrangement = Arrangement {
        scale,
        foot: page.sheet.foot,
        views: vec![ViewPlace {
            key: key.to_owned(),
            ..ViewPlace::default()
        }],
    };
    let sheet = if page.drawing.part_shown().is_some() {
        let (drawing, from) = (&page.drawing, (seen, &page.says));
        drawing.drawn(from, &page.settings, arrangement, &Edits::default())
    } else {
        seen.with(|whole| {
            let one = page.says.on(whole).only(&only);
            one.arranged(&page.settings, &arrangement, &Edits::default())
        })
    };
    let sheet = sheet.map_err(|error| undrawn(&error))?;
    let mut table = Table::of(&sheet, &page.settings, &page.drawing, sheet.foot);
    Ok(table.take(key))
}

/// Looks for room for a view that `seen` has and the sheet of the page does not: where it was before, else in line with
/// another one, the next one to it, and then from the upper left corner on.
pub(super) fn find_room(
    page: &Page,
    seen: &Seen,
    key: &str,
    (scale, is_detail): (f64, bool),
    before: Option<DVec2>,
) -> Result<Option<Found>, CommandError> {
    let Some(own) = alone(page, seen, key, scale)? else {
        return Ok(None);
    };
    let sheet = &page.sheet;
    let stands = page.seen.stands();
    // The strip with the title block may take what it had, but it need not.
    let feet = [sheet.foot + NOTE, sheet.foot, page.drawing.foot];
    let tables = feet.map(|foot| Table::of(sheet, &page.settings, &page.drawing, foot));
    for table in &tables {
        let old = before.map(|at| own.moved_to(at));
        if let Some(own) = old.filter(|own| table.has_room(own, GAP)) {
            let follows = LINES.into_iter().filter_map(|line| {
                let mut others = table.spots.iter().filter(|_| !is_detail);
                let other = others.find(|other| {
                    let at = own.in_line(other, line).filter(|_| !other.is_detail);
                    at.is_some_and(|at| (at - line.number(own.view.low)).abs() < NEAR)
                })?;
                Some((line, page.drawing.leader(&other.view.key, line, &stands)))
            });
            return Ok(Some(Found {
                at: own.view.low,
                follows: follows.collect(),
                is_beside: false,
            }));
        }
        let others = [WIDE_GAP, GAP]
            .into_iter()
            .flat_map(|gap| table.spots.iter().map(move |other| (gap, other)));
        for (gap, other) in others.filter(|(_, other)| !is_detail && !other.is_detail) {
            // One that looks the same way has both lines in common and goes anywhere.
            let lines = LINES.map(|line| own.in_line(other, line).map(|_| line));
            let ([Some(line), None] | [None, Some(line)]) = lines else {
                continue;
            };
            if let Some(own) = table.beside(&own, other, line, gap) {
                let leader = page.drawing.leader(&other.view.key, line, &stands);
                return Ok(Some(Found {
                    at: own.view.low,
                    follows: vec![(line, leader)],
                    is_beside: false,
                }));
            }
        }
        let free = [WIDE_GAP, GAP]
            .into_iter()
            .find_map(|gap| table.anywhere(&own, gap));
        if let Some(own) = free {
            return Ok(Some(Found {
                at: own.view.low,
                follows: Vec::new(),
                is_beside: false,
            }));
        }
    }
    // Beside the paper, at its middle, and beside what lies there already.
    let taken = tables.iter().flat_map(|table| &table.spots);
    let taken = taken.map(|other| other.room.high.x);
    let x = taken.fold(sheet.size.x, f64::max) + GAP;
    let middle = own.room.low.midpoint(own.room.high).y;
    let by = DVec2::new(x - own.room.low.x, sheet.size.y / 2.0 - middle);
    Ok(Some(Found {
        at: own.view.low + by,
        follows: Vec::new(),
        is_beside: true,
    }))
}

impl Drawing {
    /// After a view was put in line it lies on no other one: where it would, it goes to the usual distance below or
    /// beside the one that it is in line with.
    pub(super) fn make_room_in_line(&mut self, key: &str, page: &Page) {
        let mut table = Table::of(&page.sheet, &page.settings, self, page.sheet.foot);
        let (Some(own), Some(view)) = (table.take(key), self.view(key)) else {
            return;
        };
        let lines = LINES.into_iter();
        let lines = lines.filter_map(|line| Some((line, view.follows(line)?.to_owned())));
        let lines: Vec<(Line, String)> = lines.collect();
        let mut at = own.view.low;
        for (line, other) in &lines {
            let along = table
                .spot(other)
                .and_then(|other| own.in_line(other, *line));
            match (line, along) {
                (Line::Plumb, Some(along)) => at.x = along,
                (Line::Level, Some(along)) => at.y = along,
                (_, None) => {}
            }
        }
        let is_free = |own: &Spot| {
            let mut others = table.spots.iter();
            others.all(|other| own.room.is_apart(&other.room, 0.0))
        };
        if is_free(&own.moved_to(at)) {
            return;
        }
        let first = lines.get(..1).unwrap_or_default();
        let Some(place) = table.in_lines(&own, first) else {
            return;
        };
        if let Some(view) = self.view_mut(key) {
            view.at = place.view.low.to_array();
            // Only one of two lines may lead to a free place.
            for (line, _) in lines.iter().skip(1) {
                view.follow(*line, None);
            }
        }
    }
}

/// The scales for a view that may be smaller than the others, the wanted one first.
pub(super) fn smaller_scales(wanted: f64) -> Vec<f64> {
    let more = SCALES.into_iter().filter(|scale| *scale > wanted).take(3);
    std::iter::once(wanted).chain(more).collect()
}

/// The scale of a detail of this size: the largest that leaves room for the rest, and larger than the view it is from.
pub(super) fn detail_scale(size: DVec2, paper: DVec2, from: f64) -> f64 {
    let mut fitting = SCALES.into_iter();
    let fitting = fitting.find(|scale| (size / *scale).cmple(paper * SHARE).all());
    let larger = SCALES.into_iter().rev().find(|scale| *scale < from);
    let (fitting, larger) = (fitting.unwrap_or(from), larger.unwrap_or(from));
    fitting.min(larger)
}

/// The letter after those that are given: A to Z, then AA, AB and so on.
fn next_letter<'a>(given: impl Iterator<Item = &'a str>) -> Option<String> {
    let given: BTreeSet<&str> = given.collect();
    let letters = || ('A'..='Z').map(String::from);
    let double =
        letters().flat_map(|first| letters().map(move |second| format!("{first}{second}")));
    let mut all = letters().chain(double);
    all.find(|letter| !given.contains(letter.as_str()))
}

impl Drawing {
    /// The letter for one more section or detail: both share one row. That of a view that was taken away is not given
    /// again.
    pub fn next_letter(&self, drawings: &Drawings) -> Option<String> {
        let set = drawings.set_of(self.id).filter(|set| {
            set.permit.is_some()
                || set
                    .plans
                    .iter()
                    .any(|id| drawings.get(*id).is_some_and(|sheet| sheet.is_permit()))
        });
        let others = set
            .into_iter()
            .flat_map(|set| &set.plans)
            .filter(|id| **id != self.id)
            .filter_map(|id| drawings.get(*id))
            .flat_map(|sheet| &sheet.views)
            .filter_map(|view| view.letter.as_deref());
        let given = self.views.iter().filter_map(|view| view.letter.as_deref());
        // The two sections of a permit have these on its ground plans.
        let of_permit = (self.is_permit() || set.is_some()).then_some(["A", "B"]);
        next_letter(given.chain(others).chain(of_permit.into_iter().flatten()))
    }
}
