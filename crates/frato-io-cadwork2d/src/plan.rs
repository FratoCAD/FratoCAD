//! From the elements of the file to those of a drawing. Both forms of the file tell the
//! [`Builder`] their views and elements one after the other.

use std::collections::{BTreeMap, BTreeSet};
use std::f64::consts::FRAC_PI_2;

use frato_io_dxf::{
    Anchor, Color, DVec3, Drawing, Entity, Hatch, Layer, Line as Straight, Note, PlanParts, Shape,
    Text as Writing, Unit, UnitBasis, UnitChoice, Vertex,
};

use crate::color::Paint;
use crate::left_out::{LeftOut, What};
use crate::shapes::{arc, bulge, chain, cut_at_gaps};
use crate::text::{Cyrillic, RichText};
use crate::{Options, Plan, View};

/// A coordinate beyond this (millimetres) is not one.
const FAR: f64 = 1e12;
/// Points closer than this (millimetres) are the same point.
const SAME: f64 = 1e-6;
/// Two line types for the plain line: by number, and "as usual".
const SOLID: i32 = 1;
const USUAL: i32 = 999;
/// The number of the pattern that fills an area with its colour.
const FILLED: i32 = 2;

/// A place in the unit of the file, `None` if the element names a point that is not there.
pub(crate) type Place = Option<[f64; 2]>;

/// How a line goes on after a corner.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Step {
    Straight,
    /// Over this point.
    Arc(Place),
    /// Straight but not drawn: the way to a hole in an area and back, or a gap in a line.
    Gap,
    /// Some curve that nobody has seen in a file yet; drawn straight.
    Unknown,
}

pub(crate) struct Line {
    pub(crate) color: Paint,
    /// Of the pattern in the area.
    pub(crate) fill: Paint,
    pub(crate) line_type: i32,
    pub(crate) pattern: i32,
    pub(crate) corners: Vec<(Place, Step)>,
}

pub(crate) struct Text {
    /// Lower left, lower right and upper left corner of the box, along the writing.
    pub(crate) corners: [Place; 3],
    pub(crate) color: Paint,
    pub(crate) width_percent: i32,
    pub(crate) content: String,
}

/// A text with formatting in its frame.
pub(crate) struct Framed {
    /// Upper left and upper right corner and the one below that.
    pub(crate) corners: [Place; 3],
    pub(crate) color: Paint,
    pub(crate) text: RichText,
}

pub(crate) struct Dimension {
    pub(crate) kind: i32,
    pub(crate) points: [Place; 6],
    pub(crate) color: Paint,
}

/// What is known about the file as a whole.
pub(crate) struct Origin {
    pub(crate) version: i32,
    /// Main version of the program that wrote the file.
    pub(crate) program: Option<i32>,
    /// Whether files of this version were tested.
    pub(crate) tested: bool,
    pub(crate) views_known: bool,
    pub(crate) unit: Unit,
    /// False if the unit is no more than likely.
    pub(crate) unit_known: bool,
}

pub(crate) struct Builder {
    max_text: usize,
    /// One millimetre in the unit of the file.
    millimetre: f64,
    views: Vec<View>,
    /// The view that the elements belong to.
    layer: usize,
    line_types: Vec<String>,
    line_type_index: BTreeMap<i32, usize>,
    entities: Vec<Entity>,
    left_out: LeftOut,
}

impl Builder {
    pub(crate) fn new(options: &Options, unit: Unit) -> Self {
        Self {
            max_text: options.limits.max_text,
            millimetre: 1.0 / unit.millimetres(),
            views: Vec::new(),
            layer: 0,
            line_types: vec!["Continuous".to_owned()],
            line_type_index: BTreeMap::from([(SOLID, 0), (USUAL, 0)]),
            entities: Vec::new(),
            left_out: LeftOut::default(),
        }
    }

    /// Adds a view; the elements that follow belong to it.
    pub(crate) fn add_view(&mut self, view: View) {
        self.layer = self.views.len();
        self.views.push(view);
    }

