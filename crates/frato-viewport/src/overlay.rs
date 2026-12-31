//! What is drawn over the picture, as plain 2D shapes: active point, snap marker, lock line,
//! lasso. The egui widget turns the shapes into painter calls.

use frato_geom::{DVec2, DVec3};

use crate::axes::{axis_along, axis_through};
use crate::camera::Camera;
use crate::lasso::{LassoDraw, LassoKind};
use crate::point_input::ResolvedPoint;
use crate::report::PickReport;
use crate::snapping::{Snap, SnapKind};
use crate::theme::{Rgb, Theme};

pub type Rgba = [u8; 4];

#[derive(Debug, Clone, PartialEq)]
pub enum Shape {
    Line {
        a: DVec2,
        b: DVec2,
        width: f32,
        color: Rgba,
    },
    Polyline {
        points: Vec<DVec2>,
        closed: bool,
        width: f32,
        color: Rgba,
    },
    /// A closed polygon, filled and or outlined.
    Polygon {
        points: Vec<DVec2>,
        fill: Option<Rgba>,
        stroke: Option<(f32, Rgba)>,
    },
    Circle {
        centre: DVec2,
        radius: f32,
        fill: Option<Rgba>,
        stroke: Option<(f32, Rgba)>,
    },
    /// The letter of the axis, 0 to 2, that a point at this place is held to; the line comes from `from`.
    Axis { axis: usize, from: DVec2, at: DVec2 },
}

pub struct OverlayInput<'a> {
    pub camera: &'a Camera,
    /// Viewport size in points.
    pub size: DVec2,
    pub theme: &'a Theme,
    pub active: Option<&'a PickReport>,
    pub snap: Option<&'a Snap>,
    pub resolved: Option<&'a ResolvedPoint>,
    /// The point that the next one starts from. Its parallels to the axes are caught as well.
    pub from: Option<DVec3>,
    pub lasso: Option<&'a LassoDraw>,
}

fn rgba(c: Rgb, alpha: u8) -> Rgba {
    [c[0], c[1], c[2], alpha]
}

fn marker(kind: SnapKind, at: DVec2, stroke: Rgba) -> Vec<Shape> {
    let v = |x: f64, y: f64| at + DVec2::new(x, y);
    let outline = |points: Vec<DVec2>| Shape::Polyline {
        points,
        closed: true,
        width: 1.8,
        color: stroke,
    };
    let line = |a: DVec2, b: DVec2| Shape::Line {
        a,
        b,
        width: 1.8,
        color: stroke,
    };
    match kind {
        SnapKind::EdgeEnd => vec![outline(vec![
            v(-5.0, -5.0),
            v(5.0, -5.0),
            v(5.0, 5.0),
            v(-5.0, 5.0),
        ])],
        SnapKind::CutCorner => vec![outline(vec![
            v(0.0, -6.5),
            v(6.5, 0.0),
            v(0.0, 6.5),
            v(-6.5, 0.0),
        ])],
        SnapKind::Perpendicular => vec![
            line(v(-6.0, 5.0), v(6.0, 5.0)),
            line(v(0.0, 5.0), v(0.0, -7.0)),
        ],
        SnapKind::SectionCorner => vec![
            outline(vec![v(-5.0, -5.0), v(5.0, -5.0), v(5.0, 5.0), v(-5.0, 5.0)]),
            Shape::Circle {
                centre: at,
                radius: 1.8,
                fill: Some(stroke),
                stroke: None,
            },
        ],
        SnapKind::Origin => vec![
            Shape::Circle {
                centre: at,
                radius: 4.5,
                fill: None,
                stroke: Some((1.8, stroke)),
            },
            line(v(-8.0, 0.0), v(8.0, 0.0)),
            line(v(0.0, -8.0), v(0.0, 8.0)),
        ],
        SnapKind::EdgeMidpoint => vec![outline(vec![v(0.0, -6.0), v(6.0, 5.0), v(-6.0, 5.0)])],
        SnapKind::FaceCentre => vec![
            outline(vec![v(0.0, -6.0), v(6.0, 5.0), v(-6.0, 5.0)]),
            Shape::Circle {
                centre: v(0.0, 1.3),
                radius: 1.8,
                fill: Some(stroke),
                stroke: None,
            },
        ],
        SnapKind::Intersection => vec![
            line(v(-5.0, -5.0), v(5.0, 5.0)),
            line(v(-5.0, 5.0), v(5.0, -5.0)),
        ],
        SnapKind::OnEdge => vec![Shape::Circle {
            centre: at,
            radius: 4.5,
            fill: None,
            stroke: Some((1.8, stroke)),
        }],
        SnapKind::AxisLine => vec![
            line(v(-7.0, 0.0), v(-2.0, 0.0)),
            line(v(2.0, 0.0), v(7.0, 0.0)),
        ],
        SnapKind::Face => vec![
            line(v(-5.0, 0.0), v(5.0, 0.0)),
            line(v(0.0, -5.0), v(0.0, 5.0)),
        ],
    }
}

