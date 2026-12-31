//! What a sheet of one window shows: the window from inside and cut both ways, with the wall around it cut off a little
//! way beside the opening. The parts of the wall belong to other sheets, so they have neither name nor number here.

use std::sync::Arc;

use frato_command::{CommandError, Message};
use frato_drawing::{
    Blank, Dimensions, Direction, DrawingError, Drawn, DrawnKind, Marks, PlanPart, PlanView,
};
use frato_geom::{Aabb, Cut, DVec3, Frame, Mesh, Plane, Shape};
use frato_materials::Filling;
use frato_timber::{JointId, Part, PartCut};
use frato_window::LayerIs;

use crate::commands::geometry_error;
use crate::geometry::Geometry;
use crate::sheets::{blank_of, parallel};
use crate::window_plan::WindowPlan;

/// So much of the wall is there around the opening, in mm.
const AROUND: f64 = 250.0;
/// Thinner slices of a part are left out.
const LEAST: f64 = 0.01;
/// The sheet refuses what reaches further than this out of its measures.
const SLACK: f64 = 0.5;
/// So far may a plane be from square to a side of a part, as a share: a hundredth of a millimetre over 10 km.
const SQUARE: f64 = 1e-9;

/// Lines as thin as those of a dimension.
pub(crate) fn thin(lines: &[Vec<DVec3>]) -> Vec<Drawn> {
    let lines = lines.iter().map(|points| Drawn {
        kind: DrawnKind::Thin,
        points: points.clone(),
    });
    lines.collect()
}

/// The opening in space. X to the right of a person inside, Y out, Z up, from the lower left corner of the opening on
/// the inner face of the wall.
pub(crate) struct WindowSheet {
    place: Frame,
    /// Across, up, and through the wall.
    size: DVec3,
    /// The faces of the wall and of the frame, and the outer face of the studs.
    depths: Vec<f64>,
    /// The edges of the opening and of the frame.
    across: [f64; 4],
    up: [f64; 4],
    /// How it opens, on its outer face.
    symbols: Vec<Vec<DVec3>>,
    german: bool,
}

impl WindowSheet {
    pub fn of(window: &WindowPlan, german: bool) -> Result<Self, Message> {
        let (fit, host, unit) = (window.fit()?, &window.host, &window.unit);
        let mut depths = vec![0.0, fit.inner, fit.inner + unit.depth];
        let mut face = 0.0;
        for layer in &host.layers {
            face += layer.thickness;
            if layer.is == LayerIs::Studs {
                depths.push(face);
            }
        }
        depths.push(face);
        depths.sort_by(f64::total_cmp);
        Ok(Self {
            symbols: window.symbols()?,
            place: window.spot.frame()?,
            size: DVec3::new(host.width, face, host.height),
            depths,
            across: [0.0, fit.sides, fit.sides + unit.width, host.width],
            up: [0.0, fit.bottom, fit.bottom + unit.height, host.height],
            german,
        })
    }

    pub fn views(&self) -> Result<Vec<PlanView>, CommandError> {
        let (right, out) = (self.place.x(), self.place.y());
        let origin = self.place.origin();
        let middle = self.place.point_to_world(self.size / 2.0);
        let marks = |below: Vec<f64>, beside: Vec<f64>| Marks {
            below,
            beside,
            ..Marks::default()
        };
        let along = |places: &[f64], axis: DVec3| -> Vec<f64> {
            places.iter().map(|at| origin.dot(axis) + at).collect()
        };
        let through = |toward: DVec3, up: DVec3| {
            let view = PlanView::section(Direction::Free { toward, up }, middle, None);
            view.map_err(|_| {
                CommandError::Refused(Message::new(
                    "The section through the window cannot be drawn.",
                    "Der Schnitt durch das Fenster lässt sich nicht zeichnen.",
                ))
            })
        };
        let from_inside = PlanView {
            id: "inside".to_owned(),
            name: if self.german {
                "Von innen"
            } else {
                "From inside"
            }
            .to_owned(),
            marks: Some(marks(along(&self.across, right), along(&self.up, DVec3::Z))),
            drawn: thin(&self.symbols),
            ..PlanView::new(Direction::Free {
                toward: -out,
                up: DVec3::Z,
            })
        };
        // The outside is on the left in the upright section and above in the level one, which stands below the view.
        let upright = PlanView {
            id: "upright".to_owned(),
            marks: Some(marks(
                self.depths.iter().map(|at| -origin.dot(out) - at).collect(),
                along(&self.up, DVec3::Z),
            )),
            ..through(-right, DVec3::Z)?
        };
        // The depths stand in the upright section already. Twice they find no room.
        let level = PlanView {
            id: "level".to_owned(),
            marks: Some(marks(along(&self.across, right), Vec::new())),
            ..through(DVec3::Z, out)?
        };
        let mut views = vec![from_inside, upright, level];
        for view in &mut views {
            view.dimensions = Dimensions::None;
        }
        Ok(views)
    }

