//! Puts the views, their dimensions and the title block of one part on a sheet.

use std::collections::BTreeSet;

use frato_geom::DVec2;

use crate::body::Body;
use crate::canvas::{Canvas, arc};
use crate::chain::{Chain, Edge, FIGURE, Item};
use crate::error::{DrawingError, Result};
use crate::hidden::{Budget, Stroke};
use crate::length::LengthMap;
use crate::part::{How, LengthRows, PICTURE, PartArrangement, Seen};
use crate::plan::{Arrangement, ViewPlace, draw_hatching, find_clashes};
use crate::row::{Blank, PartRow};
use crate::sheet::{Language, LineKind, Orientation, Paper, Sheet};
use crate::strip;
use crate::things::{Beside, Moves, Named as Name, SheetView, ThingKind};
use crate::title::{self, Attempt, Block};
use crate::title_data::{Change, Firm, ProjectText, Punch, TitleBlock, TitleKind};
use crate::view::{Angle, Cross, Note, ONE_VALUE, Scene, Side, View};
use crate::words::{Faces, Words, clean, number, whole_length};

/// The scales a sheet may have. The last two only serve parts longer or wider than usual.
pub(crate) const SCALES: [f64; 9] = [1.0, 2.0, 5.0, 10.0, 20.0, 25.0, 50.0, 100.0, 200.0];
/// From the edge of the paper to the frame.
pub(crate) const BORDER: f64 = 10.0;
/// The same on the side with the holes of a folder.
const PUNCHED: f64 = 20.0;
/// The names of the views stand in this column.
const NAMES: f64 = 21.0;
/// Room for one dimension of a full side.
const OVERALL: f64 = 5.4;
/// What stays of a shortened stretch, and the gap of the break.
const KEEP: f64 = 14.0;
const BREAK: f64 = 2.5;
/// A shortened part whose width on the paper is off by no more keeps its breaks where they are.
const SAME_WIDTH: f64 = 0.5;
/// Between the last line of a dimension and the edge of what may be drawn on.
const BESIDE: f64 = 2.0;
/// Room above and below a view without dimensions.
const BARE: f64 = 1.5;
/// Most labels and most notches with heights that look for a place on one sheet.
const MOST_NOTES: usize = 300;
/// What the place of a long note may cost: a leader and one edge of the timber or two dimension lines.
const FAIR: f64 = 6.0;

/// What is the same for all sheets of one print.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SheetSettings {
    pub paper: Paper,
    pub orientation: Orientation,
    pub language: Language,
    pub project: String,
    /// The name of the model file.
    pub file: String,
    /// The date as it is to appear. The caller supplies it, so the same input gives the same sheet.
    pub date: String,
    /// What else the drawing says about its project.
    pub data: ProjectText,
    pub firm: Firm,
    /// The index of changes, the newest one first.
    pub changes: Vec<Change>,
    /// The fields of the title block.
    pub title: TitleBlock,
    /// Whether every plan gets the title block for a building permit, also one that says nothing about it itself.
    pub permit: bool,
    pub punch: Punch,
}

impl SheetSettings {
    /// Width and height of the sheet. As long as nobody decided how it lies, it is landscape.
    pub(crate) fn size(&self) -> DVec2 {
        let size = self.paper.size();
        match self.orientation {
            Orientation::Upright => DVec2::new(size.y, size.x),
            Orientation::Landscape | Orientation::Auto => size,
        }
    }

    /// The lower left and the upper right corner of the frame.
    pub fn frame(&self) -> (DVec2, DVec2) {
        let size = self.size();
        let (mut low, mut high) = (DVec2::splat(BORDER), size - BORDER);
        match self.punch {
            Punch::None => {}
            // The long edge that goes into the folder is the upper one of a landscape sheet and the left one of an
            // upright sheet.
            Punch::Top if size.x > size.y => high.y = size.y - PUNCHED,
            Punch::Left | Punch::Top => low.x = PUNCHED,
        }
        (low, high)
    }

    /// Draws in the direction that was asked for, or in the better one of both. `may_gain` says of the landscape sheet
    /// whether an upright one could have a larger scale at all, which spares the work.
    pub(crate) fn drawn(
        &self,
        may_gain: impl Fn(&Sheet) -> bool,
        draw: impl Fn(&Self) -> Result<Sheet>,
    ) -> Result<Sheet> {
        if self.orientation != Orientation::Auto {
            return draw(self);
        }
        let lying = |orientation| {
            draw(&Self {
                orientation,
                ..self.clone()
            })
        };
        let landscape = lying(Orientation::Landscape);
        if landscape.as_ref().is_ok_and(|sheet| !may_gain(sheet)) {
            return landscape;
        }
        let upright = lying(Orientation::Upright).ok();
        let upright = upright.filter(|own| match &landscape {
            Ok(other) => {
                own.scale < other.scale
                    && !own.shortened
                    && own.omitted <= other.omitted
                    && own.unlisted <= other.unlisted
                    && own.shortened_texts <= other.shortened_texts
            }
            Err(_) => true,
        });
        upright.map_or(landscape, Ok)
    }

    /// Who drew the sheet, as document properties name it.
    pub(crate) fn author(&self) -> String {
        let names = [&self.data.drawn_by, &self.firm.name].map(|name| clean(name));
        let names: Vec<String> = names.into_iter().filter(|name| !name.is_empty()).collect();
        names.join(", ")
    }
}

/// Draws what is seen of a part on a sheet.
pub(crate) fn sheet(
    row: &PartRow,
    seen: &Seen,
    settings: &SheetSettings,
    how: How<'_>,
) -> Result<Sheet> {
    let length = seen.body.high.x - seen.body.low.x;
    let may_gain = |sheet: &Sheet| {
        let mut larger = SCALES.iter().rev().filter(|scale| **scale < sheet.scale);
        // A shortened part is a long one.
        let has_room = |scale: &f64| length / scale < settings.paper.size().y;
        !sheet.shortened && larger.next().is_some_and(has_room)
    };
    if how.kept().is_none() {
        return settings.drawn(may_gain, |settings| {
            drawn_on(row, seen, settings, how, false)
        });
    }
    match drawn_on(row, seen, settings, how, false) {
        // Then the title block stands where the views are, and the sheet says so.
        Err(DrawingError::DoesNotFit | DrawingError::TitleTooHigh) => {
            drawn_on(row, seen, settings, how, true)
        }
        drawn => drawn,
    }
}