/// The part of the line from `a` to `b` that goes through the picture.
fn in_picture(a: DVec2, b: DVec2, size: DVec2) -> Option<(DVec2, DVec2)> {
    let way = b - a;
    let (mut first, mut last) = (0.0_f64, 1.0_f64);
    for (from, step, most) in [(a.x, way.x, size.x), (a.y, way.y, size.y)] {
        if step.abs() < 1e-12 {
            if from < 0.0 || from > most {
                return None;
            }
            continue;
        }
        let (one, other) = (-from / step, (most - from) / step);
        first = first.max(one.min(other));
        last = last.min(one.max(other));
    }
    (first < last).then(|| (a + way * first, a + way * last))
}

/// The axis to which the point under the pointer is held, by a lock or because it is caught there, and where the
/// line to it comes from.
pub(crate) fn held_axis(
    resolved: Option<&ResolvedPoint>,
    snap: Option<&Snap>,
    from: Option<DVec3>,
) -> Option<(usize, DVec3)> {
    if let Some((origin, way)) = resolved.and_then(|found| found.locked_to)
        && let Some(axis) = axis_along(way)
    {
        return Some((axis, origin));
    }
    let snap = snap.filter(|snap| snap.kind == SnapKind::AxisLine)?;
    let mut through = std::iter::once(DVec3::ZERO).chain(from);
    through.find_map(|from| Some((axis_through(snap.point, [from])?, from)))
}