    /// The elements that follow belong to the view with this index.
    pub(crate) fn turn_to(&mut self, view: usize) {
        self.layer = view;
    }

    pub(crate) fn leave_out(&mut self, what: What, count: usize) {
        self.left_out.add(what, count);
    }

    /// The drawing, with a layer for each view that shows something.
    pub(crate) fn finish(
        mut self,
        origin: &Origin,
        options: &Options,
        preview: Option<Vec<u8>>,
    ) -> Plan {
        self.read_cyrillic();
        let used: BTreeSet<usize> = self.entities.iter().map(|e| e.layer).collect();
        let index: BTreeMap<usize, usize> = used.iter().copied().zip(0..).collect();
        for entity in &mut self.entities {
            entity.layer = index.get(&entity.layer).copied().unwrap_or(0);
        }
        let views = self.views.into_iter().enumerate();
        let views: Vec<View> = views
            .filter(|(at, _)| used.contains(at))
            .map(|(_, view)| view)
            .collect();
        let mut names = BTreeSet::new();
        let layers = views.iter().map(|view| {
            let mut name = view.title();
            if !names.insert(name.to_lowercase()) {
                name = format!("{name} ({})", view.number);
            }
            Layer {
                name,
                color: Color::WHITE,
                visible: true,
                linetype: 0,
                count: 0,
                offset: DVec3::ZERO,
            }
        });
        // Views of different scales lie side by side on the paper but far apart in true size, a map
        // kilometres from the house. So each scale gets an origin of its own.
        let mut scales = BTreeMap::new();
        let sheets = views.iter().map(|view| {
            let next = scales.len();
            *scales.entry(view.scale.map(f64::to_bits)).or_insert(next)
        });
        let sheets = sheets.collect();

        let program = origin.program.map_or(String::new(), |p| format!(" {p}"));
        let mut notes = origin_notes(origin);
        notes.extend(self.left_out.into_notes());
        let parts = PlanParts {
            layers: layers.collect(),
            sheets,
            linetypes: self.line_types,
            entities: self.entities,
            declared: Some(origin.unit),
            metric: Some(true),
            version: format!("cadwork{program} 2D ({})", origin.version),
            notes,
        };
        let mut drawing =
            Drawing::from_parts(parts, UnitChoice::Fixed(origin.unit), options.origin);
        // For the same reason the size of the whole says nothing about the unit.
        if let Some(warning) = drawing.units.warning.take() {
            drawing.notes.retain(|note| *note != warning);
        }
        (drawing.units.extent_units, drawing.units.extent_mm) = (None, None);
        drawing.units.basis = UnitBasis::Declared;
        if !origin.unit_known {
            drawing.units.basis = UnitBasis::Guessed;
            drawing.units.warning = Some(unit_note(origin.unit));
        }
        Plan {
            drawing,
            views,
            preview,
        }
    }

    /// Gives names and texts that were misread as Western letters their Cyrillic ones.
    fn read_cyrillic(&mut self) {
        let texts = self.entities.iter_mut().filter_map(|e| match &mut e.shape {
            Shape::Text(text) => Some(&mut text.content),
            _ => None,
        });
        let names = self.views.iter_mut().map(|view| &mut view.name);
        let mut all: Vec<&mut String> = names.chain(texts).collect();
        let mut cyrillic = Cyrillic::default();
        for text in &all {
            cyrillic.look_at(text);
        }
        for text in &mut all {
            if let Some(read) = cyrillic.read(text) {
                **text = read;
            }
        }
    }

    fn push(&mut self, shape: Shape, color: Color, line_type: i32) {
        let linetype = *self.line_type_index.entry(line_type).or_insert_with(|| {
            self.line_types.push(format!("cadwork {line_type}"));
            self.line_types.len() - 1
        });
        self.entities.push(Entity {
            layer: self.layer,
            color,
            linetype,
            shape,
        });
    }

    fn color(&mut self, paint: Paint) -> Color {
        paint.color().unwrap_or_else(|| {
            self.left_out.unknown_color(paint.number);
            Color::WHITE
        })
    }

