//! Curves and surfaces from their records, in millimetres.

use std::f64::consts::TAU;

use frato_geom::brep::{Curve, SplineCurve, SplineSurface, Surface};
use frato_geom::{DVec3, Frame};

use crate::stream::{Record, Stream};
use crate::token::Token;

/// Why something cannot be taken over.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Problem {
    /// The data contradicts itself or is not there.
    Damaged,
    /// The body lies mirrored or distorted in the model.
    Distorted,
    /// A shape this crate does not know, by its name in the stream.
    Shape(String),
}

pub(crate) type Found<T> = std::result::Result<T, Problem>;

impl Problem {
    pub fn shape(name: &[u8]) -> Self {
        let letters = name
            .iter()
            .filter(|byte| byte.is_ascii_alphanumeric() || **byte == b'_');
        Self::Shape(letters.take(40).map(|byte| char::from(*byte)).collect())
    }
}

/// Where a body lies: turned, scaled evenly and moved. The scale includes the unit of the stream.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Placement {
    pub x: DVec3,
    pub y: DVec3,
    pub z: DVec3,
    /// In millimetres.
    pub origin: DVec3,
    pub scale: f64,
}

impl Placement {
    fn direction(&self, v: DVec3) -> DVec3 {
        self.x * v.x + self.y * v.y + self.z * v.z
    }

    pub fn point(&self, p: DVec3) -> DVec3 {
        self.origin + self.direction(p) * self.scale
    }

    /// A frame around `axis`.
    fn frame(&self, origin: DVec3, axis: DVec3, x: DVec3) -> Found<Frame> {
        let (axis, x) = (self.direction(axis), self.direction(x));
        Frame::new(self.point(origin), x, axis.cross(x)).map_err(|_| Problem::Damaged)
    }

    fn length(&self, length: f64) -> Found<f64> {
        let length = length * self.scale;
        if length > 0.0 && length.is_finite() {
            Ok(length)
        } else {
            Err(Problem::Damaged)
        }
    }
}

/// The fields of a record, read one after the other.
pub(crate) struct Fields<'a> {
    tokens: Vec<Token<'a>>,
    at: usize,
}

impl<'a> Fields<'a> {
    /// Starts behind the fields that every record has: attributes, one or two numbers and mostly the
    /// history, which a `transform` does not have.
    pub fn of(stream: &Stream<'a>, segment: usize, record: &Record) -> Found<Self> {
        let tokens = stream.fields(segment, record).ok_or(Problem::Damaged)?;
        let numbers = tokens
            .iter()
            .skip(1)
            .take_while(|token| matches!(token, Token::Int(_)))
            .count();
        let history = matches!(tokens.get(numbers + 1), Some(Token::Ref(_)));
        let at = 1 + numbers + usize::from(numbers > 0 && history);
        Ok(Self { tokens, at })
    }

    pub fn attributes(&self) -> Option<u32> {
        match self.tokens.first() {
            Some(Token::Ref(attributes)) => *attributes,
            _ => None,
        }
    }

    /// Every field from the start, for attributes, which begin in a way of their own.
    pub fn all(&self) -> &[Token<'a>] {
        &self.tokens
    }

    fn rest(&self) -> &[Token<'a>] {
        self.tokens.get(self.at..).unwrap_or_default()
    }

    /// The records named in the fields.
    pub fn refs(&self) -> Vec<Option<u32>> {
        let refs = self.rest().iter().filter_map(|token| match token {
            Token::Ref(record) => Some(*record),
            _ => None,
        });
        refs.collect()
    }

    pub fn reals(&self) -> Vec<f64> {
        let mut reals = Vec::new();
        for token in self.rest() {
            match token {
                Token::Real(value) => reals.push(*value),
                Token::Triple(value) => reals.extend(value.to_array()),
                _ => {}
            }
        }
        reals
    }

    pub fn first_bool(&self) -> Found<bool> {
        let found = self.rest().iter().find_map(|token| match token {
            Token::Bool(value) => Some(*value),
            _ => None,
        });
        found.ok_or(Problem::Damaged)
    }

