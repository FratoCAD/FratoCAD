//! The sheet while it is drawn: remembers where texts and lines are, so that no text lands on
//! another one.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use frato_geom::DVec2;

use crate::chain::{Chain, FIGURE};
use crate::hidden::{Span, crosses, rest, span_in, united};
use crate::logo::Logo;
use crate::sheet::{Area, Fill, Line, LineKind, NoRoom, Pen, Picture, Shade, Sheet, Text};
use crate::things::{self, ByHand, Moves, Named, OfRoom, SheetView, Thing, ThingKind};
use crate::words::Faces;

/// Room around a text that stays free of other texts.
pub(crate) const MARGIN: f64 = 0.7;
/// An edge shorter than this would only be a dot.
const SPECK: f64 = 0.12;
/// Size of the cells in which lines are looked up.
const CELL: f64 = 10.0;

/// Most lines that are looked at for one place of a text.
const MOST_LINES: usize = 500;

/// What touches one square of the sheet.
#[derive(Clone, Default)]
struct Cell {
    lines: Vec<(DVec2, DVec2, LineKind)>,
    /// Lowest and highest corner of each text.
    texts: Vec<(DVec2, DVec2)>,
}

/// Where the lines drawn so far are to be interrupted.
struct Gap {
    low: DVec2,
    high: DVec2,
    /// The text it is made for. It goes along with that one.
    thing: Option<u32>,
    /// How many lines and fillings there were. Later ones run through.
    lines: usize,
    fills: usize,
    /// Dots of signs in it go too.
    is_ring: bool,
}

/// Lowest and highest corner.
type Box2 = (DVec2, DVec2);

fn joined(a: Option<Box2>, b: Option<Box2>) -> Option<Box2> {
    match (a, b) {
        (Some(a), Some(b)) => Some((a.0.min(b.0), a.1.max(b.1))),
        (one, other) => one.or(other),
    }
}

fn is_within(at: DVec2, (low, high): Box2) -> bool {
    at.cmpge(low).all() && at.cmple(high).all()
}

pub(crate) struct Canvas<'a> {
    pub(crate) faces: &'a Faces,
    pub(crate) sheet: Sheet,
    /// The part of the sheet for views and dimensions.
    area: (DVec2, DVec2),
    /// Rows of dimension lines with their values. Other texts keep off them.
    rows: Vec<(DVec2, DVec2)>,
    /// The same without what lies beyond their ends.
    strict_rows: Vec<(DVec2, DVec2)>,
    columns: usize,
    cells: Vec<Cell>,
    #[cfg(test)]
    pub(crate) steps: std::cell::Cell<usize>,
    /// Signs that are to be seen whole, such as a lifting point. Texts keep off them while they have another place.
    rings: Vec<(DVec2, DVec2)>,
    covers_rings: bool,
    /// The view that is being drawn, and what of it.
    view: Option<u32>,
    thing: Option<u32>,
    /// The things of the parts, by view and part.
    parts: BTreeMap<(Option<u32>, u64), u32>,
    /// Where on the paper is what a thing says something of, before anything is moved by hand.
    places: BTreeMap<u32, DVec2>,
    /// Those of the fasteners, by view and joint.
    fasteners: BTreeMap<(Option<u32>, u64), u32>,
    /// Lines whose points do not all go along with the thing of the line, and with what they go: none for a point that
    /// stays.
    follows: BTreeMap<usize, Vec<Option<u32>>>,
    /// Lines that get one more point when a thing is moved: the line, the thing and the point.
    leads: Vec<(usize, u32, DVec2)>,
    /// The same as `follows` for fillings: with what they go, or that they stay.
    fill_follows: BTreeMap<usize, Option<u32>>,
    /// The lines are not interrupted before it is known where the texts end up.
    gaps: Vec<Gap>,
    /// What is drawn stays where it is when its thing is moved.
    is_held: bool,
    /// Fillings that a gap takes away.
    gone: BTreeSet<usize>,
    is_finished: bool,
}

