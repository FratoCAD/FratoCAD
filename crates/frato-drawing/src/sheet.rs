use std::sync::Arc;

use frato_geom::DVec2;
use serde::{Deserialize, Serialize};

use crate::logo::Logo;
use crate::part::PartArrangement;
use crate::things::{Clash, SheetView, Thing, ViewPiece};

/// The paper.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Paper {
    #[default]
    A4,
    A3,
    A2,
    A1,
    A0,
}

impl Paper {
    /// Width and height in millimetres as it lies in landscape.
    pub fn size(self) -> DVec2 {
        match self {
            Self::A4 => DVec2::new(297.0, 210.0),
            Self::A3 => DVec2::new(420.0, 297.0),
            Self::A2 => DVec2::new(594.0, 420.0),
            Self::A1 => DVec2::new(841.0, 594.0),
            Self::A0 => DVec2::new(1189.0, 841.0),
        }
    }

    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::A4 => "A4",
            Self::A3 => "A3",
            Self::A2 => "A2",
            Self::A1 => "A1",
            Self::A0 => "A0",
        }
    }
}

/// How the paper lies.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Orientation {
    #[default]
    Landscape,
    Upright,
    /// Upright where the drawing gets a larger scale by it, otherwise landscape. A part that has to be shortened on
    /// upright paper stays landscape.
    Auto,
}

/// The language of the words and of the decimal sign.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Language {
    English,
    #[default]
    German,
}

/// What a line stands for; it decides width and pattern.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LineKind {
    Existing,
    Demolished,
    NewWork,
    /// The outline of a cut face on a plan.
    Cut,
    /// The same on a ground plan, where layers of a few millimetres lie side by side.
    Layer,
    Visible,
    /// A visible edge on a plan, where many parts lie close together.
    Edge,
    Hidden,
    /// What lies over the cut of a ground plan.
    Above,
    Centre,
    /// The hatching of a cut face.
    Hatch,
    /// Dimension, extension, leader and break lines.
    Dimension,
    Frame,
}

impl LineKind {
    pub const ALL: [Self; 13] = [
        Self::Existing,
        Self::Demolished,
        Self::NewWork,
        Self::Cut,
        Self::Layer,
        Self::Visible,
        Self::Edge,
        Self::Hidden,
        Self::Above,
        Self::Centre,
        Self::Hatch,
        Self::Dimension,
        Self::Frame,
    ];

    /// The width of the pen in millimetres.
    pub fn width(self) -> f64 {
        match self {
            Self::Existing => 0.18,
            Self::Demolished => 0.35,
            Self::NewWork => 0.25,
            Self::Cut => 0.5,
            Self::Visible => 0.45,
            Self::Edge => 0.25,
            Self::Hidden => 0.22,
            Self::Layer => 0.18,
            Self::Above | Self::Centre | Self::Hatch | Self::Dimension => 0.13,
            Self::Frame => 0.3,
        }
    }

    /// Lengths of strokes and gaps in millimetres; empty for a full line.
    pub fn pattern(self) -> &'static [f64] {
        match self {
            Self::Hidden | Self::Above | Self::Demolished => &[1.8, 0.9],
            Self::Centre => &[5.0, 0.9, 0.6, 0.9],
            Self::Cut
            | Self::Existing
            | Self::NewWork
            | Self::Layer
            | Self::Visible
            | Self::Edge
            | Self::Hatch
            | Self::Dimension
            | Self::Frame => &[],
        }
    }

    /// Alteration strokes override the usual pen colour on paper and in the window.
    pub fn rgb(self) -> Option<[u8; 3]> {
        match self {
            Self::Existing => Some([106, 106, 106]),
            Self::Demolished => Some([238, 180, 0]),
            Self::NewWork => Some([201, 27, 35]),
            _ => None,
        }
    }

    /// The name of the layer in DXF and of the class in SVG.
    pub fn name(self) -> &'static str {
        match self {
            Self::Existing => "EXISTING",
            Self::Demolished => "DEMOLISHED",
            Self::NewWork => "NEW_WORK",
            Self::Cut => "CUT",
            Self::Layer => "LAYER",
            Self::Visible => "VISIBLE",
            Self::Edge => "EDGE",
            Self::Hidden => "HIDDEN",
            Self::Above => "ABOVE",
            Self::Centre => "CENTRE",
            Self::Hatch => "HATCH",
            Self::Dimension => "DIMENSION",
            Self::Frame => "FRAME",
        }
    }

    /// Whether only plans have such lines, never a part sheet.
    fn is_of_plans(self) -> bool {
        matches!(
            self,
            Self::Cut
                | Self::Layer
                | Self::Edge
                | Self::Above
                | Self::Hatch
                | Self::Existing
                | Self::Demolished
                | Self::NewWork
        )
    }
}