    /// The parts of the wall near the opening, cut off around it. Without `geometry` they come without their shape, which
    /// is enough to compare two states of the drawing.
    pub fn around(
        &self,
        parts: &[(Frame, Filling, Arc<Part>)],
        geometry: Option<&dyn Geometry>,
    ) -> Result<Vec<PlanPart>, CommandError> {
        let margin = DVec3::new(AROUND, 0.0, AROUND);
        let (low, high) = (-margin, self.size + margin);
        let mut near = Vec::new();
        for (frame, filling, part) in parts {
            let (blank, start) = blank_of(part);
            let Some(room) = self.room_in(frame, low, high) else {
                continue;
            };
            // The blank begins `start` before the origin of the part.
            let shift = DVec3::X * start;
            let bounds = blank.bounds();
            let (from, to) = (bounds.min - shift, bounds.max - shift);
            let (from, to) = (from.max(room.min), to.min(room.max));
            let size = to - from;
            if size.min_element() < LEAST {
                continue;
            }
            let own = frame.moved(frame.vector_to_world(from));
            let own = own.map_err(geometry_error)?;
            near.push((frame, *filling, part, shift, from, size, own));
        }
        let limits = [
            (low, DVec3::NEG_X),
            (high, DVec3::X),
            (low, DVec3::NEG_Z),
            (high, DVec3::Z),
        ];
        let drawn = parallel(&near, |(frame, filling, part, shift, from, size, own)| {
            let mesh = match geometry {
                Some(geometry) => {
                    let mut part = Part::clone(part);
                    let corners = corners_of(&blank_of(&part).0.bounds());
                    for (at, normal) in limits {
                        let at = frame.point_to_local(self.place.point_to_world(at));
                        let normal = frame.vector_to_local(self.place.vector_to_world(normal));
                        let plane = Plane::new(at, normal);
                        let plane = plane.map_err(|_| DrawingError::BadPlan("part"))?;
                        let is_beyond =
                            |corner: &DVec3| plane.signed_distance(*corner - *shift) > LEAST;
                        if !corners.iter().any(is_beyond) {
                            continue;
                        }
                        if let Some(blank) = shorter(&part.blank, &plane) {
                            part.blank = blank;
                            continue;
                        }
                        part.cuts.push(PartCut::new(JointId(0), Cut::Trim(plane)));
                    }
                    let done = geometry.evaluate(&part);
                    let done = done.map_err(|_| DrawingError::BadPlan("part"))?;
                    let mesh = moved(&done.mesh, -*from);
                    let slack = DVec3::splat(SLACK);
                    let is_in = |p: &DVec3| p.cmpge(-slack).all() && p.cmple(*size + slack).all();
                    if !mesh.positions.iter().all(is_in) {
                        return Err(DrawingError::BadPlan("part"));
                    }
                    mesh
                }
                None => Mesh::default(),
            };
            Ok(PlanPart {
                id: 0,
                part_number: String::new(),
                name: String::new(),
                size: String::new(),
                length: None,
                material: String::new(),
                filling: *filling,
                group: String::new(),
                remark: String::new(),
                frame: *own,
                blank: Blank::Rect {
                    length: size.x,
                    width: size.y,
                    height: size.z,
                },
                mesh: Arc::new(mesh),
                features: Vec::new(),
                made_by: Vec::new(),
                around: true,
                state: frato_drawing::PartState::New,
            })
        });
        // A slice that cannot be cut is missing in the picture and nowhere else.
        Ok(drawn.into_iter().flatten().collect())
    }