impl<'a> Canvas<'a> {
    pub(crate) fn new(sheet: Sheet, faces: &'a Faces) -> Self {
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "paper is small and positive"
        )]
        let count = |length: f64| (length / CELL).ceil() as usize + 1;
        let columns = count(sheet.size.x);
        Self {
            faces,
            area: (DVec2::ZERO, sheet.size),
            rows: Vec::new(),
            strict_rows: Vec::new(),
            rings: Vec::new(),
            covers_rings: false,
            view: None,
            thing: None,
            parts: BTreeMap::new(),
            places: BTreeMap::new(),
            fasteners: BTreeMap::new(),
            follows: BTreeMap::new(),
            leads: Vec::new(),
            fill_follows: BTreeMap::new(),
            gaps: Vec::new(),
            is_held: false,
            gone: BTreeSet::new(),
            is_finished: false,
            columns,
            cells: vec![Cell::default(); columns * count(sheet.size.y)],
            #[cfg(test)]
            steps: std::cell::Cell::default(),
            sheet,
        }
    }

    /// What is drawn from now on belongs to this view.
    pub(crate) fn draw_view(&mut self, view: Option<u32>) {
        self.view = view;
        self.thing = view;
    }

    /// What is drawn from now on belongs to this thing, or else to the view.
    pub(crate) fn draw_as(&mut self, thing: Option<u32>) {
        self.thing = thing.or(self.view);
    }

    pub(crate) fn drawn_as(&self) -> Option<u32> {
        self.thing
    }

    /// A new thing within another one, whose key it continues.
    pub(crate) fn add_in(
        &mut self,
        within: Option<u32>,
        kind: ThingKind,
        moves: Moves,
        name: Named,
    ) -> Option<u32> {
        let index = u32::try_from(self.sheet.things.len()).ok()?;
        let own = within.and_then(|within| self.sheet.things.get(usize::try_from(within).ok()?));
        let whole = |key: String| match own {
            Some(own) => format!("{}/{key}", own.key),
            None => key,
        };
        // Whoever takes the label of many fasteners means all of them.
        let most = match kind {
            ThingKind::Fastening => usize::MAX,
            _ => things::MOST_ALSO,
        };
        let also = name.also.into_iter().take(most).map(whole);
        let thing = Thing {
            also: also.collect(),
            key: whole(name.key),
            kind,
            moves,
            within,
            parts: name.parts,
            text: String::new(),
            room: None,
            low: DVec2::ZERO,
            high: DVec2::ZERO,
            change: None,
            moved: DVec2::ZERO,
            is_hidden: false,
            points: Vec::new(),
            is_row: kind == ThingKind::Fastening,
        };
        self.sheet.things.push(thing);
        if let Some(place) = within.and_then(|within| self.places.get(&within)) {
            self.places.insert(index, *place);
        }
        Some(index)
    }

    /// Where on the paper is what the thing being drawn says something of. Only that tells it from others with its name,
    /// see [`things::tell_twins_apart`]. What is within it is there too, unless that says something else.
    pub(crate) fn belongs_to(&mut self, place: DVec2) {
        self.places.extend(self.thing.map(|own| (own, place)));
    }

    /// The same for a thing within it.
    pub(crate) fn put(&mut self, thing: Option<u32>, place: DVec2) {
        self.places.extend(thing.map(|own| (own, place)));
    }

    /// Where the things belong to in mm of their view, whatever its scale is and wherever it stands. A thing that nobody
    /// gave a place is where it stands on the paper.
    fn places_in_views(&self) -> Vec<DVec2> {
        let mut views = self.sheet.views.iter();
        let mut own_views: Vec<Option<&SheetView>> = Vec::with_capacity(self.sheet.things.len());
        let places = (0..).zip(&self.sheet.things).map(|(index, thing)| {
            let within = thing.within.and_then(|own| usize::try_from(own).ok());
            let view = match thing.kind {
                ThingKind::View => views.next(),
                _ => within.and_then(|own| own_views.get(own).copied().flatten()),
            };
            own_views.push(view);
            let place = self.places.get(&index).copied().unwrap_or(thing.low);
            view.map_or(place, |view| view.from_paper(place))
        });
        places.collect()
    }

    /// The same for something that somebody put into the view. Its key has only its number.
    pub(crate) fn begin_own(
        &mut self,
        id: u64,
        kind: ThingKind,
        moves: Moves,
        parts: &[u64],
    ) -> Option<u32> {
        let name = Named {
            parts: parts.to_vec(),
            ..Named::default()
        };
        let own = self.begin(kind, moves, name);
        if let Some(thing) = self.thing_mut(own) {
            thing.key = format!("own/{id}");
        }
        own
    }

    /// The places that a thing measures.
    pub(crate) fn measured(&mut self, own: Option<u32>, points: Vec<DVec2>) {
        if let Some(thing) = self.thing_mut(own) {
            thing.points = points;
        }
    }

    /// The room that the thing being drawn belongs to.
    pub(crate) fn in_room(&mut self, room: Option<&OfRoom>) {
        if let Some(thing) = self.thing_mut(self.thing) {
            thing.room = room.cloned();
        }
    }

    fn thing_mut(&mut self, own: Option<u32>) -> Option<&mut Thing> {
        let index = usize::try_from(own?).ok()?;
        self.sheet.things.get_mut(index)
    }

    /// A new thing of the view, to which everything belongs from now on.
    pub(crate) fn begin(&mut self, kind: ThingKind, moves: Moves, name: Named) -> Option<u32> {
        let thing = self.add_in(self.view, kind, moves, name);
        self.draw_as(thing);
        thing
    }

    /// A new view of a part, to which everything belongs from now on.
    pub(crate) fn begin_view(&mut self, view: SheetView) -> Option<u32> {
        let name = Named::plain(&view.key);
        let thing = self.add_in(None, ThingKind::View, Moves::Not, name);
        self.sheet.views.push(view);
        self.draw_view(thing);
        thing
    }

    /// The same for one that stands for a row of equal ones, with all their keys.
    pub(crate) fn begin_row(&mut self, kind: ThingKind, moves: Moves, mut name: Named) {
        let also = std::mem::take(&mut name.also);
        let view = self.thing_mut(self.view).map(|view| view.key.clone());
        let row = self.begin(kind, moves, name);
        if let Some(row) = self.thing_mut(row) {
            let whole = |key: String| match &view {
                Some(view) => format!("{view}/{key}"),
                None => key,
            };
            row.also = also.into_iter().map(whole).collect();
            row.is_row = true;
        }
    }

    /// What is drawn from now on are edges and faces of a part.
    pub(crate) fn draw_part(&mut self, id: u64) {
        let known = self.parts.get(&(self.view, id)).copied();
        let thing = known.or_else(|| {
            let mut name = Named::part(id);
            name.key = format!("part/{}", name.key);
            self.add_in(self.view, ThingKind::Part, Moves::Not, name)
        });
        if let Some(thing) = thing {
            self.parts.insert((self.view, id), thing);
        }
        self.draw_as(thing);
    }

    /// What is drawn from now on belongs to the fasteners of a joint, which joins these parts.
    pub(crate) fn draw_fastener(&mut self, joint: u64, joins: &[u64]) {
        let known = self.fasteners.get(&(self.view, joint)).copied();
        let thing = known.or_else(|| {
            let mut name = Named::plain(&format!("fastener/j{joint}"));
            name.parts = joins.to_vec();
            self.add_in(self.view, ThingKind::Fastener, Moves::Not, name)
        });
        if let Some(thing) = thing {
            self.fasteners.insert((self.view, joint), thing);
        }
        self.draw_as(thing);
    }

    /// The thing that is being drawn is left out. It is there to be found.
    pub(crate) fn leave_out_thing(&mut self) {
        let own = self.thing.and_then(|own| usize::try_from(own).ok());
        if let Some(thing) = own.and_then(|own| self.sheet.things.get_mut(own)) {
            thing.is_hidden = true;
        }
    }

    /// Texts that look for a place stay inside this part of the sheet from now on.
    pub(crate) fn keep_inside(&mut self, low: DVec2, high: DVec2) {
        self.area = (low, high);
    }

    /// The part of the sheet in which they stay now.
    pub(crate) fn area(&self) -> (DVec2, DVec2) {
        self.area
    }

    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "`as` saturates at zero"
    )]
    fn cells_between(&self, low: DVec2, high: DVec2) -> impl Iterator<Item = usize> + use<> {
        let index = |value: f64| (value / CELL) as usize;
        let columns = self.columns;
        let (left, right) = (index(low.x), index(high.x).min(columns.saturating_sub(1)));
        let rows = self.cells.len() / columns.max(1);
        (index(low.y)..=index(high.y).min(rows.saturating_sub(1)))
            .flat_map(move |row| (left..=right).map(move |column| row * columns + column))
    }

    /// Those of the cells around a line that it runs through.
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss,
        reason = "`as` saturates at zero, and there are a few hundred cells"
    )]
    fn cells_along(&self, a: DVec2, b: DVec2) -> impl Iterator<Item = usize> + use<> {
        // What is crossed right on the edge of a cell may stand in the next one.
        const EDGE: f64 = 1e-6;
        let index = |value: f64| (value / CELL) as usize;
        let columns = self.columns;
        let last = columns.saturating_sub(1);
        let (low, high) = (a.min(b), a.max(b));
        let (left, right) = (index(low.x), index(high.x).min(last));
        let rows = (self.cells.len() / columns.max(1)).saturating_sub(1);
        let (first, top) = (index(low.y), index(high.y).min(rows));
        let way = b - a;
        // Where the line is at the lower edge of a row. The outer rows hold what lies beside the paper too.
        let at = move |row: usize, by: f64| {
            let share = (row as f64 * CELL + by - a.y) / way.y;
            a.x + way.x * share.clamp(0.0, 1.0)
        };
        let is_level = way.y.abs() < EDGE;
        let ends = if way.y < 0.0 { (b.x, a.x) } else { (a.x, b.x) };
        (first..=top).flat_map(move |row| {
            let from = if row == first { ends.0 } else { at(row, -EDGE) };
            let to = if row == top {
                ends.1
            } else {
                at(row + 1, EDGE)
            };
            let (from, to) = if is_level {
                (left, right)
            } else {
                let start = index(from.min(to) - EDGE).max(left);
                (start.min(last), index(from.max(to) + EDGE).min(right))
            };
            (from..=to).map(move |column| row * columns + column)
        })
    }

    /// What is in these cells, one after the other. A test counts what was looked at.
    fn look(&self, cells: impl Iterator<Item = usize>) -> impl Iterator<Item = &Cell> {
        let found = cells.filter_map(|cell| self.cells.get(cell));
        #[cfg(test)]
        let found = found.inspect(|cell| {
            let steps = self.steps.get() + 1 + cell.lines.len() + cell.texts.len();
            self.steps.set(steps);
        });
        found
    }

    pub(crate) fn line(&mut self, kind: LineKind, points: Vec<DVec2>) {
        self.stroke(kind, None, points);
    }

    /// A line with a pen of its own.
    pub(crate) fn stroke(&mut self, kind: LineKind, pen: Option<Pen>, points: Vec<DVec2>) {
        let is_edge = is_edge(kind) || matches!(kind, LineKind::Hidden | LineKind::Above);
        if points.len() < 2 || is_edge && length(&points) < SPECK {
            return;
        }
        for (a, b) in points.iter().zip(points.iter().skip(1)) {
            for cell in self.cells_between(a.min(*b), a.max(*b)) {
                if let Some(cell) = self.cells.get_mut(cell) {
                    cell.lines.push((*a, *b, kind));
                }
            }
        }
        if self.is_held {
            let stays = vec![None; points.len()];
            self.follows.insert(self.sheet.lines.len(), stays);
        }
        self.sheet.lines.push(Line {
            kind,
            pen,
            points,
            thing: self.thing,
        });
    }

    /// Whether what is drawn from now on stays where it is when its thing is moved, such as the arc of an angle whose
    /// value is.
    pub(crate) fn hold(&mut self, is_held: bool) {
        self.is_held = is_held;
    }

    /// A line whose first points go along with other things than the rest, or with none.
    pub(crate) fn line_from(&mut self, kind: LineKind, points: Vec<DVec2>, first: &[Option<u32>]) {
        let index = self.sheet.lines.len();
        let mut follows = first.to_vec();
        follows.resize(points.len(), self.thing);
        self.line(kind, points);
        if self.sheet.lines.len() > index {
            self.follows.insert(index, follows);
        }
    }

    /// A grey face under everything else.
    pub(crate) fn shade(&mut self, outlines: Vec<Vec<DVec2>>, pieces: Vec<[DVec2; 4]>, grey: f64) {
        self.sheet.shades.push(Shade {
            outlines,
            pieces,
            grey,
            thing: self.thing,
        });
    }

    /// A picture that somebody put on the plan.
    pub(crate) fn own_picture(&mut self, at: DVec2, size: DVec2, logo: &Arc<Logo>) {
        self.sheet.pictures.push(Picture {
            at,
            size,
            logo: Arc::clone(logo),
            name: Vec::new(),
            thing: self.thing,
        });
    }

    /// A black face without a hollow, with three or four corners.
    pub(crate) fn fill(&mut self, points: Vec<DVec2>) {
        let thing = self.thing;
        if self.is_held {
            self.fill_follows.insert(self.sheet.fills.len(), None);
        }
        self.sheet.fills.push(Fill { points, thing });
    }

    /// Fills pieces of a cut face.
    pub(crate) fn areas(&mut self, areas: impl IntoIterator<Item = [DVec2; 4]>) {
        let thing = self.thing;
        let areas = areas.into_iter().map(|corners| Area { corners, thing });
        self.sheet.areas.extend(areas);
    }

    /// The slanted stroke that ends a dimension.
    pub(crate) fn tick(&mut self, at: DVec2) {
        let along = DVec2::splat(0.75);
        let across = DVec2::new(-0.13, 0.13);
        self.fill(vec![
            at - along - across,
            at + along - across,
            at + along + across,
            at - along + across,
        ]);
    }

    /// The end of a line on the thing it points to.
    pub(crate) fn dot(&mut self, at: DVec2) {
        let corners = [DVec2::X, DVec2::Y, DVec2::NEG_X, DVec2::NEG_Y];
        let corners = corners.map(|corner| at + corner * 0.5);
        self.fill(corners.to_vec());
    }

    /// A circle that is filled, in pieces with four corners.
    pub(crate) fn disc(&mut self, middle: DVec2, radius: f64) {
        let at = |step: i32| {
            let angle = std::f64::consts::PI * f64::from(step) / 8.0;
            middle + DVec2::from_angle(angle) * radius
        };
        for step in 0..8 {
            self.fill(vec![at(step), at(step + 1), at(-step - 1), at(-step)]);
        }
    }

    /// A line from a place to a text. When the text is moved, the place stays or goes along with another thing.
    pub(crate) fn lead(&mut self, tip: DVec2, end: DVec2, place: Option<u32>) {
        self.line_from(LineKind::Dimension, vec![tip, end], &[place]);
        self.fill_follows.insert(self.sheet.fills.len(), place);
        self.dot(tip);
    }

    pub(crate) fn arrow(&mut self, tip: DVec2, direction: DVec2) {
        let back = tip - direction * 1.8;
        let side = direction.perp() * 0.3;
        self.fill(vec![tip, back + side, back - side]);
    }

    /// Keeps a place free of texts and of the lines that lead to them, as far as they have another one.
    pub(crate) fn keep_ring(&mut self, low: DVec2, high: DVec2) {
        self.rings.push((low, high));
    }

    /// Whether texts may stand on the rings from now on. Returns what was before.
    pub(crate) fn cover_rings(&mut self, is_allowed: bool) -> bool {
        std::mem::replace(&mut self.covers_rings, is_allowed)
    }

    /// What `find` finds beside the rings, or else on one of them.
    pub(crate) fn beside_rings<T>(&mut self, find: impl Fn(&Self) -> Option<T>) -> Option<T> {
        find(self).or_else(|| {
            let before = self.cover_rings(true);
            let found = (!before && !self.rings.is_empty()).then(|| find(self));
            self.cover_rings(before);
            found.flatten()
        })
    }

    fn is_on_ring(&self, low: DVec2, high: DVec2) -> bool {
        let mut rings = self.rings.iter();
        rings.any(|(a, b)| low.cmplt(*b).all() && a.cmplt(high).all())
    }

    /// The rings are drawn: those that stand under a text give way to it.
    pub(crate) fn clear_texts_on_rings(&mut self) {
        let texts = self.sheet.texts.iter();
        let texts = texts.map(|text| (text.bounds(), text.thing));
        let texts: Vec<_> = texts
            .filter(|((low, high), _)| self.is_on_ring(*low, *high))
            .collect();
        let before = self.thing;
        for ((low, high), thing) in texts {
            self.thing = thing;
            self.clear_ring(low, high);
        }
        self.thing = before;
    }

    /// A light ground for a text that stands on a ring.
    fn clear_ring(&mut self, low: DVec2, high: DVec2) {
        self.leave_out(low - 0.4, high + 0.4, true);
    }

    /// The fillings of rings that lie in a gap: the dot in the middle of one. Strokes and arrows of dimensions stay.
    fn dots_in(&self, gap: &Gap) -> Vec<usize> {
        let fills = self.sheet.fills.iter().take(gap.fills).enumerate();
        let found = fills.filter(|(_, fill)| {
            let mut points = fill.points.iter();
            points.any(|at| is_within(*at, (gap.low, gap.high)))
                && self.rings.iter().any(|ring| {
                    let mut points = fill.points.iter();
                    points.all(|at| is_within(*at, *ring))
                })
        });
        found.map(|(index, _)| index).collect()
    }

    pub(crate) fn text(&mut self, at: DVec2, upright: bool, height: f64, bold: bool, text: &str) {
        if text.is_empty() {
            return;
        }
        let text = Text {
            at,
            upright,
            height,
            width: self.faces.width(text, height, bold),
            bold,
            content: text.to_owned(),
            thing: self.thing,
        };
        let (low, high) = text.bounds();
        if self.is_on_ring(low, high) {
            self.clear_ring(low, high);
        }
        self.note_text(low, high);
        self.sheet.texts.push(text);
    }

    /// A logo with its lower left corner at `at`, and the name that stands for it where there are no pictures.
    pub(crate) fn picture(&mut self, at: DVec2, size: DVec2, logo: &Arc<Logo>, name: Vec<Text>) {
        self.sheet.pictures.push(Picture {
            at,
            size,
            logo: Arc::clone(logo),
            name,
            thing: None,
        });
    }

    pub(crate) fn text_middle(&mut self, middle: DVec2, upright: bool, text: &str) {
        let half = DVec2::new(self.faces.width(text, FIGURE, false), FIGURE) / 2.0;
        let at = if upright {
            middle + DVec2::new(half.y, -half.x)
        } else {
            middle - half
        };
        self.text(at, upright, FIGURE, false, text);
    }

    /// How badly a text would sit here: the number of lines that run through it, edges of the part
    /// counting more, or `None` if it would touch another text or leave the area.
    pub(crate) fn cost(&self, middle: DVec2, half: DVec2) -> Option<f64> {
        let (low, high) = (middle - half - MARGIN, middle + half + MARGIN);
        if !self.is_free(low, high) {
            return None;
        }
        let crossings = self
            .cells_between(low, high)
            .filter_map(|cell| self.cells.get(cell))
            .flat_map(|cell| &cell.lines)
            .take(MOST_LINES)
            .filter(|(a, b, _)| crosses(*a, *b, low, high))
            .map(|(_, _, kind)| if is_edge(*kind) { 4.0 } else { 1.5 })
            .sum();
        Some(crossings)
    }

    /// Whether a box lies in the area and touches no text.
    pub(crate) fn is_free(&self, low: DVec2, high: DVec2) -> bool {
        let touches = |(a, b): &(DVec2, DVec2)| low.cmplt(*b).all() && a.cmplt(high).all();
        low.cmpge(self.area.0).all()
            && high.cmple(self.area.1).all()
            && (self.covers_rings || !self.is_on_ring(low, high))
            && !self
                .look(self.cells_between(low, high))
                .any(|cell| cell.texts.iter().any(touches))
    }

    /// Keeps a row of dimensions for its own values.
    pub(crate) fn reserve(&mut self, a: DVec2, b: DVec2) {
        self.rows.push((a.min(b), a.max(b)));
    }

    /// Keeps the part of a row between its ends, where no other text may stand even if it has no other place.
    pub(crate) fn reserve_strictly(&mut self, a: DVec2, b: DVec2) {
        self.strict_rows.push((a.min(b), a.max(b)));
    }

    /// Whether a box reaches into a row of dimensions between its ends.
    pub(crate) fn is_between_ends(&self, low: DVec2, high: DVec2) -> bool {
        let touches = |(a, b): &(DVec2, DVec2)| low.cmplt(*b).all() && a.cmplt(high).all();
        self.strict_rows.iter().any(touches)
    }

    /// Whether a box reaches into a row of dimensions or stands beyond its end.
    pub(crate) fn is_in_row(&self, low: DVec2, high: DVec2) -> bool {
        let touches = |(a, b): &(DVec2, DVec2)| low.cmplt(*b).all() && a.cmplt(high).all();
        self.rows.iter().any(touches)
    }

    /// Whether a line runs through a row of dimensions.
    pub(crate) fn is_over_row(&self, a: DVec2, b: DVec2) -> bool {
        let mut rows = self.rows.iter();
        rows.any(|(low, high)| crosses(a, b, *low, *high))
    }

    /// How many lines a line crosses.
    pub(crate) fn crossings(&self, a: DVec2, b: DVec2) -> usize {
        self.crossings_with(a, b, MOST_LINES, &mut Vec::new())
    }

    /// The same if it is enough to know of `most`. In `met` stand lines that one beside this one crossed, which are asked
    /// first, and afterwards those that this one crosses.
    pub(crate) fn crossings_with(
        &self,
        a: DVec2,
        b: DVec2,
        most: usize,
        met: &mut Vec<(DVec2, DVec2)>,
    ) -> usize {
        let most = most.min(MOST_LINES);
        met.retain(|line| cross(*line, (a, b)));
        if met.len() >= most {
            return most;
        }
        let lines = self.look(self.cells_along(a, b));
        for (from, to, _) in lines.flat_map(|cell| &cell.lines) {
            if cross((*from, *to), (a, b)) && !met.contains(&(*from, *to)) {
                met.push((*from, *to));
                if met.len() >= most {
                    break;
                }
            }
        }
        met.len()
    }

    /// Whether another line lies on this one or close beside it for more than a millimetre.
    pub(crate) fn runs_along(&self, a: DVec2, b: DVec2) -> bool {
        const BESIDE: f64 = 1.5;
        let along = (b - a).normalize_or_zero();
        let length = a.distance(b);
        let is_beside = |at: DVec2| along.perp_dot(at - a).abs() < BESIDE;
        self.cells_between(a.min(b) - BESIDE, a.max(b) + BESIDE)
            .filter_map(|cell| self.cells.get(cell))
            .flat_map(|cell| &cell.lines)
            .any(|(from, to, _)| {
                let [from_at, to_at] = [*from, *to].map(|at| along.dot(at - a));
                let shared = from_at.max(to_at).min(length) - from_at.min(to_at).max(0.0);
                is_beside(*from) && is_beside(*to) && shared > 1.0
            })
    }

    /// Whether any line runs through a box.
    pub(crate) fn is_crossed(&self, low: DVec2, high: DVec2) -> bool {
        self.look(self.cells_between(low, high)).any(|cell| {
            let mut lines = cell.lines.iter();
            lines.any(|(a, b, _)| crosses(*a, *b, low, high))
        })
    }

    /// Whether nothing but dimension lines runs through a box, which may be interrupted there.
    pub(crate) fn is_clearable(&self, low: DVec2, high: DVec2) -> bool {
        let is_dimension = |cell: &Cell| {
            let mut lines = cell.lines.iter();
            lines.all(|(a, b, kind)| *kind == LineKind::Dimension || !crosses(*a, *b, low, high))
        };
        let is_inside = |at: &DVec2| at.cmpgt(low).all() && at.cmplt(high).all();
        self.cells_between(low, high)
            .filter_map(|cell| self.cells.get(cell))
            .all(is_dimension)
            && !(self.sheet.fills.iter().enumerate())
                .filter(|(index, _)| !self.gone.contains(index))
                .flat_map(|(_, fill)| &fill.points)
                .any(is_inside)
    }

    /// Whether a line runs through a text or a ring.
    pub(crate) fn hits_text(&self, a: DVec2, b: DVec2) -> bool {
        self.text_on(a, b).is_some()
    }

    /// A text or a ring that a line runs through.
    pub(crate) fn text_on(&self, a: DVec2, b: DVec2) -> Option<(DVec2, DVec2)> {
        let is_hit = |(low, high): &&(DVec2, DVec2)| crosses(a, b, *low, *high);
        let mut rings = self.rings.iter().filter(|_| !self.covers_rings);
        let ring = rings.find(is_hit);
        let text = || {
            let mut cells = self.look(self.cells_along(a, b));
            cells.find_map(|cell| cell.texts.iter().find(is_hit))
        };
        ring.or_else(text).copied()
    }

    /// The parts of a line that run beside all texts and rings.
    pub(crate) fn beside_texts(&self, line: &[DVec2]) -> Vec<Vec<DVec2>> {
        stretches(line, |a, b| {
            let near = self
                .cells_between(a.min(b), a.max(b))
                .filter_map(|cell| self.cells.get(cell));
            let covered = near
                .flat_map(|cell| &cell.texts)
                .chain(&self.rings)
                .filter_map(|(low, high)| span_in(a, b, *low - 0.5, *high + 0.5))
                .collect();
            rest(&united(covered, 0.0))
        })
    }

    /// Interrupts the lines drawn so far where they run through a box, so that a text in it can be read.
    pub(crate) fn clear(&mut self, low: DVec2, high: DVec2) {
        self.leave_out(low, high, false);
    }

    fn leave_out(&mut self, low: DVec2, high: DVec2, is_ring: bool) {
        let gap = Gap {
            low,
            high,
            thing: self.thing,
            lines: self.sheet.lines.len(),
            fills: self.sheet.fills.len(),
            is_ring,
        };
        if is_ring {
            self.gone.extend(self.dots_in(&gap));
        }
        self.gaps.push(gap);
        if self.is_finished {
            self.interrupt();
        }
    }

    /// Interrupts the lines at all gaps.
    fn interrupt(&mut self) {
        let gaps = std::mem::take(&mut self.gaps);
        let mut gone = BTreeSet::new();
        for gap in gaps.iter().filter(|gap| gap.is_ring) {
            gone.extend(self.dots_in(gap));
        }
        self.gone.clear();
        let lines = std::mem::take(&mut self.sheet.lines).into_iter();
        let left = lines.enumerate().flat_map(|(index, line)| {
            let mut pieces = vec![line];
            // A gap that was made before the line was drawn is not for it.
            for gap in gaps.iter().filter(|gap| gap.lines > index) {
                pieces = pieces
                    .into_iter()
                    .flat_map(|line| cleared(line, gap.low, gap.high))
                    .collect();
            }
            pieces
        });
        self.sheet.lines = left.collect();
        let mut index = 0;
        self.sheet.fills.retain(|_| {
            index += 1;
            !gone.contains(&(index - 1))
        });
    }

    /// All things are there and have found their places: now they are changed by hand, and then the lines under the
    /// texts are interrupted. What is drawn later goes around the texts where they are now. A move is in millimetres of
    /// the paper, of which one is `zoom` on this canvas.
    pub(crate) fn finish(&mut self, changes: &[ByHand], zoom: f64) {
        let boxes = self.boxes(0);
        for (thing, own) in self.sheet.things.iter_mut().zip(&boxes) {
            if let Some((low, high)) = own {
                (thing.low, thing.high) = (*low, *high);
            }
        }
        let places = self.places_in_views();
        things::tell_twins_apart(&mut self.sheet.things, &places);
        for text in &self.sheet.texts {
            let thing = text.thing.and_then(|own| usize::try_from(own).ok());
            if let Some(thing) = thing.and_then(|own| self.sheet.things.get_mut(own))
                && thing.text.is_empty()
            {
                thing.text.clone_from(&text.content);
            }
        }
        let found = things::find(&self.sheet.things, changes);
        let mut is_changed = false;
        for (at, (change, own)) in changes.iter().zip(found).enumerate() {
            if own.is_empty() {
                self.sheet.asleep.push(at);
            }
            for own in own {
                let Some(thing) = self.sheet.things.get_mut(own) else {
                    continue;
                };
                thing.change.get_or_insert(at);
                // Where two labels became one, the first move counts, and it is hidden if one of them was.
                if thing.moved == DVec2::ZERO {
                    thing.moved = thing.moves.along(change.by * zoom);
                }
                thing.is_hidden |= change.is_hidden && thing.kind.can_hide();
                is_changed |= thing.is_hidden || thing.moved != DVec2::ZERO;
            }
        }
        if is_changed {
            self.change();
        }
        self.interrupt();
        self.is_finished = true;
        self.close(0);
    }

    /// Moves and hides what was changed.
    fn change(&mut self) {
        // What a thing is within comes before it.
        let mut states: Vec<(DVec2, bool)> = Vec::with_capacity(self.sheet.things.len());
        for thing in &mut self.sheet.things {
            let within = thing.within.and_then(|own| usize::try_from(own).ok());
            let (by, is_hidden) = within
                .and_then(|own| states.get(own).copied())
                .unwrap_or_default();
            let by = by + thing.moved;
            thing.is_hidden |= is_hidden;
            thing.low += by;
            thing.high += by;
            thing.points.iter_mut().for_each(|point| *point += by);
            states.push((by, thing.is_hidden));
        }
        let state = |thing: Option<u32>| {
            let index = thing.and_then(|own| usize::try_from(own).ok());
            let state = index.and_then(|own| states.get(own).copied());
            state.unwrap_or_default()
        };
        // Hidden lines keep their place in the list until the gaps are made, which count them.
        for (index, line) in self.sheet.lines.iter_mut().enumerate() {
            let (by, is_hidden) = state(line.thing);
            if is_hidden {
                line.points.clear();
            } else if let Some(follows) = self.follows.get(&index) {
                for (point, own) in line.points.iter_mut().zip(follows) {
                    *point += state(*own).0;
                }
            } else if by != DVec2::ZERO {
                line.points.iter_mut().for_each(|point| *point += by);
            }
        }
        // A value that was pulled away from its tick is led back to it.
        for (index, thing, foot) in &self.leads {
            let own = usize::try_from(*thing).ok();
            let own = own.and_then(|own| self.sheet.things.get(own));
            let is_pulled = own.is_some_and(|own| own.moved != DVec2::ZERO);
            let (by, is_hidden) = state(Some(*thing));
            let line = self.sheet.lines.get_mut(*index);
            if let Some(line) = line.filter(|_| is_pulled && !is_hidden) {
                line.points.push(*foot + by);
            }
        }
        for (index, fill) in self.sheet.fills.iter_mut().enumerate() {
            let is_hidden = state(fill.thing).1;
            let follows = self.fill_follows.get(&index);
            let by = state(follows.copied().unwrap_or(fill.thing)).0;
            if is_hidden {
                fill.points.clear();
            } else if by != DVec2::ZERO {
                fill.points.iter_mut().for_each(|point| *point += by);
            }
        }
        self.sheet.shades.retain_mut(|shade| {
            let (by, is_hidden) = state(shade.thing);
            let outlines = shade.outlines.iter_mut().flatten();
            let pieces = shade.pieces.iter_mut().flatten();
            outlines.chain(pieces).for_each(|point| *point += by);
            !is_hidden
        });
        self.sheet.pictures.retain_mut(|picture| {
            let (by, is_hidden) = state(picture.thing);
            picture.at += by;
            !is_hidden
        });
        self.sheet.texts.retain_mut(|text| {
            let (by, is_hidden) = state(text.thing);
            text.at += by;
            !is_hidden
        });
        self.gaps.retain_mut(|gap| {
            let (by, is_hidden) = state(gap.thing);
            gap.low += by;
            gap.high += by;
            !is_hidden
        });
        for cell in &mut self.cells {
            cell.texts.clear();
        }
        let texts: Vec<Box2> = self.sheet.texts.iter().map(Text::bounds).collect();
        for (low, high) in texts {
            self.note_text(low, high);
        }
    }

    fn note_text(&mut self, low: DVec2, high: DVec2) {
        for cell in self.cells_between(low, high) {
            if let Some(cell) = self.cells.get_mut(cell) {
                cell.texts.push((low, high));
            }
        }
    }

    /// Where the things from the one at `first` on are, without what they are within.
    fn boxes(&self, first: usize) -> Vec<Option<Box2>> {
        let count = self.sheet.things.len().saturating_sub(first);
        let mut texts: Vec<Option<Box2>> = vec![None; count];
        let mut rest = texts.clone();
        let add = |boxes: &mut Vec<Option<Box2>>, thing: Option<u32>, own: Box2| {
            let index = thing.and_then(|own| usize::try_from(own).ok()?.checked_sub(first));
            if let Some(all) = index.and_then(|index| boxes.get_mut(index)) {
                *all = joined(*all, Some(own));
            }
        };
        let around = |points: &[DVec2]| {
            let ends = points.iter().map(|at| (*at, *at));
            ends.reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))
        };
        for text in &self.sheet.texts {
            add(&mut texts, text.thing, text.bounds());
        }
        let lines = self.sheet.lines.iter();
        let lines = lines.map(|line| (line.thing, line.points.as_slice()));
        let fills = self.sheet.fills.iter();
        let fills = fills.map(|fill| (fill.thing, fill.points.as_slice()));
        for (thing, points) in lines.chain(fills) {
            if let Some(own) = around(points) {
                add(&mut rest, thing, own);
            }
        }
        for shade in &self.sheet.shades {
            for own in shade.outlines.iter().filter_map(|line| around(line)) {
                add(&mut rest, shade.thing, own);
            }
        }
        for picture in &self.sheet.pictures {
            let own = (picture.at, picture.at + picture.size);
            add(&mut rest, picture.thing, own);
        }
        // A text is what one points at. The line to it would only make its box large.
        texts.into_iter().zip(rest).map(|(a, b)| a.or(b)).collect()
    }

    /// Ends the drawing: hidden lines go, and every thing spans what is within it. Those before `first` are done.
    pub(crate) fn close(&mut self, first: usize) {
        self.sheet.lines.retain(|line| !line.points.is_empty());
        self.sheet.fills.retain(|fill| !fill.points.is_empty());
        let boxes = self.boxes(first);
        if first > 0 {
            for (thing, own) in self.sheet.things.iter_mut().skip(first).zip(boxes) {
                (thing.low, thing.high) = own.unwrap_or_default();
            }
            return;
        }
        let mut whole: Vec<Option<Box2>> = Vec::with_capacity(boxes.len());
        for (thing, own) in self.sheet.things.iter().zip(boxes) {
            let is_there = own.is_some() || thing.low != thing.high;
            whole.push(is_there.then_some((thing.low, thing.high)));
        }
        for index in (0..whole.len()).rev() {
            let Some(thing) = self.sheet.things.get(index) else {
                continue;
            };
            let own = whole.get(index).copied().flatten();
            let within = thing.within.and_then(|own| usize::try_from(own).ok());
            let Some(within) = within.filter(|within| *within < index) else {
                continue;
            };
            let is_hidden = self
                .sheet
                .things
                .get(within)
                .is_some_and(|own| own.is_hidden);
            if thing.is_hidden && !is_hidden {
                continue;
            }
            if let Some(all) = whole.get_mut(within) {
                *all = joined(*all, own);
            }
        }
        for (thing, own) in self.sheet.things.iter_mut().zip(whole) {
            (thing.low, thing.high) = own.unwrap_or_default();
        }
    }

    /// The cost of a whole chain, or `None` if one of its texts finds no room.
    pub(crate) fn chain_cost(&self, chain: &Chain, base: f64) -> Option<f64> {
        chain
            .boxes(base)
            .map(|(middle, half)| self.cost(middle, half))
            .sum()
    }

    /// Draws a chain. On a plan it is the thing that is being drawn, and its values are things within it.
    pub(crate) fn chain(&mut self, chain: &Chain, base: f64) {
        let drawn = chain.draw(base);
        let own = self.thing;
        let is_plan = self.view.is_some();
        let whole = own.and_then(|own| self.places.get(&own));
        let whole = whole.copied().unwrap_or_default();
        let mut add = |kind, (name, along): (&Named, f64)| {
            let name = is_plan.then(|| name.clone());
            let own = name.and_then(|name| self.add_in(own, kind, Moves::Freely, name));
            self.put(own, chain.along(whole, along));
            own
        };
        let names = chain.names();
        let values: Vec<Option<u32>> = names.map(|name| add(ThingKind::Value, name)).collect();
        let names = chain.span_names();
        let spans: Vec<Option<u32>> = names.map(|name| add(ThingKind::Length, name)).collect();
        let value = |at: usize| values.get(at).copied().flatten().or(own);
        for (at, foot) in drawn.feet {
            let line = self.sheet.lines.len() + at;
            let thing = values.get(at).copied().flatten();
            self.leads.extend(thing.map(|thing| (line, thing, foot)));
        }
        // The main line comes last. The others begin at the part, meet it and end at their value.
        for (at, line) in drawn.lines.into_iter().enumerate() {
            self.thing = value(at);
            if at < values.len() {
                self.line_from(LineKind::Dimension, line, &[None, own]);
            } else {
                self.line(LineKind::Dimension, line);
            }
        }
        for (at, tick) in drawn.ticks {
            self.thing = value(at);
            // It stays on the line of the chain when the value is moved.
            self.fill_follows.insert(self.sheet.fills.len(), own);
            self.tick(tick);
        }
        self.thing = own;
        if let Some(origin) = drawn.origin {
            self.line(LineKind::Dimension, circle(origin, 0.6));
        }
        let things = values.iter().chain(&spans);
        for ((middle, upright, text), thing) in drawn.texts.into_iter().zip(things) {
            self.thing = thing.or(own);
            self.text_middle(middle, upright, &text);
        }
        self.thing = own;
        self.sheet.omitted += chain.omitted;
        let values = chain.without_room.iter().cloned();
        self.sheet.without_room.extend(values.map(NoRoom::Value));
    }
}