/// How a line that somebody drew runs on.
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum Dash {
    #[default]
    Full,
    Dashed,
    DashDotted,
    Dotted,
}

impl Dash {
    /// Lengths of strokes and gaps in millimetres; empty for a full line.
    pub fn pattern(self) -> &'static [f64] {
        match self {
            Self::Full => &[],
            Self::Dashed => LineKind::Hidden.pattern(),
            Self::DashDotted => LineKind::Centre.pattern(),
            Self::Dotted => &[0.4, 0.8],
        }
    }
}

/// The pen of a line that somebody drew, where it is not that of a [`LineKind`].
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Pen {
    /// In millimetres.
    pub width: f64,
    #[serde(default)]
    pub dash: Dash,
}

/// An open or closed line through two or more points.
#[derive(Debug, Clone, PartialEq)]
pub struct Line {
    pub kind: LineKind,
    /// Decides width and pattern instead of the kind.
    pub pen: Option<Pen>,
    pub points: Vec<DVec2>,
    /// What it belongs to, by its place in [`Sheet::things`].
    pub thing: Option<u32>,
}

/// A filled arrow head or tick with three or four corners.
#[derive(Debug, Clone, PartialEq)]
pub struct Fill {
    pub points: Vec<DVec2>,
    pub thing: Option<u32>,
}

impl Line {
    /// The width of the pen in millimetres.
    pub fn width(&self) -> f64 {
        self.pen.map_or(self.kind.width(), |pen| pen.width)
    }

    /// Lengths of strokes and gaps in millimetres; empty for a full line.
    pub fn pattern(&self) -> &'static [f64] {
        self.pen
            .map_or(self.kind.pattern(), |pen| pen.dash.pattern())
    }
}

/// A grey face that lies under everything else.
#[derive(Debug, Clone, PartialEq)]
pub struct Shade {
    /// Closed outlines. What lies in an even number of them is a hole.
    pub outlines: Vec<Vec<DVec2>>,
    /// The same in pieces without hollows, for programs that fill nothing else.
    pub pieces: Vec<[DVec2; 4]>,
    /// From 0 for black to 1 for white.
    pub grey: f64,
    pub thing: Option<u32>,
}

/// What of a thing that somebody put on a plan does not come out as it was meant.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Oddity {
    /// A field in a text that there is not, or that has nothing to say here.
    Field(String),
    /// Letters that the typeface lacks.
    Letters(String),
    /// A hatching with more lines than a sheet can take.
    Hatching,
}

/// A piece of what fills a cut face.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Area {
    pub corners: [DVec2; 4],
    pub thing: Option<u32>,
}

/// One line of text, level or reading upwards.
#[derive(Debug, Clone, PartialEq)]
pub struct Text {
    /// The start of the base line.
    pub at: DVec2,
    /// Turned by 90 degrees, to be read from the right.
    pub upright: bool,
    /// The height of a capital letter.
    pub height: f64,
    /// The length of the text along its base line.
    pub width: f64,
    pub bold: bool,
    pub content: String,
    pub thing: Option<u32>,
}

impl Text {
    /// The lowest and the highest corner of the box from the base line to the top of the capitals.
    pub fn bounds(&self) -> (DVec2, DVec2) {
        if self.upright {
            (
                self.at - DVec2::new(self.height, 0.0),
                self.at + DVec2::new(0.0, self.width),
            )
        } else {
            (self.at, self.at + DVec2::new(self.width, self.height))
        }
    }
}

/// A logo on the sheet.
#[derive(Debug, Clone, PartialEq)]
pub struct Picture {
    /// The lower left corner.
    pub at: DVec2,
    pub size: DVec2,
    pub logo: Arc<Logo>,
    /// The name of the firm in lines. It stands in its place in a format without pictures.
    pub name: Vec<Text>,
    /// What it belongs to, if somebody put it on a plan. It lies under the plan then.
    pub thing: Option<u32>,
}