    fn next(&mut self) -> Found<Token<'a>> {
        let token = self.tokens.get(self.at).copied().ok_or(Problem::Damaged)?;
        self.at += 1;
        Ok(token)
    }

    pub fn triple(&mut self) -> Found<DVec3> {
        match self.next()? {
            Token::Triple(value) => Ok(value),
            _ => Err(Problem::Damaged),
        }
    }

    fn real(&mut self) -> Found<f64> {
        match self.next()? {
            Token::Real(value) => Ok(value),
            _ => Err(Problem::Damaged),
        }
    }

    fn bool(&mut self) -> Found<bool> {
        match self.next()? {
            Token::Bool(value) => Ok(value),
            _ => Err(Problem::Damaged),
        }
    }

    fn count(&mut self) -> Found<usize> {
        match self.next()? {
            Token::Int(value) => usize::try_from(value).map_err(|_| Problem::Damaged),
            _ => Err(Problem::Damaged),
        }
    }

    /// Steps over the used part of a parameter: two ends, each `true` and a number or `false` for
    /// "open". The edges say it again.
    fn interval(&mut self) -> Found<()> {
        for _ in 0..2 {
            if self.bool()? {
                self.real()?;
            }
        }
        Ok(())
    }
}

/// A surface, and whether the normal of the record is the opposite of the one [`Surface`] has.
pub(crate) fn surface(
    stream: &Stream,
    segment: usize,
    record: &Record,
    place: &Placement,
) -> Found<(Surface, bool)> {
    let mut fields = Fields::of(stream, segment, record)?;
    match record.kind {
        b"plane" => {
            let (origin, normal, u) = (fields.triple()?, fields.triple()?, fields.triple()?);
            Ok((Surface::Plane(place.frame(origin, normal, u)?), false))
        }
        b"cone" => cone(&mut fields, place),
        b"sphere" => {
            // A negative radius stands for a normal that points to the centre.
            let (centre, radius) = (fields.triple()?, fields.real()?);
            let (x, axis) = (fields.triple()?, fields.triple()?);
            let sphere = Surface::Sphere {
                frame: place.frame(centre, axis, x)?,
                radius: place.length(radius.abs())?,
            };
            Ok((sphere, radius < 0.0))
        }
        b"torus" => {
            let (centre, axis) = (fields.triple()?, fields.triple()?);
            let (major, minor) = (fields.real()?, fields.real()?);
            let x = fields.triple()?;
            // One that reaches its own axis has no hole and would need its spline form.
            if major <= minor.abs() {
                return Err(Problem::shape(record.kind));
            }
            let torus = Surface::Torus {
                frame: place.frame(centre, axis, x)?,
                major: place.length(major)?,
                minor: place.length(minor.abs())?,
            };
            Ok((torus, minor < 0.0))
        }
        b"spline" => {
            let reversed = fields.bool()?;
            let spline = spline_surface(&mut group(stream, &mut fields)?, place)?;
            Ok((Surface::Spline(spline), reversed))
        }
        other => Err(Problem::shape(other)),
    }
}

/// Cylinders and cones: the base circle, then sine and cosine of the half angle. The radius grows
/// along the axis by their quotient; with a negative cosine the normal points to the axis.
fn cone(fields: &mut Fields, place: &Placement) -> Found<(Surface, bool)> {
    let (centre, axis, major) = (fields.triple()?, fields.triple()?, fields.triple()?);
    let ratio = fields.real()?;
    fields.interval()?;
    let (sine, cosine) = (fields.real()?, fields.real()?);
    if (ratio - 1.0).abs() > 1e-9 {
        return Err(Problem::shape(b"elliptical_cone"));
    }
    let frame = place.frame(centre, axis, major)?;
    let radius = place.length(major.length())?;
    let surface = if sine.abs() < 1e-12 {
        Surface::Cylinder { frame, radius }
    } else {
        Surface::Cone {
            frame,
            radius,
            half_angle: (sine * cosine.signum()).atan2(cosine.abs()),
        }
    };
    Ok((surface, cosine < 0.0))
}