/// What a box leaves of a line.
fn cleared(line: Line, low: DVec2, high: DVec2) -> Vec<Line> {
    let mut pieces = line.points.iter().zip(line.points.iter().skip(1));
    if !pieces.any(|(a, b)| crosses(*a, *b, low, high)) {
        return vec![line];
    }
    let left = stretches(&line.points, |a, b| {
        let covered = span_in(a, b, low, high);
        rest(&covered.into_iter().collect::<Vec<_>>())
    });
    let (kind, pen, thing) = (line.kind, line.pen, line.thing);
    let left = left.into_iter().map(|points| Line {
        kind,
        pen,
        points,
        thing,
    });
    left.collect()
}

pub(crate) fn length(line: &[DVec2]) -> f64 {
    let pieces = line.iter().zip(line.iter().skip(1));
    pieces.map(|(a, b)| a.distance(*b)).sum()
}

/// What is left of a line when of each piece only some shares stay.
pub(crate) fn stretches(
    line: &[DVec2],
    left: impl Fn(DVec2, DVec2) -> Vec<Span>,
) -> Vec<Vec<DVec2>> {
    let mut out: Vec<Vec<DVec2>> = Vec::new();
    for (a, b) in line.iter().zip(line.iter().skip(1)) {
        for (from, to) in left(*a, *b) {
            let (start, end) = (a.lerp(*b, from), a.lerp(*b, to));
            match out.last_mut() {
                Some(last) if last.last().is_some_and(|at| at.distance(start) < 1e-6) => {
                    last.push(end);
                }
                _ => out.push(vec![start, end]),
            }
        }
    }
    out
}

/// Whether two lines cross, not only touch.
pub(crate) fn cross((from, to): (DVec2, DVec2), (a, b): (DVec2, DVec2)) -> bool {
    let side = |p: DVec2, q: DVec2, at: DVec2| (q - p).perp_dot(at - p);
    side(a, b, from) * side(a, b, to) < 0.0 && side(from, to, a) * side(from, to, b) < 0.0
}

fn is_edge(kind: LineKind) -> bool {
    matches!(
        kind,
        LineKind::Cut | LineKind::Layer | LineKind::Visible | LineKind::Edge
    )
}

pub(crate) fn circle(middle: DVec2, radius: f64) -> Vec<DVec2> {
    arc(middle, radius, 0.0, std::f64::consts::TAU)
}

/// Points on an arc, close enough together to look round.
pub(crate) fn arc(middle: DVec2, radius: f64, from: f64, to: f64) -> Vec<DVec2> {
    (0..=24)
        .map(|step| {
            let angle = from + (to - from) * f64::from(step) / 24.0;
            middle + DVec2::from_angle(angle) * radius
        })
        .collect()
}