/// A finished sheet in paper millimetres. The origin is the lower left corner, Y runs up.
#[derive(Debug, Clone, PartialEq)]
pub struct Sheet {
    pub size: DVec2,
    /// The scale that the sheet names is 1 to this number. At least one of its views is drawn at it.
    pub scale: f64,
    /// Whether something in the title block had to go to make room for the drawing.
    pub is_block_cut: bool,
    /// Whether a long uncut stretch was taken out of the side views.
    pub shortened: bool,
    /// The title for document properties.
    pub title: String,
    /// Who drew it, for document properties; empty if nobody said so.
    pub author: String,
    /// The state of what this sheet shows, see
    /// [`PartRow::fingerprint`](crate::PartRow::fingerprint) and
    /// [`PlanInput::fingerprint`](crate::PlanInput::fingerprint).
    pub fingerprint: String,
    /// How many dimensions, labels and part numbers found no room. The sheet says so too.
    pub omitted: usize,
    /// Those of them that have a name, in the order in which they were tried.
    pub without_room: Vec<NoRoom>,
    /// How many fasteners stand without a label in views that only have one where there is room. The sheet says so too.
    pub unlabelled: usize,
    /// How many rows of the part list found no room.
    pub unlisted: usize,
    /// How many values stand off their dimension line because it is too short or something runs through there.
    pub squeezed: usize,
    /// For each view of a plan, by its name, the [ids](crate::PlanPart::id) of the parts one sees there of which
    /// [`PlanView::placeless`](crate::PlanView::placeless) says that no dimension places them.
    pub placeless: Vec<(String, Vec<u64>)>,
    /// The names of the views in which every part with a dimension stands askew, so that level lengths are drawn shorter
    /// than they are. The sheet says so too.
    pub askew: Vec<String>,
    /// The names of the sections whose line no other view shows, though there is one from outside.
    pub unmarked: Vec<String>,
    /// How many texts of the part list were cut because their column is too narrow.
    pub shortened_texts: usize,
    /// Grey faces under everything else.
    pub shades: Vec<Shade>,
    pub lines: Vec<Line>,
    /// Filled arrow heads and ticks with three or four corners.
    pub fills: Vec<Fill>,
    /// What is filled in cut faces: thin faces in pieces, and dots.
    pub areas: Vec<Area>,
    pub texts: Vec<Text>,
    pub pictures: Vec<Picture>,
    /// What can be chosen on a plan or on the sheet of a part. Other sheets have none.
    pub things: Vec<Thing>,
    /// The views, those of a plan in the order of its input.
    pub views: Vec<SheetView>,
    /// The height that the title block takes, on a plan with the part list, from the frame up.
    pub foot: f64,
    /// How the views of a part stand. Drawn with it again, the sheet comes out the same. Plans have none, see
    /// [`Arrangement::of`](crate::Arrangement::of).
    pub part: Option<PartArrangement>,
    /// The breaks of the arrangement that gave way, all or in part, because something is cut there now.
    pub opened: Vec<(f64, f64)>,
    /// Those that gave way only because the part ends there or before.
    pub passed: Vec<(f64, f64)>,
    /// The keys of the views of a part for which its arrangement has no place. They count among what is
    /// [omitted](Self::omitted).
    pub unplaced: Vec<String>,
    /// Where views were put into each other's way by hand.
    pub clashes: Vec<Clash>,
    /// The changes by hand that found nothing to change, by their place in the list.
    pub asleep: Vec<usize>,
    /// The numbers of what somebody put on a plan that has nothing to measure now.
    pub resting: Vec<u64>,
    /// What of them does not come out as it was meant, by the same numbers.
    pub odd: Vec<(u64, Oddity)>,
    /// And of what lies outside of the piece that its view shows.
    pub outside: Vec<u64>,
}

/// Something that found no room on a plan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NoRoom {
    /// The number of a part.
    Number(String),
    /// The value of a dimension.
    Value(String),
    /// Any other text, such as the label of a bolt.
    Text(String),
}

impl Sheet {
    /// Counts something that found no room.
    pub(crate) fn leave_out(&mut self, what: NoRoom) {
        self.omitted += 1;
        self.without_room.push(what);
    }