/// A curve, and whether it runs against its record.
pub(crate) fn curve(
    stream: &Stream,
    segment: usize,
    record: &Record,
    place: &Placement,
) -> Found<(Curve, bool)> {
    let mut fields = Fields::of(stream, segment, record)?;
    match record.kind {
        b"straight" => {
            let (origin, direction) = (fields.triple()?, fields.triple()?);
            // Newer streams have a unit vector here and its length behind it.
            let length = fields.real().unwrap_or(1.0);
            let line = Curve::Line {
                origin: place.point(origin),
                direction: place.direction(direction) * (length * place.scale),
            };
            Ok((line, false))
        }
        b"ellipse" => {
            let (centre, axis, major) = (fields.triple()?, fields.triple()?, fields.triple()?);
            let ratio = fields.real()?;
            let frame = place.frame(centre, axis, major)?;
            let radius = place.length(major.length())?;
            let curve = if (ratio - 1.0).abs() < 1e-12 {
                Curve::Circle { frame, radius }
            } else {
                Curve::Ellipse {
                    frame,
                    radii: [radius, place.length(major.length() * ratio)?],
                }
            };
            Ok((curve, false))
        }
        b"intcurve" => {
            let reversed = fields.bool()?;
            let spline = spline_curve(&mut group(stream, &mut fields)?, place)?;
            Ok((Curve::Spline(spline), reversed))
        }
        other => Err(Problem::shape(other)),
    }
}

/// Where a point lies on a curve; `None` for a spline.
pub(crate) fn parameter(curve: &Curve, point: DVec3) -> Option<f64> {
    let angle = |frame: &Frame, x: f64, y: f64| {
        let local = frame.point_to_local(point);
        (local.y / y).atan2(local.x / x)
    };
    match curve {
        Curve::Line { origin, direction } => {
            Some((point - *origin).dot(*direction) / direction.length_squared())
        }
        Curve::Circle { frame, radius } => Some(angle(frame, *radius, *radius)),
        Curve::Ellipse { frame, radii } => Some(angle(frame, radii[0], radii[1])),
        Curve::Spline(_) => None,
    }
}

/// The parameter `end`, a turn later if a round curve would otherwise not run on from `start`.
pub(crate) fn onwards(curve: &Curve, start: f64, end: f64) -> f64 {
    match curve {
        Curve::Circle { .. } | Curve::Ellipse { .. } if end <= start + 1e-9 => end + TAU,
        _ => end,
    }
}

/// The group in braces that comes next. It may stand somewhere else in the stream, with only its
/// number here.
fn group<'a>(stream: &Stream<'a>, fields: &mut Fields<'a>) -> Found<Fields<'a>> {
    if fields.next()? != Token::Open {
        return Err(Problem::Damaged);
    }
    let Some(Token::Name { text, .. }) = fields.rest().first() else {
        return Err(Problem::Damaged);
    };
    let tokens = if *text == b"ref" {
        fields.next()?;
        stream.group(fields.count()?).ok_or(Problem::Damaged)?
    } else {
        fields.rest().to_vec()
    };
    Ok(Fields { tokens, at: 0 })
}

/// Goes to the first spline of a group; `true` if it has weights. All kinds of curves that are
/// stored as splines have the curve itself first.
fn find_spline(fields: &mut Fields) -> Found<bool> {
    let kind = match fields.next()? {
        Token::Name { text, .. } => text,
        _ => return Err(Problem::Damaged),
    };
    loop {
        match fields.next()? {
            Token::Name { text: b"nubs", .. } => return Ok(false),
            Token::Name { text: b"nurbs", .. } => return Ok(true),
            Token::Name {
                text: b"nullbs", ..
            }
            | Token::Close => return Err(Problem::shape(kind)),
            _ => {}
        }
    }
}