/// The shapes in drawing order.
pub fn build(input: &OverlayInput<'_>) -> Vec<Shape> {
    let cam = input.camera;
    let theme = input.theme;
    let mut out = Vec::new();
    let project = |p: DVec3| cam.project(p, input.size).map(|(px, _)| px);
    // Lasso.
    if let Some(lasso) = input.lasso {
        let (line, fill) = if lasso.touches {
            (rgba(theme.hover, 255), rgba(theme.hover, 40))
        } else {
            (rgba(theme.selection, 255), rgba(theme.selection, 40))
        };
        match &lasso.kind {
            LassoKind::Rectangle => {
                if let (Some(a), Some(b)) = (lasso.points.first(), lasso.points.last()) {
                    let points = vec![*a, DVec2::new(b.x, a.y), *b, DVec2::new(a.x, b.y)];
                    out.push(Shape::Polygon {
                        points,
                        fill: Some(fill),
                        stroke: Some((1.5, line)),
                    });
                }
            }
            LassoKind::Polygon => out.push(Shape::Polygon {
                points: lasso.points.clone(),
                fill: Some(fill),
                stroke: Some((1.5, line)),
            }),
            LassoKind::Line => out.push(Shape::Polyline {
                points: lasso.points.clone(),
                closed: false,
                width: 2.0,
                color: line,
            }),
        }
    }
    // Lock line through the `from` point and the resolved point.
    if let Some(resolved) = input.resolved {
        if let Some((origin, dir)) = resolved.locked_to {
            let axis = axis_along(dir);
            let own = axis.and_then(|axis| theme.axes().get(axis).copied());
            let color = own.map_or(rgba(theme.hover, 180), |own| rgba(own, 255));
            let far = cam.distance * 20.0;
            // One far end lies behind the eye in nearly every perspective view.
            let ends = cam.before_the_eye(origin - dir * far, origin + dir * far);
            if let Some((Some(a), Some(b))) = ends.map(|[a, b]| (project(a), project(b)))
                && let Some((a, b)) = in_picture(a, b, input.size)
            {
                out.push(Shape::Line {
                    a,
                    b,
                    width: 1.2,
                    color,
                });
            }
        }
        if let Some(p) = project(resolved.point) {
            out.push(Shape::Circle {
                centre: p,
                radius: 3.0,
                fill: Some(rgba(theme.hover, 255)),
                stroke: None,
            });
        }
    }
    // Active point: the nearest edge of the click and a filled diamond.
    if let Some(active) = input.active {
        let accent = rgba(theme.selection, 255);
        if let Some(edge) = &active.edge
            && let (Some(a), Some(b)) = (project(edge.a), project(edge.b))
        {
            out.push(Shape::Line {
                a,
                b,
                width: 2.0,
                color: rgba(theme.selection, 140),
            });
        }
        if let Some(p) = project(active.active_point()) {
            out.push(Shape::Polygon {
                points: vec![
                    p + DVec2::new(0.0, -7.0),
                    p + DVec2::new(7.0, 0.0),
                    p + DVec2::new(0.0, 7.0),
                    p + DVec2::new(-7.0, 0.0),
                ],
                fill: Some(accent),
                stroke: Some((1.5, rgba(theme.edge, 255))),
            });
        }
    }
    if let Some(snap) = input.snap
        && let Some(p) = project(snap.point)
    {
        out.extend(marker(snap.kind, p, rgba(theme.hover, 255)));
    }
    let point = input.resolved.map(|found| found.point);
    let point = point.or(input.snap.map(|snap| snap.point));
    if let Some((axis, from)) = held_axis(input.resolved, input.snap, input.from)
        && let Some(at) = point.and_then(project)
    {
        let from = project(from).unwrap_or(at);
        out.push(Shape::Axis { axis, from, at });
    }
    out
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;
    use crate::axes::beside_pointer;
    use crate::camera::Projection;

    /// The line runs through the whole picture in the colour of its axis, also where one end of it lies behind the
    /// eye, and the letter lies neither on it nor on the measure to the upper right of the point.
    #[test]
    fn the_line_to_a_held_point_is_seen_in_every_view() {
        let (size, theme) = (DVec2::new(800.0, 600.0), Theme::dark());
        let from = DVec3::new(200.0, 100.0, 50.0);
        for projection in [Projection::Perspective, Projection::Parallel] {
            for (axis, way) in [DVec3::X, DVec3::Y, DVec3::Z].into_iter().enumerate() {
                for along in [900.0, -900.0] {
                    let name = format!("{projection:?} {axis} {along}");
                    let camera = Camera {
                        projection,
                        ..Camera::default()
                    };
                    let resolved = ResolvedPoint {
                        point: from + way * along,
                        snap: None,
                        locked_to: Some((from, way)),
                        typed: false,
                        is_blind: false,
                        unfinished: false,
                    };
                    let shapes = build(&OverlayInput {
                        camera: &camera,
                        size,
                        theme: &theme,
                        active: None,
                        snap: None,
                        resolved: Some(&resolved),
                        from: Some(from),
                        lasso: None,
                    });
                    let ink = rgba(theme.axes()[axis], 255);
                    let line = shapes.iter().find_map(|shape| match shape {
                        Shape::Line { a, b, color, .. } if *color == ink => Some((*a, *b)),
                        _ => None,
                    });
                    let (a, b) = line.unwrap_or_else(|| panic!("{name}: no line"));
                    for end in [a, b] {
                        let inner = end.clamp(DVec2::ZERO, size);
                        assert!((end - inner).length() < 1e-6, "{name}: {end}");
                    }
                    let place = |point| camera.project(point, size).unwrap().0;
                    let (start, at) = (place(from), place(resolved.point));
                    let way = (b - a).normalize();
                    let off = |point: DVec2| (point - a).perp_dot(way).abs();
                    assert!(off(start) < 0.01 && off(at) < 0.01, "{name}");
                    let letter = beside_pointer(start, at);
                    let letter = DVec2::new(letter.x.into(), letter.y.into());
                    assert!(off(letter) > 10.0, "{name}: {letter}");
                    let beside = letter - at;
                    // Half a letter is 5 high and 5 wide.
                    assert!(beside.x < 2.0 || beside.y > -1.0, "{name}: {beside}");
                }
            }
        }
    }
}
