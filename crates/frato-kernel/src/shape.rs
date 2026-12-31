//! Bodies from shape descriptions, and moving bodies.

use cad_values::{Loop2, Plane, Region2, Vec2};
use frato_geom::{Aabb, DVec2, DVec3, Frame, Region, Shape, positive};
use solidcore_ops::body::{Contract, make_box, make_cylinder};
use solidcore_ops::boolean::{BooleanOp, boolean_with};
use solidcore_ops::prism::extrude_planar_regions;
use solidcore_ops::sweep::{Curve, DraftCorner, extrude};
use solidcore_ops::{Body, SolidTest};

use crate::brep;
use crate::error::failed;
use crate::{KernelError, Result};

/// In millimetres. Below a few times its tolerance of 1e-5 mm the kernel returns bodies with
/// missing corners or without faces, and no error.
const SMALLEST: f64 = 1e-3;
/// In millimetres. Up to here a coordinate resolves the kernel's tolerance several thousand times.
pub(crate) const LARGEST: f64 = 1e7;
/// The sine of the least turn at a corner of an outline that takes the quick way, and its shortest edge
/// in millimetres. What is flatter or shorter may be no corner at all for the kernel.
const LEAST_TURN: f64 = 1e-4;
const LEAST_EDGE: f64 = 0.1;

pub(crate) fn body(shape: &Shape) -> Result<Body> {
    let body = match shape {
        Shape::Block { size, .. } => {
            let size = [
                dimension(size.x, "length")?,
                dimension(size.y, "width")?,
                dimension(size.z, "height")?,
            ];
            make_box([0.0; 3], size)
        }
        Shape::Prism { region, height, .. } => Ok(prism(region, dimension(*height, "height")?)?),
        Shape::Cylinder { radius, height, .. } => {
            let radius = dimension(*radius, "radius")?;
            let height = dimension(*height, "height")?;
            make_cylinder([0.0; 3], radius, height)
        }
        Shape::Body { brep, frame } => {
            let body = brep::body(brep)?;
            place(&body, frame)?;
            return Ok(body);
        }
    }
    .map_err(failed("building the shape"))?;
    place(&body, shape.frame())?;
    Ok(body)
}

/// The kernel's own way for a flat outline finds out first what the outline encloses, which takes longer
/// than most cuts. An outline without holes needs none of that.
fn prism(region: &Region, height: f64) -> Result<Body> {
    let doing = "building the shape";
    let whole = profile(region)?;
    if region.holes().is_empty() {
        if let Some((low, size)) = rectangle(region.outer()) {
            let size = [size.x, size.y, height];
            return make_box([low.x, low.y, 0.0], size).map_err(failed(doing));
        }
        if let Some(body) = swept(region.outer(), height) {
            return Ok(body);
        }
    }
    extrude_planar_regions(&Plane::XY, &[whole], 0.0, height).map_err(failed(doing))
}

/// The least corner and the size of an outline that is a rectangle along the axes.
fn rectangle(corners: &[DVec2]) -> Option<(DVec2, DVec2)> {
    let [a, b, c, d] = *corners else {
        return None;
    };
    let along_x = a.y == b.y && b.x == c.x && c.y == d.y && d.x == a.x;
    let along_y = a.x == b.x && b.y == c.y && c.x == d.x && d.y == a.y;
    let (low, size) = (a.min(c), (c - a).abs());
    ((along_x || along_y) && size.min_element() >= SMALLEST).then_some((low, size))
}

/// The outline moved up by `height`. `None` if a corner is hardly one or if what comes of it is not
/// proved to be the prism with a face on every edge.
fn swept(corners: &[DVec2], height: f64) -> Option<Body> {
    let next = || corners.iter().cycle().skip(1);
    let edges = || corners.iter().zip(next()).map(|(a, b)| b - a);
    let is_clear = |(one, two): (DVec2, DVec2)| {
        let turn = one.perp_dot(two).abs();
        one.length() >= LEAST_EDGE && turn >= LEAST_TURN * one.length() * two.length()
    };
    if !edges().zip(edges().cycle().skip(1)).all(is_clear) {
        return None;
    }
    let lines: Vec<_> = corners
        .iter()
        .zip(next())
        .map(|(a, b)| Curve::Line {
            start: [a.x, a.y, 0.0],
            end: [b.x, b.y, 0.0],
        })
        .collect();
    let corner = DraftCorner::Curvature;
    let body = extrude(&lines, [0.0, 0.0, 1.0], height, 0.0, corner, true).ok()?;
    let sides = corners.len();
    let is_prism = body.counts().ok()? == [sides + 2, 3 * sides, 2 * sides];
    (is_prism && body.check_solid().is_ok()).then_some(body)
}