/// Draws the sides of a part on a sheet of which it is known how it lies.
fn drawn_on(
    row: &PartRow,
    seen: &Seen,
    settings: &SheetSettings,
    how: How<'_>,
    is_forced: bool,
) -> Result<Sheet> {
    let (body, words, faces) = (&seen.body, &seen.words, Faces::load()?);
    let size = settings.size();
    let (low, high) = settings.frame();
    let area = |strip: f64| (DVec2::new(low.x + 1.0, low.y + strip + 1.0), high - 1.0);
    let plan = |strip: f64, scale: f64, share: Share| {
        let (language, area) = (settings.language, area(strip));
        Layout::plan(&seen.sides, body, area, scale, share, language, &faces)
    };
    let of_sheet = Sheet::blank(size, 1.0, String::new(), String::new());
    let is_blank = |field: &_| {
        title::is_blank(field, TitleKind::Part, settings, words, |field| {
            title::of_part(field, &of_sheet, row, settings.language, words)
        })
    };
    let lay = |title_block: &Block<'_>, smallest: f64| {
        let strip = title_block.strip();
        if let Some(own) = how.kept() {
            let reach = how.put_there().and_then(|put| put.reach(&seen.sides));
            let layout = Layout::kept(seen, own, reach, area(strip), settings.language, &faces);
            // The title block never takes more than it had, unless the views leave it more.
            let foot = area(strip).0.y - 0.01;
            let has_room = strip <= own.sheet.foot + 0.01 || layout.lowest() >= foot;
            return (has_room || is_forced).then_some(layout);
        }
        let first = |share: Share| {
            if let How::At(scale) = how {
                return plan(strip, scale, share);
            }
            let mut scales = SCALES.iter().filter(|scale| **scale <= smallest);
            scales.find_map(|scale| plan(strip, *scale, share))
        };
        // Rather a sheet that says how many dimensions it leaves out than none.
        let brief = [Share::Brief, Share::OneRow, Share::OneChain];
        let brief = brief.into_iter().find_map(first)?;
        // A side that repeats the opposite one shows its dimensions if that costs no scale.
        Some(plan(strip, brief.scale, Share::All).unwrap_or(brief))
    };
    let draw = |title_block: &Block<'_>, smallest: f64| {
        let strip = title_block.strip();
        let layout = lay(title_block, smallest).ok_or(DrawingError::DoesNotFit)?;
        let mut area = area(strip);
        let title = clean(&format!("{} {}", row.part_number, row.name));
        let mut sheet = Sheet::blank(size, layout.scale, title, row.fingerprint());
        sheet.author = settings.author();
        sheet.is_block_cut = title_block.is_cut;
        sheet.shortened = layout.is_shortened;
        sheet.foot = strip;
        let mut canvas = Canvas::new(sheet, &faces);
        canvas.begin(ThingKind::Frame, Moves::Not, Name::plain("sheet/frame"));
        canvas.line(LineKind::Frame, rectangle(low, high));
        let top_of_strip = low.y + strip;
        let block = DVec2::new(high.x - title_block.width(), low.y);
        canvas.line(
            LineKind::Frame,
            title_block.border(low, high.x, top_of_strip),
        );
        let of_sheet = canvas.sheet.clone();
        let title = ThingKind::TitleBlock;
        canvas.begin(title, Moves::Not, Name::plain("sheet/title"));
        title_block.draw(
            &mut canvas,
            DVec2::new(high.x, low.y),
            settings,
            words,
            |field| title::of_part(field, &of_sheet, row, settings.language, words),
        );
        let mut strip = (low + 1.0, DVec2::new(block.x, top_of_strip) - 1.0);
        if let Some(own) = how.kept() {
            // Where a view was put, its values may stand as well, also over the edge.
            let sides = layout.placed.iter().map(Placed::bounds);
            area = around(area, sides);
            let ends = own.sheet.views.iter().filter(|view| {
                let mut ends = seen.ends.iter();
                ends.any(|end| end.key == view.key)
            });
            strip = around(strip, ends.map(|view| (view.at, view.at)));
        }
        let corner = area.0;
        canvas.keep_inside(area.0, area.1);
        layout.draw(&mut canvas, words);
        canvas.keep_inside(strip.0, strip.1);
        strip::draw(&mut canvas, (row, seen), strip, how)?;
        canvas.draw_view(None);
        let field = |field: &_| {
            let own = title::common(field, TitleKind::Part, settings, words);
            let own = own.map(|(_, text)| text);
            let of_part = || title::of_part(field, &of_sheet, row, settings.language, words);
            own.or_else(|| of_part().map(|(_, text)| text))
        };
        let put = how.put_there();
        let hatching = put.map(|put| put.draw(&mut canvas, settings, &field));
        if let Some(own) = how.kept() {
            let sides = seen.sides.iter().map(|side| side.key);
            let ends = seen.ends.iter().map(|end| end.key);
            let left = sides
                .chain(ends)
                .filter(|key| own.sheet.view(key).is_none());
            canvas.sheet.unplaced = left.map(str::to_owned).collect();
            canvas.sheet.omitted += canvas.sheet.unplaced.len();
            canvas.sheet.part = Some(own.clone());
            [canvas.sheet.opened, canvas.sheet.passed] = layout.gave_way.clone();
        } else {
            canvas.sheet.part = Some(layout.arrangement(&canvas.sheet));
        }
        if canvas.sheet.omitted > 0 {
            let text = format!("{} {}", canvas.sheet.omitted, words.omitted);
            let remarks = ThingKind::Remarks;
            canvas.begin(remarks, Moves::Not, Name::plain("sheet/remarks"));
            canvas.text(corner + DVec2::new(1.0, 0.5), false, 2.0, true, &text);
        }
        canvas.finish(how.changes(), 1.0);
        draw_hatching(&mut canvas, &hatching.unwrap_or_default());
        if how.kept().is_some() {
            let foot = DVec2::new(block.x, top_of_strip);
            find_clashes(&mut canvas.sheet, [low, high, foot]);
        }
        let brief = layout.brief_sides();
        Ok(Attempt {
            sheet: canvas.sheet,
            brief,
        })
    };
    title::drawn_first(settings, TitleKind::Part, &SCALES, is_blank, draw)
}