    /// An empty sheet.
    pub(crate) fn blank(size: DVec2, scale: f64, title: String, fingerprint: String) -> Self {
        Self {
            size,
            scale,
            is_block_cut: false,
            shortened: false,
            title,
            author: String::new(),
            fingerprint,
            omitted: 0,
            without_room: Vec::new(),
            unlabelled: 0,
            unlisted: 0,
            squeezed: 0,
            placeless: Vec::new(),
            askew: Vec::new(),
            unmarked: Vec::new(),
            shortened_texts: 0,
            shades: Vec::new(),
            lines: Vec::new(),
            fills: Vec::new(),
            areas: Vec::new(),
            texts: Vec::new(),
            pictures: Vec::new(),
            things: Vec::new(),
            views: Vec::new(),
            foot: 0.0,
            part: None,
            opened: Vec::new(),
            passed: Vec::new(),
            unplaced: Vec::new(),
            clashes: Vec::new(),
            asleep: Vec::new(),
            resting: Vec::new(),
            odd: Vec::new(),
            outside: Vec::new(),
        }
    }

    /// Everything that is drawn on another sheet, with all its lengths times `size`.
    pub(crate) fn take(&mut self, other: Self, size: f64) {
        let place = |at: DVec2| at * size;
        let first = u32::try_from(self.things.len()).unwrap_or(u32::MAX);
        let own = |thing: Option<u32>| thing.and_then(|thing| thing.checked_add(first));
        self.omitted += other.omitted;
        self.without_room.extend(other.without_room);
        self.unlabelled += other.unlabelled;
        self.squeezed += other.squeezed;
        self.shades.extend(other.shades.into_iter().map(|shade| {
            let outlines = shade.outlines.into_iter();
            let outlines = outlines.map(|line| line.into_iter().map(place).collect());
            Shade {
                outlines: outlines.collect(),
                pieces: (shade.pieces.into_iter())
                    .map(|corners| corners.map(place))
                    .collect(),
                grey: shade.grey,
                thing: own(shade.thing),
            }
        }));
        self.lines.extend(other.lines.into_iter().map(|mut line| {
            line.points.iter_mut().for_each(|at| *at = place(*at));
            line.thing = own(line.thing);
            line
        }));
        self.fills.extend(other.fills.into_iter().map(|mut fill| {
            fill.points.iter_mut().for_each(|at| *at = place(*at));
            fill.thing = own(fill.thing);
            fill
        }));
        let areas = other.areas.into_iter();
        self.areas.extend(areas.map(|area| Area {
            corners: area.corners.map(place),
            thing: own(area.thing),
        }));
        self.texts.extend(other.texts.into_iter().map(|text| Text {
            at: place(text.at),
            height: text.height * size,
            width: text.width * size,
            thing: own(text.thing),
            ..text
        }));
        self.things
            .extend(other.things.into_iter().map(|thing| Thing {
                within: own(thing.within),
                low: place(thing.low),
                high: place(thing.high),
                moved: place(thing.moved),
                points: thing.points.into_iter().map(place).collect(),
                ..thing
            }));
        self.views.extend(other.views.into_iter().map(|view| {
            SheetView {
                low: place(view.low),
                high: place(view.high),
                scale: view.scale / size,
                pieces: (view.pieces.iter())
                    .map(|own| ViewPiece {
                        at: own.at * size,
                        ..*own
                    })
                    .collect(),
                ..view
            }
        }));
        self.clashes.extend(other.clashes);
        self.asleep.extend(other.asleep);
        self.resting.extend(other.resting);
        self.odd.extend(other.odd);
        self.outside.extend(other.outside);
        let pictures = other.pictures.into_iter();
        self.pictures.extend(pictures.map(|picture| Picture {
            at: place(picture.at),
            size: place(picture.size),
            thing: own(picture.thing),
            ..picture
        }));
    }

    /// The pens that are not those of a kind, the thinnest first, each once.
    pub(crate) fn pens(&self) -> Vec<Pen> {
        let mut pens: Vec<Pen> = self.lines.iter().filter_map(|line| line.pen).collect();
        pens.sort_by(|a, b| a.width.total_cmp(&b.width).then(a.dash.cmp(&b.dash)));
        pens.dedup();
        pens
    }

    /// The kinds of lines a file has to describe. Those only plans have are left out of a sheet
    /// without them.
    pub(crate) fn kinds(&self) -> Vec<LineKind> {
        let is_drawn = |kind: LineKind| {
            kind == LineKind::Hatch && !self.areas.is_empty()
                || (self.lines.iter()).any(|line| line.pen.is_none() && line.kind == kind)
        };
        LineKind::ALL
            .into_iter()
            .filter(|kind| !kind.is_of_plans() || is_drawn(*kind))
            .collect()
    }
}