/// Moves a body given in `frame` into the world.
pub(crate) fn place(body: &Body, frame: &Frame) -> Result<()> {
    if *frame == Frame::WORLD {
        return Ok(());
    }
    body.transform(&matrix(frame)?)
        .map_err(failed("moving the solid"))
}

pub(crate) fn bounds(body: &Body) -> Result<Aabb> {
    let (min, max) = body.bounds().map_err(failed("measuring the extent"))?;
    Ok(Aabb {
        min: min.into(),
        max: max.into(),
    })
}

/// What an operation on two bodies leaves, checked, or `None` if that is nothing.
///
/// SolidCore keeps a plane twice, as a point with two directions and as a patch. Its check compares
/// the two at the corners of what is left and allows for less rounding the nearer a corner is to the
/// origin of the world. On a face of some metres that passes there it refuses a sound result. A new
/// body from the same faces has patches that end at their corners, where nothing is rounded.
pub(crate) fn combined(
    first: &Body,
    second: &Body,
    how: BooleanOp,
    doing: &'static str,
) -> Result<Option<Body>> {
    let (one, two) = (copy(first)?, copy(second)?);
    let error = match boolean_with(one, two, how, Contract::Proved) {
        Err(error) if error.not_solid_test() == Some(SolidTest::Invalid) => failed(doing)(error),
        made => return made.map_err(failed(doing)),
    };
    let Ok(Some(refused)) = closed(first, second, how, doing) else {
        return Err(error);
    };
    let again = remade(&refused, doing)?;
    again.check_solid().map_err(failed(doing))?;
    Ok(Some(again))
}

/// A new body from the same faces.
pub(crate) fn remade(body: &Body, doing: &'static str) -> Result<Body> {
    let (record, _) = body.to_record().map_err(failed(doing))?;
    Ok(Body::from_record(&record, true).map_err(failed(doing))?.0)
}

/// The same without the proof that it is sound: only for a step whose end is proved.
pub(crate) fn closed(
    first: &Body,
    second: &Body,
    how: BooleanOp,
    doing: &'static str,
) -> Result<Option<Body>> {
    boolean_with(copy(first)?, copy(second)?, how, Contract::Closed).map_err(failed(doing))
}

fn copy(body: &Body) -> Result<Body> {
    body.copy().map_err(failed("copying the solid"))
}

/// SolidCore multiplies a row vector by the matrix, so the axes are rows and the origin comes last.
fn matrix(frame: &Frame) -> Result<[[f64; 4]; 4]> {
    // A frame read from a file may be off square by more than the kernel takes for a pure turn.
    let frame = Frame::new(frame.origin(), frame.x(), frame.y())?;
    if frame.origin().abs().max_element() > LARGEST {
        return Err(KernelError::OutOfRange("distance from the origin"));
    }
    let row = |vector: DVec3, last: f64| [vector.x, vector.y, vector.z, last];
    Ok([
        row(frame.x(), 0.0),
        row(frame.y(), 0.0),
        row(frame.z(), 0.0),
        row(frame.origin(), 1.0),
    ])
}

fn dimension(value: f64, name: &'static str) -> Result<f64> {
    if (SMALLEST..=LARGEST).contains(&positive(value, name)?) {
        Ok(value)
    } else {
        Err(KernelError::OutOfRange(name))
    }
}

fn profile(region: &Region) -> Result<Region2> {
    let mut corners = region.outer().iter().chain(region.holes().iter().flatten());
    if corners.any(|corner| corner.abs().max_element() > LARGEST) {
        return Err(KernelError::OutOfRange("profile"));
    }
    let outline = |corners: &[DVec2]| {
        let points: Vec<_> = corners.iter().map(|c| Vec2::new(c.x, c.y)).collect();
        Loop2::polygon(&points)
    };
    Ok(Region2 {
        outer: outline(region.outer()),
        holes: region.holes().iter().map(|hole| outline(hole)).collect(),
    })
}