/// An area that reaches a little beyond what lies partly outside of it.
fn around(
    (low, high): (DVec2, DVec2),
    others: impl Iterator<Item = (DVec2, DVec2)>,
) -> (DVec2, DVec2) {
    const AROUND: f64 = 25.0;
    others.fold((low, high), |(low, high), (a, b)| {
        let below = DVec2::select(a.cmplt(low), a - AROUND, low);
        let above = DVec2::select(b.cmpgt(high), b + AROUND, high);
        (low.min(below), high.max(above))
    })
}

/// How many of the dimensions a sheet shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Share {
    All,
    /// A side that repeats the opposite one goes without.
    Brief,
    /// Besides, only those lengths of a side for which one row of upright texts does, above and below.
    OneRow,
    /// Besides, only below.
    OneChain,
}

impl Share {
    /// How a sheet does that was drawn with these rows.
    fn of(rows: LengthRows) -> Self {
        match rows {
            LengthRows::Full => Self::All,
            LengthRows::One => Self::OneRow,
            LengthRows::Below => Self::OneChain,
        }
    }

    fn rows(self) -> LengthRows {
        match self {
            Self::All | Self::Brief => LengthRows::Full,
            Self::OneRow => LengthRows::One,
            Self::OneChain => LengthRows::Below,
        }
    }
}

/// A long side with its name.
pub(crate) struct Named {
    view: View,
    pub(crate) key: &'static str,
    number: usize,
    name: &'static str,
    /// The number of the opposite side with the same dimensions.
    same_as: Option<usize>,
}

pub(crate) fn side_views(scene: &Scene<'_>, budget: &mut Budget) -> Result<Vec<Named>> {
    let words = scene.words;
    let is_panel = matches!(scene.row.blank, Blank::Panel { .. });
    let sides: &[(Side, &'static str, &'static str)] = if is_panel {
        &[
            (Side::Top, "face", words.face),
            (Side::Bottom, "reverse", words.reverse),
            (Side::Front, "edge", words.edge),
            (Side::Back, "far-edge", words.far_edge),
        ]
    } else {
        &[
            (Side::Front, "side-1", words.front),
            (Side::Top, "side-2", words.top),
            (Side::Back, "side-3", words.back),
            (Side::Bottom, "side-4", words.bottom),
        ]
    };
    let mut views: Vec<Named> = Vec::new();
    for (side, key, name) in sides {
        let view = scene.view(*side, budget)?;
        let opposite = match side {
            Side::Back => Some(Side::Front),
            Side::Bottom => Some(Side::Top),
            _ => None,
        };
        let opposite = views.iter().find(|other| Some(other.view.side) == opposite);
        if is_panel && opposite.is_some_and(|other| view.adds_nothing(&other.view)) {
            continue;
        }
        let same_as = opposite
            .filter(|other| view.repeats(&other.view))
            .map(|other| other.number);
        views.push(Named {
            view,
            key,
            number: views.len() + 1,
            name,
            same_as,
        });
    }
    Ok(views)
}

/// A side with its place on the paper.
struct Placed<'a> {
    named: &'a Named,
    /// The number of the opposite side, if the dimensions stand only there.
    same_as: Option<usize>,
    scale: f64,
    map: LengthMap,
    /// The left end and the lower edge on the paper.
    start: f64,
    bottom: f64,
    /// Where its name stands.
    name_at: f64,
    above: Option<Chain>,
    below: Option<Chain>,
    left: Option<Chain>,
}

impl Placed<'_> {
    fn height(&self, y: f64) -> f64 {
        self.bottom + (y - self.named.view.low.y) / self.scale
    }

    /// The lower and the upper edge on the paper.
    fn edges(&self) -> (f64, f64) {
        (self.bottom, self.height(self.named.view.high.y))
    }

    /// The corners on the paper, without dimensions.
    fn bounds(&self) -> (DVec2, DVec2) {
        let view = &self.named.view;
        let (low, high) = self.edges();
        (
            DVec2::new(self.map.place(view.low.x), low),
            DVec2::new(self.map.place(view.high.x), high),
        )
    }

    fn on_sheet(&self) -> SheetView {
        let view = &self.named.view;
        let (viewer, (low, high)) = (view.side.viewer(), self.bounds());
        SheetView {
            key: self.named.key.to_owned(),
            name: self.named.name.to_owned(),
            scale: self.scale,
            low,
            high,
            origin: viewer.right * view.low.x + viewer.up * view.low.y,
            right: viewer.right,
            up: viewer.up,
            is_bare: self.same_as.is_some(),
            pieces: self.map.pieces(view.low.x),
        }
    }

    /// The names of the values of a chain along the length or up.
    fn named(&self, chain: &Chain, is_up: bool) -> Chain {
        let [right, up] = &self.named.view.names;
        chain.clone().named(|at| {
            if is_up {
                up.at(at, |y| self.height(y))
            } else {
                right.at(at, |x| self.map.place(x))
            }
        })
    }
}

impl Named {
    /// Its key, its name and what is seen there.
    pub(crate) fn seen(&self) -> (&'static str, &'static str, &View) {
        (self.key, self.name, &self.view)
    }
}

/// All long sides.
struct Layout<'a> {
    /// That of the sheet.
    scale: f64,
    is_shortened: bool,
    rows: LengthRows,
    /// Breaks that somebody kept and that gave way: to a cut, and to the end of the part.
    gave_way: [Vec<(f64, f64)>; 2],
    placed: Vec<Placed<'a>>,
    faces: &'a Faces,
    language: Language,
}