    /// The height that points of a view from a 3D model still have is dropped: the plan is flat.
    fn point(&self, place: Place) -> Option<DVec3> {
        let [x, y] = place?;
        let far = FAR * self.millimetre;
        (x.abs() <= far && y.abs() <= far).then(|| DVec3::new(x, y, 0.0))
    }

    pub(crate) fn mark(&mut self, at: Place, color: Paint) {
        match self.point(at) {
            Some(at) => {
                let color = self.color(color);
                self.push(Shape::Point(at), color, SOLID);
            }
            None => self.left_out.add(What::Unreadable, 1),
        }
    }

    pub(crate) fn line(&mut self, line: &Line) {
        let Some(corners) = self.corners(line).filter(|c| !c.is_empty()) else {
            return self.left_out.add(What::Unreadable, 1);
        };
        let unknown = line
            .corners
            .iter()
            .filter(|(_, step)| *step == Step::Unknown);
        self.left_out.add(What::Curve, unknown.count());
        let same = SAME * self.millimetre;
        let runs = cut_at_gaps(corners, same).into_iter();
        let shapes: Vec<Shape> = runs.filter_map(|run| chain(run, same)).collect();
        // 0 and 1 are "no pattern".
        if line.pattern > 1 {
            let areas = shapes.iter().filter(|shape| match shape {
                Shape::Circle(_) => true,
                Shape::Polyline(p) => p.closed,
                _ => false,
            });
            let loops: Vec<Vec<Shape>> = areas.map(|area| vec![area.clone()]).collect();
            if !loops.is_empty() {
                let hatch = Shape::Hatch(Hatch {
                    loops,
                    solid: line.pattern == FILLED,
                    pattern: format!("cadwork {}", line.pattern),
                });
                let color = self.color(line.fill);
                self.push(hatch, color, SOLID);
            }
        }
        let color = self.color(line.color);
        for shape in shapes {
            self.push(shape, color, line.line_type);
        }
    }

    /// The corners of a line, each with whether the piece after it is a gap.
    fn corners(&self, line: &Line) -> Option<Vec<(Vertex, bool)>> {
        let corners = line
            .corners
            .iter()
            .map(|&(place, step)| Some((self.point(place)?, step)))
            .collect::<Option<Vec<_>>>()?;
        let mut next = corners.iter().skip(1);
        corners
            .iter()
            .map(|&(pos, step)| {
                let bulge = match (step, next.next()) {
                    (Step::Arc(on), Some(&(end, _))) => bulge(pos, self.point(on)?, end),
                    _ => 0.0,
                };
                Some((Vertex { pos, bulge }, step == Step::Gap))
            })
            .collect()
    }

    pub(crate) fn dimension(&mut self, dimension: &Dimension) {
        // For a length and an angle: the measured points, the ends of the dimension line, and
        // where the two extension lines begin.
        let [first, _, start, end, from_start, from_end] =
            dimension.points.map(|place| self.point(place));
        let straight =
            |a: Option<DVec3>, b: Option<DVec3>| Some(Shape::Line(Straight { a: a?, b: b? }));
        let extension = straight(from_start, start);
        let other = straight(from_end, end);
        let shapes = match dimension.kind {
            1 => vec![straight(start, end), extension, other],
            3 => vec![angle(first, start, end), extension, other],
            // A level: a line from the place to its mark.
            4 => vec![straight(from_start, from_end)],
            _ => return self.left_out.add(What::DimensionKind, 1),
        };
        if shapes.first().is_none_or(Option::is_none) {
            return self.left_out.add(What::Unreadable, 1);
        }
        self.left_out.add(What::DimensionEnds, 1);
        let color = self.color(dimension.color);
        for shape in shapes.into_iter().flatten() {
            // An extension line without length is one that is not there.
            let empty =
                matches!(&shape, Shape::Line(l) if l.a.distance(l.b) <= SAME * self.millimetre);
            if !empty {
                self.push(shape, color, SOLID);
            }
        }
    }

