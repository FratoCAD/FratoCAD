use frato_geom::DVec3;

use crate::{Color, Note, UnitReport};

/// A layer of the file.
#[derive(Debug, Clone, PartialEq)]
pub struct Layer {
    pub name: String,
    pub color: Color,
    /// False if the layer is switched off or frozen in the file.
    pub visible: bool,
    /// Index into [`Drawing::linetypes`].
    pub linetype: usize,
    /// How many elements of the result lie on it.
    pub count: usize,
    /// What was subtracted from the coordinates of its elements (millimetres):
    /// `file = here + offset`. The same for all layers of a DXF plan, and zero unless a far-away plan
    /// was moved.
    pub offset: DVec3,
}

/// One drawn element with its look. Blocks are already resolved: an inserted block is a number of
/// elements, placed, turned and scaled.
#[derive(Debug, Clone, PartialEq)]
pub struct Entity {
    /// Index into [`Drawing::layers`].
    pub layer: usize,
    /// The colour after "by layer" and "by block" are resolved.
    pub color: Color,
    /// Index into [`Drawing::linetypes`] (0 is continuous).
    pub linetype: usize,
    pub shape: Shape,
}

/// The read drawing. Lengths are millimetres, angles are radians, Z is up; a flat drawing has Z 0.
#[derive(Debug, Clone, PartialEq)]
pub struct Drawing {
    pub layers: Vec<Layer>,
    pub linetypes: Vec<String>,
    pub entities: Vec<Entity>,
    pub units: UnitReport,
    /// Smallest and largest coordinate of the points that mark the elements (ends, corners,
    /// centres and extreme points of circles); a little inside the true box for arcs and splines.
    pub extents: Option<(DVec3, DVec3)>,
    /// The `$ACADVER` of the file, such as `AC1015`; empty for very old files.
    pub version: String,
    /// What was left out or assumed, by kind and count.
    pub notes: Vec<Note>,
}

impl Drawing {
    /// The elements on one layer.
    pub fn on_layer(&self, layer: usize) -> impl Iterator<Item = &Entity> {
        self.entities.iter().filter(move |e| e.layer == layer)
    }

    /// The index of a layer by name, ignoring case as the file format does.
    pub fn layer_index(&self, name: &str) -> Option<usize> {
        self.layers
            .iter()
            .position(|l| l.name.eq_ignore_ascii_case(name))
    }

    /// The name of a line type of an element.
    pub fn linetype_name(&self, index: usize) -> &str {
        self.linetypes
            .get(index)
            .map_or("Continuous", |s| s.as_str())
    }