/// The heights at the left of a side of a panel, for a lower edge at `bottom`.
fn heights(
    view: &View,
    (bottom, scale): (f64, f64),
    map: Option<&LengthMap>,
    language: Language,
    faces: &Faces,
) -> Option<Chain> {
    let values = view.values_up(view.low.x);
    if only_ends(&values, |p| p.y, view.low.y, view.high.y) {
        return None;
    }
    let place = |y: f64| bottom + (y - view.low.y) / scale;
    let items = values
        .iter()
        .map(|p| Item {
            along: place(p.y),
            inset: map.map_or(0.0, |map| map.place(p.x) - map.place(view.low.x)),
            text: number((p.y - view.reference).abs(), 1, language),
            name: Name::default(),
        })
        .collect();
    let limits = (bottom - 5.0, place(view.high.y) + 5.0);
    let origin = Some(place(view.reference));
    Chain::plan(Edge::Left, items, origin, limits, faces)
}

/// The room to the left of the sides, for their names and heights.
fn margin_for(left_depth: f64) -> f64 {
    NAMES + left_depth + OVERALL + 3.0
}

/// How wide a side may be on the paper.
fn width_for((low, high): (DVec2, DVec2), left_depth: f64) -> f64 {
    high.x - low.x - margin_for(left_depth) - 7.0
}

fn is_flat(view: &View) -> bool {
    view.side == Side::Top || view.side == Side::Bottom
}

fn is_of_panel(sides: &[Named]) -> bool {
    let mut sides = sides.iter();
    sides.any(|own| own.view.side == Side::Top && own.number == 1)
}

impl<'a> Layout<'a> {
    /// How many sides only point to the opposite one.
    fn brief_sides(&self) -> usize {
        let placed = self.placed.iter();
        placed.filter(|placed| placed.same_as.is_some()).count()
    }

    /// How far down the sides reach with their dimensions.
    fn lowest(&self) -> f64 {
        let depth = |placed: &Placed<'_>| placed.below.as_ref().map_or(BARE, |chain| chain.depth);
        let placed = self.placed.iter();
        placed
            .map(|placed| placed.bottom - depth(placed))
            .fold(f64::MAX, f64::min)
    }

    /// How this one stands on the sheet on which it was drawn.
    fn arrangement(&self, sheet: &Sheet) -> PartArrangement {
        let picture = sheet.views.iter().find(|view| view.key == PICTURE);
        let map = self.placed.first().map(|placed| &placed.map);
        PartArrangement {
            sheet: Arrangement::of(sheet),
            picture: picture.map_or(DVec2::ZERO, |view| view.high - view.low),
            rows: self.rows,
            breaks: map.map(LengthMap::left_out).unwrap_or_default(),
        }
    }

    /// The sides where somebody put them. `reach` is the farthest place along the part that a dimension put there measures.
    fn kept(
        seen: &'a Seen,
        own: &PartArrangement,
        reach: Option<f64>,
        area: (DVec2, DVec2),
        language: Language,
        faces: &'a Faces,
    ) -> Self {
        let body = &seen.body;
        let right = area.1.x - 1.0;
        let is_panel = is_of_panel(&seen.sides);
        let ends = (body.low.x, body.high.x);
        let plain: &[(f64, f64)] = if is_panel { &[] } else { &body.plain };
        let mut gave_way = [BTreeSet::new(), BTreeSet::new()];
        let mut is_shortened = false;
        let sides = seen.sides.iter();
        let sides = sides.filter_map(|named| Some((named, own.sheet.view(named.key)?)));
        let sides: Vec<(&Named, &ViewPlace)> = sides.collect();
        let mut placed = Vec::new();
        let mut left_depth = 0.0;
        for (named, place) in &sides {
            let scale = place.scale.unwrap_or(own.sheet.scale);
            let (breaks, gone) = breaks_left(&own.breaks, plain, ends, scale);
            let map = LengthMap::broken(ends, &breaks, scale, BREAK);
            // A shortened part is as wide as the paper allows, and stays so whatever becomes of its length: only what is left
            // out grows. A panel is never shortened.
            let fit = |width: f64| LengthMap::fit(ends, plain, width, scale, KEEP, BREAK);
            let full = width_for(area, 0.0);
            // What is measured beyond its end stays on the paper too, if the part can be drawn that much shorter.
            let beyond = reach.map_or(0.0, |reach| (reach - ends.1) / scale);
            let left = right - place.at.x - beyond - BESIDE;
            let narrow = (beyond > 0.0 && left < full).then(|| fit(left));
            let narrow = narrow.flatten();
            let width = narrow.as_ref().map_or(full, LengthMap::width);
            let is_long = !own.breaks.is_empty() || (ends.1 - ends.0) / scale > width;
            let is_other = !is_panel && is_long && (map.width() - width).abs() > SAME_WIDTH;
            let anew = is_other.then(|| narrow.or_else(|| fit(width)));
            let map = match anew {
                None => map,
                Some(Some(anew)) => anew,
                Some(None) => {
                    for (all, gone) in gave_way.iter_mut().zip(gone) {
                        all.extend(gone);
                    }
                    LengthMap::shortest(ends, plain, scale, KEEP, BREAK).unwrap_or(map)
                }
            };
            is_shortened |= map.is_shortened();
            let (start, bottom) = (place.at.x, place.at.y);
            let map = map.moved(start);
            // It points to the opposite side as long as that one is there and says the same.
            let same_as = named.same_as.filter(|other| {
                let mut others = sides.iter();
                place.is_bare && others.any(|(side, _)| side.number == *other)
            });
            let view = &named.view;
            let limits = (start - 6.0, right.max(start + map.width() + 6.0));
            let (above, below) = if same_as.is_some() {
                (None, None)
            } else {
                let share = Share::of(own.rows);
                lengths(view, &map, limits, share, language, faces)
            };
            let has_heights = is_panel && is_flat(view);
            let left = has_heights
                .then(|| heights(view, (bottom, scale), Some(&map), language, faces))
                .flatten();
            left_depth = left
                .iter()
                .map(|chain| chain.depth)
                .fold(left_depth, f64::max);
            placed.push(Placed {
                named,
                same_as,
                scale,
                map,
                start,
                bottom,
                name_at: start,
                above,
                below,
                left,
            });
        }
        // The names stand clear of the longest values, all alike.
        for own in &mut placed {
            own.name_at -= margin_for(left_depth);
            own.name_at += 1.5;
        }
        Self {
            scale: own.sheet.scale,
            is_shortened,
            rows: own.rows,
            gave_way: gave_way.map(|all| {
                let breaks = all.into_iter().filter_map(|at| own.breaks.get(at));
                breaks.copied().collect()
            }),
            placed,
            faces,
            language,
        }
    }