    /// The room between two corners in the axes of a part.
    fn room_in(&self, frame: &Frame, low: DVec3, high: DVec3) -> Option<Aabb> {
        let corners = corners_of(&Aabb {
            min: low,
            max: high,
        });
        let corners = corners.map(|corner| {
            let corner = self.place.point_to_world(corner);
            frame.point_to_local(corner)
        });
        Aabb::around(corners)
    }
}

/// What a plane leaves of a blank that stands square to it, as a smaller blank: that needs no cut, and the kernel takes
/// much longer for one. None if the plane leans, nothing is left or the rest falls apart; that is the kernel's work.
fn shorter(blank: &Shape, plane: &Plane) -> Option<Shape> {
    let frame = blank.frame();
    let normal = frame.vector_to_local(plane.normal());
    let at = frame.point_to_local(plane.origin());
    match blank {
        Shape::Block { size, .. } => {
            let mut axes = [DVec3::X, DVec3::Y, DVec3::Z].into_iter();
            let axis = axes.find(|axis| normal.reject_from_normalized(*axis).length() <= SQUARE)?;
            let (at, length) = (at.dot(axis), size.dot(axis));
            let (from, to) = if normal.dot(axis) > 0.0 {
                (0.0, at.min(length))
            } else {
                (at.max(0.0), length)
            };
            let frame = frame.moved(frame.vector_to_world(axis * from)).ok()?;
            Shape::block(frame, size + axis * (to - from - length)).ok()
        }
        Shape::Prism { region, height, .. } if normal.z.abs() <= SQUARE => {
            let rest = region.behind(at.truncate(), normal.truncate()).ok()?;
            let [region] = <[_; 1]>::try_from(rest).ok()?;
            Shape::prism(*frame, region, *height).ok()
        }
        _ => None,
    }
}

fn corners_of(room: &Aabb) -> [DVec3; 8] {
    let (low, high) = (room.min, room.max);
    [0, 1, 2, 3, 4, 5, 6, 7].map(|i: u8| {
        let pick = |bit: u8, low: f64, high: f64| if i & bit == 0 { low } else { high };
        DVec3::new(
            pick(1, low.x, high.x),
            pick(2, low.y, high.y),
            pick(4, low.z, high.z),
        )
    })
}