    pub(crate) fn text(&mut self, text: Text) {
        if text.content.is_empty() {
            return;
        }
        let [Some(position), Some(right), Some(top)] = text.corners.map(|place| self.point(place))
        else {
            return self.left_out.add(What::Unreadable, 1);
        };
        let (along, up) = (right - position, top - position);
        let rotation = if along.length() > SAME * self.millimetre {
            along.y.atan2(along.x)
        } else {
            up.y.atan2(up.x) - FRAC_PI_2
        };
        let width = f64::from(text.width_percent) / 100.0;
        let writing = Writing {
            position,
            anchor: Anchor::BaselineLeft,
            height: up.length(),
            rotation,
            width_factor: if width > 0.0 { width } else { 1.0 },
            content: text.content,
        };
        let color = self.color(text.color);
        self.write(writing, color);
    }

    pub(crate) fn framed(&mut self, framed: Framed) {
        let text = framed.text;
        if text.content.is_empty() {
            return self.left_out.add(What::EmptyFrame, 1);
        }
        let [Some(position), Some(right), Some(below)] =
            framed.corners.map(|place| self.point(place))
        else {
            return self.left_out.add(What::Unreadable, 1);
        };
        let along = right - position;
        let scale = self.views.get(self.layer).and_then(|view| view.scale);
        // Eight size units are one millimetre of capital letter on paper. The frame is twice as
        // high as the letter.
        let height = match (text.size, scale) {
            (Some(size), Some(scale)) => size / 8.0 * self.millimetre / scale,
            _ => 0.5 * right.distance(below),
        };
        let writing = Writing {
            position,
            anchor: Anchor::TopLeft,
            height,
            rotation: along.y.atan2(along.x),
            width_factor: 1.0,
            content: text.content,
        };
        // The colour of the record is that of the frame.
        let own = text.color.map(Paint::number).filter(|own| !own.is_none());
        let color = self.color(own.unwrap_or(framed.color));
        self.write(writing, color);
    }

    fn write(&mut self, mut writing: Writing, color: Color) {
        if let Some((end, _)) = writing.content.char_indices().nth(self.max_text) {
            writing.content.truncate(end);
            self.left_out.add(What::TextCut, 1);
        }
        self.push(Shape::Text(writing), color, SOLID);
    }
}

fn origin_notes(origin: &Origin) -> Vec<Note> {
    let mut notes = Vec::new();
    let version = origin.version;
    if !origin.tested {
        notes.push(Note::new(
            format!(
                "The file has version {version}, which has not been tested yet. Please check the \
                 plan."
            ),
            format!(
                "Die Datei hat die Version {version}, die noch nicht erprobt ist. Bitte den Plan \
                 prüfen."
            ),
        ));
    }
    if !origin.unit_known {
        notes.push(unit_note(origin.unit));
    }
    if !origin.views_known {
        notes.push(Note::new(
            "The views and their scales could not be read; everything lies on one layer.",
            "Die Ansichten und ihre Maßstäbe waren nicht lesbar; alles liegt auf einer Ebene.",
        ));
    }
    notes
}

fn unit_note(assumed: Unit) -> Note {
    let (en, de) = match assumed {
        Unit::Metre => ("metres", "Meter"),
        _ => ("millimetres", "Millimeter"),
    };
    Note::new(
        format!(
            "The file does not say in which unit it is drawn; {en} were assumed. Please check a \
             length."
        ),
        format!(
            "Die Datei sagt nicht, in welcher Einheit sie gezeichnet ist; angenommen sind {de}. \
             Bitte ein Maß prüfen."
        ),
    )
}

/// The arc of an angle about its corner, the short way round.
fn angle(corner: Option<DVec3>, start: Option<DVec3>, end: Option<DVec3>) -> Option<Shape> {
    let (corner, start, end) = (corner?, start?, end?);
    let (u, v) = (start - corner, end - corner);
    let cross = u.x * v.y - u.y * v.x;
    let sweep = cross.atan2(u.dot(v));
    if sweep == 0.0 || u.length() <= 1e-9 {
        return None;
    }
    Some(Shape::Arc(arc(start, end, (sweep / 4.0).tan())))
}