    /// `None` if the part is too large for this scale.
    fn plan(
        views: &'a [Named],
        body: &Body,
        area: (DVec2, DVec2),
        scale: f64,
        share: Share,
        language: Language,
        faces: &'a Faces,
    ) -> Option<Self> {
        let brief = share != Share::All;
        let is_panel = is_of_panel(views);
        let tall: f64 = views
            .iter()
            .map(|v| (v.view.high.y - v.view.low.y) / scale)
            .sum();
        let room = area.1 - area.0;
        if tall > room.y {
            return None;
        }
        let heights = |view: &View, bottom: f64, map: Option<&LengthMap>| {
            heights(view, (bottom, scale), map, language, faces)
        };
        let left_depth = if is_panel {
            views
                .iter()
                .filter(|v| is_flat(&v.view))
                .filter_map(|v| heights(&v.view, 0.0, None))
                .map(|chain| chain.depth)
                .fold(0.0, f64::max)
        } else {
            0.0
        };
        let margin = margin_for(left_depth);
        let width = width_for(area, left_depth);
        let ends = (body.low.x, body.high.x);
        // A panel is never shortened: its outline has to be seen as a whole.
        let plain: &[(f64, f64)] = if is_panel { &[] } else { &body.plain };
        let map = LengthMap::fit(ends, plain, width, scale, KEEP, BREAK)?;
        let left = area.0.x + margin + (width - map.width()) / 2.0;
        let map = map.moved(left);
        let limits = (left - 6.0, area.1.x - 1.0);
        let mut chains = Vec::new();
        let mut needed = OVERALL + 1.5;
        for named in views {
            let (above, below) = if brief && named.same_as.is_some() {
                (None, None)
            } else {
                lengths(&named.view, &map, limits, share, language, faces)
            };
            let depth = |chain: &Option<Chain>| chain.as_ref().map_or(BARE, |chain| chain.depth);
            needed += depth(&above) + depth(&below);
            chains.push((above, below));
        }
        let gaps = chains.len();
        #[expect(clippy::cast_precision_loss, reason = "at most four views")]
        let gap = (room.y - tall - needed) / gaps as f64;
        if gap < 1.0 {
            return None;
        }
        let gap = gap.min(9.0);
        #[expect(clippy::cast_precision_loss, reason = "at most four views")]
        let spare = room.y - tall - needed - gap * gaps as f64;
        let mut y = area.1.y - OVERALL - 1.5 - spare / 2.0;
        let mut placed = Vec::new();
        for (named, (above, below)) in views.iter().zip(chains) {
            y -= above.as_ref().map_or(BARE, |chain| chain.depth);
            y -= (named.view.high.y - named.view.low.y) / scale;
            let beside = is_panel && is_flat(&named.view);
            let beside = beside.then(|| heights(&named.view, y, Some(&map)));
            placed.push(Placed {
                named,
                same_as: named.same_as.filter(|_| brief),
                scale,
                map: map.clone(),
                start: left,
                bottom: y,
                name_at: left - margin + 1.5,
                left: beside.flatten(),
                above,
                below: below.clone(),
            });
            y -= below.map_or(BARE, |chain| chain.depth) + gap;
        }
        Some(Self {
            scale,
            is_shortened: map.is_shortened(),
            rows: share.rows(),
            gave_way: Default::default(),
            placed,
            faces,
            language,
        })
    }

    fn draw(&self, canvas: &mut Canvas<'_>, words: &Words) {
        let mut placed = Vec::new();
        for own in &self.placed {
            placed.push((own, canvas.begin_view(own.on_sheet())));
            canvas.begin(ThingKind::Part, Moves::Not, Name::plain("part"));
            self.draw_view(canvas, own);
            canvas.begin(ThingKind::Name, Moves::Freely, Name::plain("name"));
            self.draw_name(canvas, own, words);
        }
        for (placed, thing) in &placed {
            canvas.draw_view(*thing);
            let (low, high) = placed.edges();
            if let Some(chain) = &placed.above {
                let kind = ThingKind::Chain(Beside::Above);
                canvas.begin(kind, Moves::Up, Name::plain("chain/above"));
                canvas.chain(&placed.named(chain, false), high);
            }
            if let Some(chain) = &placed.below {
                let kind = ThingKind::Chain(Beside::Below);
                canvas.begin(kind, Moves::Up, Name::plain("chain/below"));
                canvas.chain(&placed.named(chain, false), low);
            }
            if let Some(chain) = &placed.left {
                let kind = ThingKind::Chain(Beside::Left);
                canvas.begin(kind, Moves::Right, Name::plain("chain/left"));
                canvas.chain(&placed.named(chain, true), placed.start);
            }
        }
        if let Some((first, thing)) = placed.first() {
            canvas.draw_view(*thing);
            self.draw_length(canvas, first);
        }
        // Sides that only point to the opposite one are done.
        placed.retain(|(placed, _)| placed.same_as.is_none());
        for (placed, thing) in &placed {
            canvas.draw_view(*thing);
            self.draw_height(canvas, placed);
        }
        let mut notes = 0;
        for (placed, thing) in &placed {
            canvas.draw_view(*thing);
            let view = &placed.named.view;
            for angle in &view.angles {
                self.draw_angle(canvas, placed, angle);
            }
            if placed.left.is_none() {
                for cross in &view.crosses {
                    notes += 1;
                    if notes > MOST_NOTES || !self.draw_cross(canvas, placed, cross) {
                        let places = cross.choices.first().map(|heights| heights.places.len());
                        canvas.sheet.omitted += places.unwrap_or_default();
                    }
                }
            }
        }
        notes = 0;
        for (placed, thing) in &placed {
            canvas.draw_view(*thing);
            for note in &placed.named.view.notes {
                notes += 1;
                let on_paper = |at: DVec2| DVec2::new(placed.map.place(at.x), placed.height(at.y));
                let places = note.at.map(on_paper);
                let mut write =
                    |text, most| draw_note(canvas, note, (text, most), places, placed.scale);
                // A long one that could only stand across other lines gives way to the short one.
                let is_written = notes <= MOST_NOTES
                    && match note.brief.as_deref() {
                        Some(brief) => write(&note.text, FAIR) || write(brief, f64::MAX),
                        None => write(&note.text, f64::MAX),
                    };
                if !is_written {
                    canvas.sheet.omitted += 1;
                }
            }
        }
        canvas.draw_view(None);
    }