fn moved(mesh: &Mesh, by: DVec3) -> Mesh {
    Mesh {
        positions: mesh.positions.iter().map(|p| *p + by).collect(),
        normals: mesh.normals.clone(),
        triangles: mesh.triangles.clone(),
        triangle_faces: mesh.triangle_faces.clone(),
        edges: mesh
            .edges
            .iter()
            .map(|line| line.iter().map(|p| *p + by).collect())
            .collect(),
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use frato_geom::{DVec2, Region};

    /// The box around a blank in its own axes, and its volume.
    fn measured(blank: &Shape) -> (DVec3, DVec3, f64) {
        let corners = match blank {
            Shape::Block { size, .. } => vec![DVec3::ZERO, *size],
            Shape::Prism { region, height, .. } => {
                let outer = region.outer().iter();
                outer
                    .flat_map(|at| [at.extend(0.0), at.extend(*height)])
                    .collect()
            }
            other => panic!("{other:?}"),
        };
        let world = corners
            .into_iter()
            .map(|at| blank.frame().point_to_world(at));
        let around = Aabb::around(world).unwrap();
        (around.min, around.max, blank.volume())
    }

    /// A stud of 2600 x 60 x 160 that begins 40 before its origin, and sheets of 1250 x 2500 x 15 whose outline begins
    /// at (300, -200). What the normal points to goes.
    #[test]
    fn a_plane_square_to_a_blank_makes_it_smaller() {
        let v = DVec3::new;
        let (x, y) = (DVec3::X, DVec3::Y);
        let stud = Shape::block(Frame::new(-40.0 * x, x, y).unwrap(), v(2600.0, 60.0, 160.0));
        let stud = stud.unwrap();
        let sheet = |corners: &[[f64; 2]], holes: &[&[[f64; 2]]]| {
            let ring = |corners: &[[f64; 2]]| corners.iter().copied().map(DVec2::from).collect();
            let region = Region::new(ring(corners), holes.iter().map(|own| ring(own)).collect());
            Shape::prism(Frame::WORLD, region.unwrap(), 15.0).unwrap()
        };
        let [a, b, c, d] = [
            [300.0, -200.0],
            [1550.0, -200.0],
            [1550.0, 2300.0],
            [300.0, 2300.0],
        ];
        let hole: &[[f64; 2]] = &[
            [600.0, 500.0],
            [900.0, 500.0],
            [900.0, 900.0],
            [600.0, 900.0],
        ];
        let holed = sheet(&[a, b, c, d], &[hole]);
        let raked = sheet(&[a, b, c, [300.0, 2000.0]], &[]);
        // Around the lower half of an opening of 500 x 2000.
        let notch = [
            [1200.0, 2300.0],
            [1200.0, 300.0],
            [700.0, 300.0],
            [700.0, 2300.0],
        ];
        let forked = sheet(&[a, b, c, notch[0], notch[1], notch[2], notch[3], d], &[]);
        let cases = [
            // The stud ends at 900, or begins there, or loses 25 of its height.
            (
                &stud,
                900.0 * x,
                x,
                Some((v(-40.0, 0.0, 0.0), v(900.0, 60.0, 160.0), 940.0 * 9600.0)),
            ),
            (
                &stud,
                900.0 * x,
                -x,
                Some((v(900.0, 0.0, 0.0), v(2560.0, 60.0, 160.0), 1660.0 * 9600.0)),
            ),
            (
                &stud,
                v(5000.0, 0.0, 25.0),
                DVec3::NEG_Z,
                Some((
                    v(-40.0, 0.0, 25.0),
                    v(2560.0, 60.0, 160.0),
                    2600.0 * 60.0 * 135.0,
                )),
            ),
            // 700 x 2500 without 300 x 400. Of the raked one a strip of 200, 2200 high here and 2248 there.
            (
                &holed,
                1000.0 * x,
                x,
                Some((
                    v(300.0, -200.0, 0.0),
                    v(1000.0, 2300.0, 15.0),
                    1.63e6 * 15.0,
                )),
            ),
            (
                &raked,
                500.0 * x,
                x,
                Some((
                    v(300.0, -200.0, 0.0),
                    v(500.0, 2048.0, 15.0),
                    444_800.0 * 15.0,
                )),
            ),
            // Across a corner stays a triangle with sides of 200.
            (
                &holed,
                300.0 * x,
                x + y,
                Some((v(300.0, -200.0, 0.0), v(500.0, 0.0, 15.0), 2e4 * 15.0)),
            ),
            // Below the notch it is one piece, above there are two.
            (
                &forked,
                100.0 * y,
                y,
                Some((
                    v(300.0, -200.0, 0.0),
                    v(1550.0, 100.0, 15.0),
                    375_000.0 * 15.0,
                )),
            ),
            (&forked, 1000.0 * y, -y, None),
            // Nothing is left, or the plane leans.
            (&stud, -50.0 * x, x, None),
            (&stud, 900.0 * x, v(1.0, 1e-6, 0.0), None),
            (&holed, 900.0 * x, v(1.0, 0.0, 1e-6), None),
        ];
        for (case, (blank, at, normal, expected)) in cases.into_iter().enumerate() {
            let rest = shorter(blank, &Plane::new(at, normal).unwrap());
            let rest = rest.map(|rest| measured(&rest));
            let is_right = match (rest, expected) {
                (Some((low, high, volume)), Some((from, to, by_hand))) => {
                    let corners = low.distance(from).max(high.distance(to));
                    corners < 1e-3 && (volume - by_hand).abs() < 1e-6 * by_hand
                }
                (rest, expected) => rest.is_none() && expected.is_none(),
            };
            assert!(is_right, "case {case}: {rest:?}");
        }
    }
}