fn spline_curve(fields: &mut Fields, place: &Placement) -> Found<SplineCurve> {
    let rational = find_spline(fields)?;
    let degree = fields.count()?;
    fields.count()?; // open, closed or periodic; the points say it as well
    let stops = fields.count()?;
    let (knots, count) = knots(fields, stops, degree)?;
    let (points, weights) = points(fields, count, rational, place)?;
    Ok(SplineCurve {
        degree,
        knots,
        points,
        weights,
    })
}

fn spline_surface(fields: &mut Fields, place: &Placement) -> Found<SplineSurface> {
    // Other kinds are given by a rule, and the first spline in them is something else.
    match fields.rest().first() {
        Some(Token::Name { text, .. }) if !matches!(*text, b"exactsur" | b"exact_spl_sur") => {
            return Err(Problem::shape(text));
        }
        _ => {}
    }
    let rational = find_spline(fields)?;
    let degrees = [fields.count()?, fields.count()?];
    if matches!(fields.rest().first(), Some(Token::Name { .. })) {
        fields.next()?; // which directions have weights
    }
    for _ in 0..4 {
        fields.count()?; // for each direction: closed or not, and with a pole or not
    }
    let stops = [fields.count()?, fields.count()?];
    let (u_knots, u_count) = knots(fields, stops[0], degrees[0])?;
    let (v_knots, v_count) = knots(fields, stops[1], degrees[1])?;
    let total = u_count.checked_mul(v_count).ok_or(Problem::Damaged)?;
    let (points, weights) = points(fields, total, rational, place)?;
    Ok(SplineSurface {
        degrees,
        knots: [u_knots, v_knots],
        points: by_u(&points, u_count),
        weights: weights.map(|weights| by_u(&weights, u_count)),
    })
}

/// The stream runs through U first; the result has one list for each step along U.
fn by_u<T: Copy>(values: &[T], u_count: usize) -> Vec<Vec<T>> {
    (0..u_count)
        .map(|u| values.iter().skip(u).step_by(u_count).copied().collect())
        .collect()
}

/// Knots, each with how often it counts, and how many points that makes. The stream leaves out one
/// of the knots at each end.
fn knots(fields: &mut Fields, stops: usize, degree: usize) -> Found<(Vec<f64>, usize)> {
    const MOST_DEGREE: usize = 25;
    if stops < 2 || !(1..=MOST_DEGREE).contains(&degree) || stops > fields.rest().len() / 2 {
        return Err(Problem::Damaged);
    }
    let mut knots = Vec::new();
    for stop in 0..stops {
        let (value, mut times) = (fields.real()?, fields.count()?);
        if !(1..=degree).contains(&times) || knots.last().is_some_and(|last| *last >= value) {
            return Err(Problem::Damaged);
        }
        if stop == 0 || stop + 1 == stops {
            times += 1;
        }
        knots.extend(std::iter::repeat_n(value, times));
    }
    let count = knots
        .len()
        .checked_sub(degree + 1)
        .ok_or(Problem::Damaged)?;
    if count <= degree {
        return Err(Problem::Damaged);
    }
    Ok((knots, count))
}

type Points = (Vec<DVec3>, Option<Vec<f64>>);

fn points(fields: &mut Fields, count: usize, rational: bool, place: &Placement) -> Found<Points> {
    let numbers = if rational { 4 } else { 3 };
    if count.saturating_mul(numbers) > fields.rest().len() {
        return Err(Problem::Damaged);
    }
    let mut points = Vec::with_capacity(count);
    let mut weights = Vec::new();
    for _ in 0..count {
        let point = DVec3::new(fields.real()?, fields.real()?, fields.real()?);
        points.push(place.point(point));
        if rational {
            let weight = fields.real()?;
            if weight <= 0.0 {
                return Err(Problem::Damaged);
            }
            weights.push(weight);
        }
    }
    Ok((points, rational.then_some(weights)))
}