    fn draw_view(&self, canvas: &mut Canvas<'_>, placed: &Placed<'_>) {
        let view = &placed.named.view;
        for stroke in &view.strokes {
            let kind = kind_of(stroke);
            for line in placed.map.line(&stroke.points, |y| placed.height(y)) {
                canvas.line(kind, line);
            }
        }
        for centre in &view.centres {
            for line in placed.map.line(centre, |y| placed.height(y)) {
                canvas.line(LineKind::Centre, longer(line));
            }
        }
        let (low, high) = placed.edges();
        for (left, right) in placed.map.breaks() {
            for x in [left, right] {
                canvas.line(LineKind::Dimension, break_line(x, low - 1.2, high + 1.2));
            }
        }
    }

    fn draw_name(&self, canvas: &mut Canvas<'_>, placed: &Placed<'_>, words: &Words) {
        let named = placed.named;
        let (low, high) = placed.edges();
        let x = placed.name_at;
        let middle = f64::midpoint(low, high);
        let number = named.number.to_string();
        canvas.text(DVec2::new(x, middle + 0.4), false, 4.0, true, &number);
        let name = canvas.faces.fit(named.name, 2.0, false, NAMES - 3.0);
        canvas.text(DVec2::new(x, middle - 2.9), false, 2.0, false, &name);
        if let Some(other) = placed.same_as {
            let text = format!("{} {other}", words.same_as);
            canvas.text(DVec2::new(x, middle - 6.0), false, 2.0, false, &text);
        }
    }

    /// The full length, which stands over the first view.
    fn draw_length(&self, canvas: &mut Canvas<'_>, placed: &Placed<'_>) {
        let view = &placed.named.view;
        let (_, high) = placed.edges();
        let above = placed.above.as_ref();
        let y = high + above.map_or(BARE + 1.0, |chain| chain.depth) + 1.5;
        let (a, b) = (placed.map.place(view.low.x), placed.map.place(view.high.x));
        let value = whole_length(view.high.x - view.low.x, self.language);
        let kind = ThingKind::Overall;
        canvas.begin(kind, Moves::Up, Name::plain("overall/width"));
        for x in [a, b] {
            let from = if above.is_some() { y - 1.5 } else { high + 0.7 };
            let line = vec![DVec2::new(x, from), DVec2::new(x, y + 0.8)];
            canvas.line_from(LineKind::Dimension, line, &[None]);
            canvas.tick(DVec2::new(x, y));
        }
        canvas.line(
            LineKind::Dimension,
            vec![DVec2::new(a, y), DVec2::new(b, y)],
        );
        let middle = DVec2::new(f64::midpoint(a, b), y + 0.9 + FIGURE / 2.0);
        canvas.text_middle(middle, false, &value);
    }

    /// The full height, which stands beside every view that brings a new one.
    fn draw_height(&self, canvas: &mut Canvas<'_>, placed: &Placed<'_>) {
        let view = &placed.named.view;
        if !matches!(view.side, Side::Front | Side::Top) {
            return;
        }
        let (low, high) = placed.edges();
        let x = placed.start - placed.left.as_ref().map_or(0.0, |c| c.depth) - 4.2;
        // The lines start beyond the chain, whose numbers they would cross.
        let start = if placed.left.is_some() {
            x + 1.5
        } else {
            placed.start - 0.7
        };
        let kind = ThingKind::Overall;
        canvas.begin(kind, Moves::Right, Name::plain("overall/height"));
        for y in [low, high] {
            let line = vec![DVec2::new(start, y), DVec2::new(x - 0.8, y)];
            canvas.line_from(LineKind::Dimension, line, &[None]);
            canvas.tick(DVec2::new(x, y));
        }
        canvas.line(
            LineKind::Dimension,
            vec![DVec2::new(x, low), DVec2::new(x, high)],
        );
        let value = number(view.high.y - view.low.y, 1, self.language);
        let width = self.faces.width(&value, FIGURE, false);
        let y = f64::midpoint(low, high);
        if width + 1.6 <= high - low {
            canvas.text_middle(DVec2::new(x - 0.9 - FIGURE / 2.0, y), true, &value);
        } else {
            canvas.text_middle(DVec2::new(x - 1.4 - width / 2.0, y), false, &value);
        }
    }

    /// Running heights beside a notch, a mortise or a hole.
    fn draw_cross(&self, canvas: &mut Canvas<'_>, placed: &Placed<'_>, cross: &Cross) -> bool {
        let (low, high) = placed.edges();
        let origin = Some(placed.height(cross.reference));
        let mut best: Option<(f64, Chain, f64)> = None;
        let candidates = cross.choices.iter().flat_map(|heights| {
            let (left, right) = (placed.map.place(heights.from), placed.map.place(heights.to));
            [(0.0, -1.5), (0.8, 2.0), (1.6, 5.5), (2.4, 9.0), (3.2, 13.0)]
                .into_iter()
                .flat_map(move |(extra, step)| {
                    [
                        (extra, heights, Edge::Right, right + step),
                        (extra + 0.4, heights, Edge::Left, left - step),
                    ]
                })
                // Texts near a long edge may move over it, or stay beside it.
                .flat_map(|choice| [(3.0, choice), (-0.2, choice)])
        });
        for (over, (extra, heights, edge, base)) in candidates {
            let mut items: Vec<Item> = heights
                .places
                .iter()
                .map(|p| Item {
                    along: placed.height(p.y),
                    inset: (base - placed.map.place(p.x)).abs(),
                    text: number((p.y - cross.reference).abs(), 1, self.language),
                    name: Name::default(),
                })
                .collect();
            items.sort_by(|a, b| a.along.total_cmp(&b.along));
            let limits = (low - over, high + over);
            let Some(chain) = Chain::plan(edge, items, origin, limits, self.faces) else {
                continue;
            };
            let Some(cost) = canvas.chain_cost(&chain, base) else {
                continue;
            };
            let cost = cost + extra;
            if chain.omitted == 0 && best.as_ref().is_none_or(|best| cost < best.0) {
                best = Some((cost, chain, base));
            }
        }
        let Some((_, chain, base)) = best else {
            return false;
        };
        let beside = if chain.is_left() {
            Beside::Left
        } else {
            Beside::Right
        };
        let kind = ThingKind::Chain(beside);
        if cross.is_row {
            canvas.begin_row(kind, Moves::Right, cross.name.clone());
        } else {
            canvas.begin(kind, Moves::Right, cross.name.clone());
        }
        if let Some(first) = cross.choices.first() {
            let lowest = first.places.iter().map(|p| p.y).fold(f64::MAX, f64::min);
            canvas.belongs_to(DVec2::new(
                placed.map.place(first.from),
                placed.height(lowest),
            ));
        }
        let name = |at: f64| cross.names.at(at, |y| placed.height(y));
        canvas.chain(&chain.named(name), base);
        true
    }