    /// The release name of the file format version, for display.
    pub fn version_name(&self) -> &'static str {
        match self.version.as_str() {
            "AC1006" => "R10",
            "AC1009" => "R11/R12",
            "AC1012" => "R13",
            "AC1014" => "R14",
            "AC1015" => "2000",
            "AC1018" => "2004",
            "AC1021" => "2007",
            "AC1024" => "2010",
            "AC1027" => "2013",
            "AC1032" => "2018",
            _ => "",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Shape {
    Line(Line),
    Polyline(Polyline),
    Arc(Arc),
    Circle(Circle),
    Ellipse(Ellipse),
    Spline(Spline),
    Point(DVec3),
    Text(Text),
    Hatch(Hatch),
}

impl Shape {
    pub fn kind(&self) -> &'static str {
        match self {
            Shape::Line(_) => "line",
            Shape::Polyline(_) => "polyline",
            Shape::Arc(_) => "arc",
            Shape::Circle(_) => "circle",
            Shape::Ellipse(_) => "ellipse",
            Shape::Spline(_) => "spline",
            Shape::Point(_) => "point",
            Shape::Text(_) => "text",
            Shape::Hatch(_) => "hatch",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Line {
    pub a: DVec3,
    pub b: DVec3,
}

/// A corner of a polyline.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Vertex {
    pub pos: DVec3,
    /// The segment from this corner to the next is an arc: the bulge is tan(sweep / 4), positive
    /// when the arc runs counterclockwise about [`Polyline::normal`], zero for a straight piece.
    pub bulge: f64,
}

/// A chain of straight pieces and arcs.
///
/// In a flat plan the normal is +Z and the bulge is counterclockwise seen from above; a polyline
/// that the file draws mirrored (extrusion direction downwards) is turned the right way up, so
/// the geometry is the same. Only a drawing plane that is neither horizontal keeps another normal.
#[derive(Debug, Clone, PartialEq)]
pub struct Polyline {
    pub vertices: Vec<Vertex>,
    /// The last corner joins the first, with the bulge of the last corner.
    pub closed: bool,
    pub normal: DVec3,
}

/// A circular arc, counterclockwise from `start` to `end`, with its exact centre and radius.
///
/// The angles are measured from `x_axis` about `normal`. In a flat plan `normal` is +Z, `x_axis`
/// is +X, the angles are the usual ones and `start < end <= start + 2 pi` with `start` in
/// `[0, 2 pi)`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Arc {
    pub center: DVec3,
    pub radius: f64,
    pub start: f64,
    pub end: f64,
    pub normal: DVec3,
    pub x_axis: DVec3,
}

impl Arc {
    /// The point at an angle (the same convention as `start` and `end`).
    pub fn point_at(&self, angle: f64) -> DVec3 {
        let y_axis = self.normal.cross(self.x_axis);
        self.center + self.radius * (angle.cos() * self.x_axis + angle.sin() * y_axis)
    }

    pub fn start_point(&self) -> DVec3 {
        self.point_at(self.start)
    }

    pub fn end_point(&self) -> DVec3 {
        self.point_at(self.end)
    }

    /// The angle swept, in (0, 2 pi].
    pub fn sweep(&self) -> f64 {
        self.end - self.start
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Circle {
    pub center: DVec3,
    pub radius: f64,
    pub normal: DVec3,
}

/// An ellipse or part of one. The point at parameter `t` is
/// `center + cos t * major + sin t * minor` with `minor = ratio * (normal x major)`; the parameters
/// run counterclockwise from `start` to `end` (`end <= start + 2 pi`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Ellipse {
    pub center: DVec3,
    /// From the centre to the end of the long axis.
    pub major: DVec3,
    /// Short axis over long axis, in (0, 1].
    pub ratio: f64,
    pub normal: DVec3,
    pub start: f64,
    pub end: f64,
}

impl Ellipse {
    pub fn minor(&self) -> DVec3 {
        self.normal.cross(self.major) * self.ratio
    }

    pub fn point_at(&self, t: f64) -> DVec3 {
        self.center + t.cos() * self.major + t.sin() * self.minor()
    }

    pub fn is_full(&self) -> bool {
        self.end - self.start >= std::f64::consts::TAU - 1e-9
    }
}

/// A B-spline, possibly rational.
#[derive(Debug, Clone, PartialEq)]
pub struct Spline {
    pub degree: usize,
    pub control: Vec<DVec3>,
    /// One per control point, or empty for all 1.
    pub weights: Vec<f64>,
    pub knots: Vec<f64>,
    /// Points the spline was fitted through; drawn instead when the control data are damaged.
    pub fit: Vec<DVec3>,
    pub closed: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Anchor {
    BaselineLeft,
    BaselineCenter,
    BaselineRight,
    BottomLeft,
    BottomCenter,
    BottomRight,
    MiddleLeft,
    MiddleCenter,
    MiddleRight,
    TopLeft,
    TopCenter,
    TopRight,
}

/// A text, plain (formatting codes removed, umlauts decoded). A line break is `\n`.
#[derive(Debug, Clone, PartialEq)]
pub struct Text {
    /// The place the text is attached to, see `anchor`.
    pub position: DVec3,
    pub anchor: Anchor,
    /// Height of a capital letter.
    pub height: f64,
    /// Counterclockwise from the X axis, seen from above.
    pub rotation: f64,
    /// Width of a letter relative to the normal (1 is normal).
    pub width_factor: f64,
    pub content: String,
}

/// A filled area or a pattern; only its outline is read.
#[derive(Debug, Clone, PartialEq)]
pub struct Hatch {
    /// Each loop is its pieces in order (lines, arcs, polylines, ...). An arc is counterclockwise also
    /// where the loop runs the other way; [`Shape::to_paths`] gives the closed outline.
    pub loops: Vec<Vec<Shape>>,
    pub solid: bool,
    pub pattern: String,
}

/// A chain of points made from a curve.
#[derive(Debug, Clone, PartialEq)]
pub struct Path {
    pub points: Vec<DVec3>,
    pub closed: bool,
}

/// A point that the cursor may snap to.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SnapPoint {
    pub position: DVec3,
    pub kind: SnapKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SnapKind {
    End,
    Center,
    Point,
}