    fn draw_angle(&self, canvas: &mut Canvas<'_>, placed: &Placed<'_>, angle: &Angle) {
        let at = DVec2::new(placed.map.place(angle.at.x), placed.height(angle.at.y));
        let text = format!("{}°", number(angle.degrees, 1, self.language));
        let half = DVec2::new(self.faces.width(&text, FIGURE, false), FIGURE) / 2.0;
        // The short way round from the edge to the cut.
        let from = angle.edge.to_angle();
        let turn = Some(angle.edge.angle_to(angle.cut)).filter(|turn| turn.is_finite());
        let turn = turn.unwrap_or_default();
        // Between the two lines or, if there is no room, just beyond one of them.
        let directions = [(0.5, 0.0), (0.3, 0.2), (0.7, 0.2), (-0.3, 0.8), (1.3, 0.8)]
            .map(|(share, extra)| (DVec2::from_angle(from + turn * share), extra));
        let mut best: Option<(f64, f64, DVec2)> = None;
        for step in 0..6 {
            let radius = 7.0 + 2.5 * f64::from(step);
            for (direction, extra) in directions {
                let reach = half.dot(direction.abs()) + 0.9;
                let middle = at + direction * (radius + reach);
                if let Some(cost) = canvas.cost(middle, half) {
                    let cost = cost * 2.0 + f64::from(step) * 1.2 + extra;
                    if best.is_none_or(|best| cost < best.0) {
                        best = Some((cost, radius, middle));
                    }
                }
            }
        }
        let Some((_, radius, middle)) = best else {
            canvas.sheet.omitted += 1;
            return;
        };
        // The arc stays where the cut is when the value is moved.
        canvas.begin(ThingKind::Slope, Moves::Freely, angle.name.clone());
        canvas.belongs_to(at);
        canvas.hold(true);
        let line = arc(at, radius, from, from + turn);
        if turn.abs() * radius > 5.0 {
            let tips = [
                (at + angle.edge * radius, -turn.signum()),
                (at + angle.cut * radius, turn.signum()),
            ];
            for (tip, sense) in tips {
                canvas.arrow(tip, (tip - at).normalize_or_zero().perp() * sense);
            }
        }
        canvas.line(LineKind::Dimension, line);
        canvas.hold(false);
        canvas.text_middle(middle, false, &text);
    }
}

/// The breaks that still fit the wood, where only the plain stretches may be shortened, and which ones gave way: to a cut,
/// and only to the end of the part.
fn breaks_left(
    breaks: &[(f64, f64)],
    plain: &[(f64, f64)],
    (low, high): (f64, f64),
    scale: f64,
) -> (Vec<(f64, f64)>, [Vec<usize>; 2]) {
    const SAME: f64 = 1e-6;
    let beside = KEEP / 2.0 * scale;
    let (mut left, mut opened, mut passed) = (Vec::new(), Vec::new(), Vec::new());
    for (index, (from, to)) in breaks.iter().enumerate() {
        let before = left.len();
        // The stretches come in order.
        let first = plain.partition_point(|(_, end)| end <= from);
        for (start, end) in plain.iter().skip(first).take_while(|(start, _)| start < to) {
            let (start, end) = (start.max(low) + beside, end.min(high) - beside);
            let start = if start <= from + SAME { *from } else { start };
            let end = if end >= to - SAME { *to } else { end };
            if end - start > BREAK * scale {
                left.push((start, end));
            }
        }
        let own = left.get(before..).unwrap_or_default();
        if own == [(*from, *to)] {
            continue;
        }
        // What the part would leave of it if nothing were cut there.
        let whole = (from.max(low + beside), to.min(high - beside));
        let is_same =
            |own: &(f64, f64)| (own.0 - whole.0).abs() < SAME && (own.1 - whole.1).abs() < SAME;
        let is_passed = match own {
            [] => whole.1 - whole.0 <= BREAK * scale,
            [own] => is_same(own),
            _ => false,
        };
        if is_passed {
            passed.push(index);
        } else {
            opened.push(index);
        }
    }
    (left, [opened, passed])
}

/// A short text in or beside the place it belongs to, with a leader if it stands off. It is not written if every
/// place costs more than `most`.
pub(crate) fn draw_note(
    canvas: &mut Canvas<'_>,
    note: &Note,
    (text, most): (&str, f64),
    places: [DVec2; 2],
    scale: f64,
) -> bool {
    let width = canvas.faces.width(text, FIGURE, false);
    let half = DVec2::new(width, FIGURE) / 2.0;
    let rim = note.half / scale;
    // Cost, middle of the text and leader.
    let mut best: Option<(f64, DVec2, Option<[DVec2; 2]>)> = None;
    let mut consider = |cost: f64, middle: DVec2, leader: Option<[DVec2; 2]>| {
        if best.as_ref().is_none_or(|best| cost < best.0) {
            best = Some((cost, middle, leader));
        }
    };
    for at in places {
        if (rim - half).cmpge(DVec2::splat(0.6)).all()
            && let Some(cost) = canvas.cost(at, half)
        {
            consider(cost, at, None);
        }
        for (extra, away) in [
            (0.8, 2.5),
            (1.4, 5.0),
            (2.0, 8.0),
            (2.6, 12.0),
            (3.2, 17.0),
            (3.8, 23.0),
        ] {
            for (x, y) in [
                (1.0, 1.0),
                (1.0, -1.0),
                (-1.0, 1.0),
                (-1.0, -1.0),
                (1.0, 0.0),
                (-1.0, 0.0),
            ] {
                let start = at + DVec2::new(x * rim.x, y * rim.y) * 0.72;
                let end = at + DVec2::new(x * (rim.x + away * 0.7), y * (rim.y + away * 0.8));
                let middle = end + DVec2::new(x * (half.x + 0.8), 0.0);
                if canvas.hits_text(start, end) {
                    continue;
                }
                if let Some(cost) = canvas.cost(middle, half) {
                    consider(cost + extra, middle, Some([start, end]));
                }
            }
        }
    }
    let Some((_, middle, leader)) = best.filter(|best| best.0 <= most) else {
        return false;
    };
    if note.is_row {
        canvas.begin_row(note.kind, Moves::Freely, note.name.clone());
    } else {
        canvas.begin(note.kind, Moves::Freely, note.name.clone());
    }
    canvas.belongs_to(places[0]);
    if let Some(leader) = leader {
        canvas.line_from(LineKind::Dimension, leader.to_vec(), &[None]);
    }
    canvas.text_middle(middle, false, text);
    true
}

/// The chains over and under a view. Places on the upper half of a side go above it, the others
/// below, unless one chain says it all.
fn lengths(
    view: &View,
    map: &LengthMap,
    limits: (f64, f64),
    share: Share,
    language: Language,
    faces: &Faces,
) -> (Option<Chain>, Option<Chain>) {
    let same = |a: &DVec2, b: &DVec2| (a.x - b.x).abs() < ONE_VALUE;
    let middle = f64::midpoint(view.low.y, view.high.y);
    let (all_up, all_down) = (
        view.values_right(view.high.y),
        view.values_right(view.low.y),
    );
    if only_ends(&all_up, |p| p.x, view.low.x, view.high.x) {
        return (None, None);
    }
    let above: Vec<DVec2> = all_up.iter().copied().filter(|p| p.y >= middle).collect();
    let below: Vec<DVec2> = all_down
        .iter()
        .copied()
        .filter(|p| p.y < middle && !above.iter().any(|other| same(p, other)))
        .collect();
    let has_new = |places: &[DVec2]| !only_ends(places, |p| p.x, view.low.x, view.high.x);
    let (above, below) = if share == Share::OneChain {
        (Vec::new(), all_down)
    } else if below.is_empty() || !has_new(&below) {
        (all_up, Vec::new())
    } else if above.iter().all(|p| {
        all_down
            .iter()
            .any(|other| same(p, other) && other.y < middle)
    }) || !has_new(&above)
    {
        (Vec::new(), all_down)
    } else {
        (above, below)
    };
    let chain = |edge: Edge, mut places: Vec<DVec2>| {
        if places.is_empty() {
            return None;
        }
        // Every chain starts at the left end, wherever that lies.
        if places.iter().all(|p| (p.x - view.low.x).abs() >= ONE_VALUE) {
            let end = view
                .marks
                .iter()
                .map(|mark| mark.at)
                .find(|p| (p.x - view.low.x).abs() < ONE_VALUE)
                .unwrap_or(view.low);
            places.insert(0, end);
        }
        let items = places
            .iter()
            .map(|p| Item {
                along: map.place(p.x),
                inset: map.across(match edge {
                    Edge::Below => p.y - view.low.y,
                    _ => view.high.y - p.y,
                }),
                text: if (view.high.x - p.x).abs() < ONE_VALUE {
                    whole_length(view.high.x - view.low.x, language)
                } else {
                    number(p.x - view.low.x, 1, language)
                },
                name: Name::default(),
            })
            .collect();
        let origin = Some(map.place(view.low.x));
        let is_low = matches!(share, Share::OneRow | Share::OneChain);
        Chain::in_rows(
            edge,
            items,
            origin,
            limits,
            if is_low { 1 } else { 2 },
            faces,
        )
    };
    (chain(Edge::Above, above), chain(Edge::Below, below))
}

/// Whether the values are nothing but the two ends, which the full length or height shows already.
pub(crate) fn only_ends(
    places: &[DVec2],
    value: impl Fn(&DVec2) -> f64,
    low: f64,
    high: f64,
) -> bool {
    places
        .iter()
        .map(value)
        .all(|at| (at - low).abs() < ONE_VALUE || (at - high).abs() < ONE_VALUE)
}

pub(crate) fn kind_of(stroke: &Stroke) -> LineKind {
    if stroke.hidden {
        LineKind::Hidden
    } else {
        LineKind::Visible
    }
}

/// A centre line reaches a little over the hole on both sides.
pub(crate) fn longer(mut line: Vec<DVec2>) -> Vec<DVec2> {
    const OVER: f64 = 1.6;
    let direction = match line.as_slice() {
        [first, .., last] => (*last - *first).normalize_or_zero(),
        _ => DVec2::ZERO,
    };
    if let Some(first) = line.first_mut() {
        *first -= direction * OVER;
    }
    if let Some(last) = line.last_mut() {
        *last += direction * OVER;
    }
    line
}

pub(crate) fn rectangle(low: DVec2, high: DVec2) -> Vec<DVec2> {
    vec![
        low,
        DVec2::new(high.x, low.y),
        high,
        DVec2::new(low.x, high.y),
        low,
    ]
}

/// A thin upright line with a jag in the middle.
fn break_line(x: f64, low: f64, high: f64) -> Vec<DVec2> {
    let middle = f64::midpoint(low, high);
    [
        (0.0, low),
        (0.0, middle - 1.2),
        (-0.8, middle - 0.5),
        (0.8, middle + 0.5),
        (0.0, middle + 1.2),
        (0.0, high),
    ]
    .into_iter()
    .map(|(shift, y)| DVec2::new(x + shift, y))
    .collect()
}
