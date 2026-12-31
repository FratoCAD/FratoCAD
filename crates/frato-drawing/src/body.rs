//! The exact corners of the finished part.
//!
//! The mesh tells which corners exist. Where they are follows from the planes of the blank and of
//! the cuts that meet there, so that no number on the sheet depends on the mesh.

use frato_geom::{Aabb, DVec2, DVec3, Mesh, Plane, Shape};

use crate::error::Result;
use crate::hidden::Budget;
use crate::looks::{CutFace, cut_faces};
use crate::repeat::{self, Repeat};
use crate::row::{Blank, Feature, MadeBy, OnCurve, SAME, shape_holds};

/// Beside a round hole the points of the mesh stray from the solid by less than this.
const STRAY: f64 = 0.2;
/// A smaller face than this, in square millimetres, is none.
const LEAST_FACE: f64 = 1.0;

/// Puts an end of the extent that the mesh tells on the solid. `limit` is the end of the blank, which cuts
/// only make smaller, and `corners` are those of the solid; without round faces it ends at one of them.
pub(crate) fn settled(
    found: f64,
    outwards: f64,
    limit: f64,
    corners: impl Iterator<Item = f64>,
) -> f64 {
    if (found - limit) * outwards >= -SAME {
        return limit;
    }
    let farther = |a: f64, b: f64| if (b - a) * outwards > 0.0 { b } else { a };
    let last = corners.reduce(farther);
    last.filter(|at| (at - found).abs() <= STRAY)
        .unwrap_or(found)
}

/// A corner of the finished part.
#[derive(Debug, Clone)]
pub(crate) struct Corner {
    pub(crate) point: DVec3,
    /// Which of the three coordinates follow from planes.
    known: [bool; 3],
    /// The groups whose faces, together with the blank's, make this corner.
    pub(crate) groups: Vec<usize>,
    /// The removed bodies that have it on their skin, whatever else it takes to make it.
    pub(crate) touches: Vec<usize>,
    pub(crate) faces: Vec<FaceHere>,
}

/// A face that a corner lies on.
#[derive(Debug, Clone, Copy)]
pub(crate) struct FaceHere {
    /// The group it belongs to, or none for one of the blank.
    pub(crate) group: Option<usize>,
    /// Its place among the faces of that.
    pub(crate) face: usize,
    pub(crate) normal: DVec3,
}

impl Corner {
    /// The exact coordinate along a direction, or `None` if only the mesh would tell.
    pub(crate) fn along(&self, direction: DVec3) -> Option<f64> {
        let exact = direction
            .to_array()
            .into_iter()
            .zip(self.known)
            .all(|(share, known)| known || share.abs() < 1e-9);
        exact.then(|| self.point.dot(direction))
    }
}

/// The faces of one removed body, or a single plane.
#[derive(Debug, Default, Clone)]
pub(crate) struct Group {
    pub(crate) planes: Vec<Plane>,
    /// Set for an end cut.
    pub(crate) end: Option<Plane>,
    /// Set for a removed body.
    pub(crate) shape: Option<Shape>,
    pub(crate) made_by: Option<MadeBy>,
    /// The words for its faces, and whether each reaches the wood. A single plane has none.
    pub(crate) called: Vec<(String, bool)>,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct Bore {
    pub(crate) entry: DVec3,
    pub(crate) direction: DVec3,
    pub(crate) diameter: f64,
    pub(crate) depth: Option<f64>,
    /// Where the hole ends or leaves the blank.
    pub(crate) tip: DVec3,
    pub(crate) made_by: Option<MadeBy>,
}

#[derive(Debug, Clone)]
pub(crate) struct Mark {
    pub(crate) label: String,
    pub(crate) point: DVec3,
}

/// The finished part as far as the sheet needs it.
#[derive(Debug, Clone)]
pub(crate) struct Body {
    /// The extent of the finished part.
    pub(crate) low: DVec3,
    pub(crate) high: DVec3,
    pub(crate) corners: Vec<Corner>,
    pub(crate) groups: Vec<Group>,
    pub(crate) bores: Vec<Bore>,
    pub(crate) marks: Vec<Mark>,
    /// Stretches of the length in which only lines along the part run, from the left.
    pub(crate) plain: Vec<(f64, f64)>,
    /// Equal recesses at equal distances.
    pub(crate) repeats: Vec<Repeat>,
    pub(crate) shoulders: Vec<Shoulder>,
}

/// The slanting face that is left where the wood beside a tenon or another end is taken away.
#[derive(Debug, Clone)]
pub(crate) struct Shoulder {
    /// Out of the wood.
    pub(crate) plane: Plane,
    /// The removed bodies that end there: one on each side of a tenon.
    pub(crate) groups: Vec<usize>,
    /// Which of its faces each of them ends with.
    pub(crate) faces: Vec<usize>,
}

impl Body {
    pub(crate) fn new(
        blank: &Blank,
        mesh: &Mesh,
        features: &[Feature],
        made_by: &[Option<MadeBy>],
        budget: &mut Budget,
    ) -> Result<Self> {
        let mut groups: Vec<Group> = Vec::new();
        let (mut bores, mut marks) = (Vec::new(), Vec::new());
        let makers = made_by.iter().copied().chain(std::iter::repeat(None));
        for (feature, made_by) in features.iter().zip(makers) {
            match feature {
                // Another cut has taken all that this one would leave. It is on no wood, and its angle
                // would be that of a cut that nobody makes.
                Feature::EndCut(plane) | Feature::Trim(plane) if !has_face(mesh, plane) => {}
                Feature::EndCut(plane) => groups.push(Group {
                    planes: vec![*plane],
                    end: Some(*plane),
                    made_by,
                    ..Group::default()
                }),
                Feature::Trim(plane) => groups.push(Group {
                    planes: vec![*plane],
                    made_by,
                    ..Group::default()
                }),
                Feature::Removed(shape) => {
                    let faces = cut_faces(shape, blank).into_iter();
                    let named = |own: CutFace| (own.plane, (own.words, own.is_in_wood));
                    let (planes, called) = faces.map(named).unzip();
                    groups.push(Group {
                        made_by,
                        planes,
                        called,
                        end: None,
                        shape: Some(shape.clone()),
                    });
                }
                Feature::Bore {
                    point,
                    direction,
                    diameter,
                    depth,
                } => {
                    let through = || {
                        blank
                            .span(*point, *direction)
                            .map_or(*diameter, |span| span.1.max(0.0))
                    };
                    bores.push(Bore {
                        entry: *point,
                        direction: *direction,
                        diameter: *diameter,
                        depth: *depth,
                        tip: *point + *direction * depth.unwrap_or_else(through),
                        made_by,
                    });
                }
                Feature::Hole {
                    from,
                    to,
                    diameter,
                    is_through,
                } => bores.push(Bore {
                    entry: *from,
                    direction: (*to - *from).normalize_or(DVec3::X),
                    diameter: *diameter,
                    depth: (!is_through).then(|| from.distance(*to)),
                    tip: *to,
                    made_by,
                }),
                Feature::Point { label, point } => marks.push(Mark {
                    label: label.clone(),
                    point: *point,
                }),
            }
        }
        let mut corners = exact_corners(mesh, blank, &groups, budget)?;
        if let Blank::Round { diameter, .. } = blank {
            corners.extend(round_ends(diameter / 2.0, &groups, mesh));
        }
        let (low, high) = extent(blank, mesh, &corners);
        let repeats = repeat::find(&groups, &corners);
        let shoulders = shoulders(&blank.bounds(), mesh, &groups, &corners);
        let plain = plain_stretches(mesh, &bores, &marks, low.x, high.x);
        Ok(Self {
            low,
            high,
            corners,
            repeats,
            shoulders,
            groups,
            bores,
            marks,
            plain,
        })
    }
}

/// The slanting faces at which everything beyond is gone up to the end of the blank, at one long edge at least. A
/// notch that has wood behind it is none.
fn shoulders(blank: &Aabb, mesh: &Mesh, groups: &[Group], corners: &[Corner]) -> Vec<Shoulder> {
    let mut found: Vec<Shoulder> = Vec::new();
    let is_side = |point: DVec3| {
        let near = |a: f64, b: f64| (a - b).abs() < SAME;
        let at_side = |p: f64, low: f64, high: f64| near(p, low) || near(p, high);
        at_side(point.y, blank.min.y, blank.max.y) && at_side(point.z, blank.min.z, blank.max.z)
    };
    for (index, group) in groups.iter().enumerate() {
        let Some(shape) = group.shape.as_ref() else {
            continue;
        };
        // The box around a body that was made elsewhere says nothing about what it takes away.
        // The strokes of a rounded head are no faces of their own.
        if matches!(shape, Shape::Body { .. }) || OnCurve::of(shape).is_some() {
            continue;
        }
        for (face, plane) in group.planes.iter().enumerate() {
            let normal = -plane.normal();
            if normal.x.abs() < 1e-4 || normal.x.abs() > 1.0 - 1e-8 {
                continue;
            }
            let end = if normal.x > 0.0 {
                blank.max.x
            } else {
                blank.min.x
            };
            let is_open = |corner: &&Corner| {
                let point = corner.point;
                let middle = point.with_x(f64::midpoint(point.x, end));
                corner.groups.contains(&index)
                    && plane.signed_distance(point).abs() < SAME
                    && is_side(point)
                    && shape_holds(shape, middle)
                    && shape_holds(shape, point.with_x(end))
            };
            if !corners.iter().any(|corner| is_open(&corner)) || !has_face(mesh, plane) {
                continue;
            }
            let same = found.iter_mut().find(|other| {
                other.plane.normal().dot(normal) > 1.0 - 1e-9
                    && other.plane.signed_distance(plane.origin()).abs() < SAME
            });
            match same {
                Some(other) => {
                    other.groups.push(index);
                    other.faces.push(face);
                }
                None => found.extend(Plane::new(plane.origin(), normal).map(|plane| Shoulder {
                    plane,
                    groups: vec![index],
                    faces: vec![face],
                })),
            }
        }
    }
    // An end cut in the same plane has its angle already.
    found.retain(|shoulder| {
        !groups.iter().filter_map(|group| group.end).any(|end| {
            end.normal().dot(shoulder.plane.normal()).abs() > 1.0 - 1e-9
                && end.signed_distance(shoulder.plane.origin()).abs() < SAME
        })
    });
    found
}

/// Whether the part has a face in the plane, and not only an edge or a corner.
pub(crate) fn has_face(mesh: &Mesh, plane: &Plane) -> bool {
    let mut area = 0.0;
    for triangle in &mesh.triangles {
        let corners = triangle.map(|corner| mesh.positions.get(corner as usize).copied());
        if let [Some(a), Some(b), Some(c)] = corners
            && [a, b, c]
                .iter()
                .all(|p| plane.signed_distance(*p).abs() < SAME)
        {
            area += (b - a).cross(c - a).length() / 2.0;
        }
    }
    area > LEAST_FACE
}

/// Every end of a solid's edge, moved onto the planes that pass through it.
fn exact_corners(
    mesh: &Mesh,
    blank: &Blank,
    groups: &[Group],
    budget: &mut Budget,
) -> Result<Vec<Corner>> {
    // The outside of a round beam is no plane, but it does its part in making a corner.
    let on_round = |point: DVec3| match blank {
        Blank::Round { diameter, .. } => {
            let radius = diameter / 2.0;
            (DVec2::new(point.y - radius, point.z - radius).length() - radius).abs() < SAME
        }
        _ => false,
    };
    let mut points: Vec<DVec3> = mesh
        .edges
        .iter()
        .flat_map(|line| [line.first().copied(), line.last().copied()])
        .flatten()
        .collect();
    points.sort_by(|a, b| {
        a.x.total_cmp(&b.x)
            .then(a.y.total_cmp(&b.y))
            .then(a.z.total_cmp(&b.z))
    });
    points.dedup_by(|a, b| a.distance(*b) < 1e-6);
    let of_blank = blank.faces();
    let of_blank = std::iter::once((None, of_blank.as_slice()));
    let of_groups = groups.iter().enumerate();
    let of_groups = of_groups.map(|(index, group)| (Some(index), group.planes.as_slice()));
    let planes: Vec<(Option<usize>, usize, Plane)> = of_blank
        .chain(of_groups)
        .flat_map(|(owner, planes)| {
            let planes = planes.iter().enumerate();
            planes.map(move |(face, plane)| (owner, face, *plane))
        })
        .collect();
    let shapes = groups.iter().filter_map(|group| group.shape.as_ref());
    let curves: Vec<OnCurve> = shapes.filter_map(OnCurve::of).collect();
    let mut corners = Vec::new();
    for point in points {
        budget.spend(planes.len())?;
        if curves.iter().any(|curve| curve.has(point)) {
            continue;
        }
        let here: Vec<&(Option<usize>, usize, Plane)> = planes
            .iter()
            .filter(|(.., plane)| plane.signed_distance(point).abs() < SAME)
            .collect();
        let basis = Basis::of(here.iter().map(|(.., plane)| plane));
        let mut owners: Vec<usize> = here.iter().filter_map(|(owner, ..)| *owner).collect();
        owners.dedup();
        let body = |owner: &usize| groups.get(*owner).and_then(|group| group.shape.as_ref());
        let on_skin = |owner: &usize| body(owner).is_some_and(|shape| shape_holds(shape, point));
        let touches: Vec<usize> = owners.iter().copied().filter(on_skin).collect();
        let faces = here.iter().map(|(group, face, plane)| FaceHere {
            group: *group,
            face: *face,
            normal: plane.normal(),
        });
        // A plane goes on beyond the body it bounds.
        let is_there = |own: &FaceHere| {
            (own.group).is_none_or(|group| touches.contains(&group) || body(&group).is_none())
        };
        let faces = faces.filter(is_there).collect();
        // A face of one mortise may lie in line with one of another. A corner belongs to a body that
        // reaches it and makes it without help from others.
        let needed = if on_round(point) { 2 } else { 3 };
        owners.retain(|owner| {
            if body(owner).is_some_and(|shape| !shape_holds(shape, point)) {
                return false;
            }
            let own = here
                .iter()
                .filter(|(of, ..)| of.is_none_or(|of| of == *owner))
                .map(|(.., plane)| plane);
            Basis::of(own).directions.len() >= needed
        });
        corners.push(Corner {
            point: basis.onto(point),
            known: basis.known(),
            groups: owners,
            touches,
            faces,
        });
    }
    Ok(corners)
}

/// The common points of some planes, as directions square to each other and the place along each.
struct Basis {
    directions: Vec<(DVec3, f64)>,
}

impl Basis {
    fn of<'a>(planes: impl Iterator<Item = &'a Plane>) -> Self {
        let mut directions: Vec<(DVec3, f64)> = Vec::new();
        for plane in planes {
            if directions.len() == 3 {
                break;
            }
            let normal = plane.normal();
            let mut rest = normal;
            let mut place = normal.dot(plane.origin());
            for (direction, at) in &directions {
                let share = normal.dot(*direction);
                rest -= *direction * share;
                place -= share * at;
            }
            let length = rest.length();
            if length > 1e-3 {
                directions.push((rest / length, place / length));
            }
        }
        Self { directions }
    }

    fn onto(&self, point: DVec3) -> DVec3 {
        self.directions
            .iter()
            .fold(point, |point, (direction, at)| {
                point + *direction * (at - direction.dot(point))
            })
    }

    fn known(&self) -> [bool; 3] {
        let shares: DVec3 = self
            .directions
            .iter()
            .map(|(direction, _)| *direction * *direction)
            .sum();
        shares.to_array().map(|share| share > 1.0 - 1e-9)
    }
}

/// A point for a dimension by hand. Its place comes solely from the three planes;
/// the finished solid decides whether these faces actually meet there.
#[derive(Debug, Clone)]
pub struct CutCorner {
    pub point: DVec3,
    pub faces: Vec<String>,
    pub sides: Vec<String>,
}

const AT_CORNER: f64 = 0.01;

impl crate::PlanPart {
    /// Corners of one convex, planar cut on a rectangular timber, in world coordinates.
    /// For a drawn recess give all the inward normals of the tool, even redundant ones.
    /// A wedge has two working faces; its remote closing faces are not tool sides.
    pub fn cut_corners(&self, index: usize, directions: &[DVec3]) -> Vec<CutCorner> {
        if !matches!(self.blank, Blank::Rect { .. }) {
            return Vec::new();
        }
        let mut tool = Vec::new();
        let body = match self.features.get(index) {
            Some(Feature::EndCut(plane) | Feature::Trim(plane)) => {
                tool.push((*plane, "plane".to_owned()));
                None
            }
            Some(Feature::Removed(shape @ (Shape::Block { .. } | Shape::Prism { .. }))) => {
                let faces = cut_faces(shape, &self.blank);
                let full: Vec<_>;
                let directions = if directions.is_empty() {
                    full = faces.iter().map(|face| -face.plane.normal()).collect();
                    &full
                } else {
                    directions
                };
                for face in faces.iter().filter(|face| face.unique(directions)) {
                    tool.push((face.plane, face.words.clone()));
                }
                Some(shape)
            }
            _ => return Vec::new(),
        };
        if tool.is_empty() {
            return Vec::new();
        }
        let sides = self
            .blank
            .faces()
            .into_iter()
            .zip(crate::looks::sides_of(false).concat());
        let sides: Vec<_> = sides.collect();
        let mut corners: Vec<CutCorner> = Vec::new();
        let ends = self
            .mesh
            .edges
            .iter()
            .flat_map(|line| [line.first(), line.last()])
            .flatten();
        for &end in ends {
            let here = |plane: &Plane| plane.signed_distance(end).abs() <= AT_CORNER;
            let cuts: Vec<_> = tool.iter().filter(|(plane, _)| here(plane)).collect();
            if cuts.is_empty()
                || cuts.len() > 2
                || body.is_some_and(|shape| !shape_holds(shape, end))
            {
                continue;
            }
            // At a slanting end the long corner can also lie on the plane of
            // the old end. There must be wood on the face, not just this point.
            let mut planes: Vec<_> = cuts.iter().map(|(plane, _)| plane).collect();
            let at = sides.iter().filter(|(plane, _)| here(plane));
            // The blank drawn on a part sheet is already shortened. A
            // square trim and that artificial end describe just one plane.
            let at: Vec<_> = at
                .filter(|(plane, _)| {
                    body.is_some()
                        || !cuts
                            .iter()
                            .any(|(cut, _)| cut.normal().cross(plane.normal()).length() < 1e-9)
                })
                .filter(|(plane, _)| incident(&self.mesh, end, plane))
                .collect();
            planes.extend(at.iter().map(|(plane, _)| plane));
            if planes.len() != 3
                || cuts
                    .iter()
                    .any(|(plane, _)| !incident(&self.mesh, end, plane))
            {
                continue;
            }
            let basis = Basis::of(planes.into_iter());
            let point = basis.onto(DVec3::ZERO);
            if basis.directions.len() != 3 || point.distance(end) > AT_CORNER {
                continue;
            }
            let point = self.frame.point_to_world(point);
            if corners.iter().any(|own| own.point.distance(point) < 1e-6) {
                continue;
            }
            let mut faces: Vec<_> = cuts.iter().map(|(_, word)| word.clone()).collect();
            faces.sort_unstable();
            let sides = at.iter().map(|(_, side)| (*side).to_owned()).collect();
            corners.push(CutCorner {
                point,
                faces,
                sides,
            });
        }
        corners
    }
}

/// A surviving patch of this plane must reach the actual edge end. A face
/// elsewhere on the same plane (for instance behind another notch) is no proof.
fn incident(mesh: &Mesh, end: DVec3, plane: &Plane) -> bool {
    mesh.triangles.iter().any(|triangle| {
        let [Some(a), Some(b), Some(c)] = triangle.map(|i| mesh.positions.get(i as usize).copied())
        else {
            return false;
        };
        let points = [a, b, c];
        points.iter().any(|p| p.distance(end) <= AT_CORNER)
            && points
                .iter()
                .all(|p| plane.signed_distance(*p).abs() <= AT_CORNER)
            && (b - a)
                .cross(c - a)
                .normalize_or_zero()
                .dot(plane.normal())
                .abs()
                > 1.0 - 1e-8
    })
}

/// A slanting cut through a round beam has no corners. Its longest and its shortest place take
/// their part.
fn round_ends(radius: f64, groups: &[Group], mesh: &Mesh) -> Vec<Corner> {
    let Some(bounds) = mesh.bounds() else {
        return Vec::new();
    };
    let slack = 1.0 + 0.01 * radius;
    let mut corners = Vec::new();
    for (index, group) in groups.iter().enumerate() {
        let Some(plane) = group.end else {
            continue;
        };
        let normal = plane.normal();
        let across = DVec3::new(0.0, normal.y, normal.z).normalize_or(DVec3::Z);
        for side in [-1.0, 1.0] {
            let on_rim = DVec3::new(0.0, radius, radius) + across * radius * side;
            let x = (normal.dot(plane.origin()) - normal.dot(on_rim)) / normal.x;
            // The side of the blank that it is nearest to.
            let out = across * side;
            let rim = match (out.y.abs() > out.z.abs(), out.y > 0.0, out.z > 0.0) {
                (true, false, _) => Blank::FRONT,
                (true, true, _) => Blank::BACK,
                (false, _, false) => Blank::UNDER,
                (false, _, true) => Blank::TOP,
            };
            if x >= bounds.min.x - slack && x <= bounds.max.x + slack {
                corners.push(Corner {
                    point: on_rim.with_x(x),
                    known: [true; 3],
                    groups: vec![index],
                    touches: Vec::new(),
                    faces: vec![
                        FaceHere {
                            group: Some(index),
                            face: 0,
                            normal,
                        },
                        FaceHere {
                            group: None,
                            face: rim,
                            normal: out,
                        },
                    ],
                });
            }
        }
    }
    corners
}

/// The extent of the finished part from the blank or from exact corners; the mesh only decides
/// which of them counts.
fn extent(blank: &Blank, mesh: &Mesh, corners: &[Corner]) -> (DVec3, DVec3) {
    let slack = blank.slack();
    let is_round = matches!(blank, Blank::Round { .. });
    let blank = blank.bounds();
    let mesh = mesh.bounds().unwrap_or(blank);
    let side = |axis: DVec3, blank: f64, mesh: f64, outwards: f64| {
        if (mesh - blank) * outwards >= -SAME {
            return blank;
        }
        corners
            .iter()
            .filter_map(|corner| corner.along(axis))
            .filter(|at| (at - mesh).abs() <= slack)
            .fold(None, |best: Option<f64>, at| {
                Some(best.map_or(at, |best| {
                    if (at - best) * outwards > 0.0 {
                        at
                    } else {
                        best
                    }
                }))
            })
            .unwrap_or_else(|| {
                let all = corners.iter().filter(|_| !is_round);
                settled(mesh, outwards, blank, all.map(|c| c.point.dot(axis)))
            })
    };
    let ends = |axis: DVec3| {
        (
            side(axis, blank.min.dot(axis), mesh.min.dot(axis), -1.0),
            side(axis, blank.max.dot(axis), mesh.max.dot(axis), 1.0),
        )
    };
    let (x, y, z) = (ends(DVec3::X), ends(DVec3::Y), ends(DVec3::Z));
    (DVec3::new(x.0, y.0, z.0), DVec3::new(x.1, y.1, z.1))
}

/// Where a view can be broken: between two neighbouring places that a line across the part, a hole
/// or a mark needs.
fn plain_stretches(
    mesh: &Mesh,
    bores: &[Bore],
    marks: &[Mark],
    low: f64,
    high: f64,
) -> Vec<(f64, f64)> {
    let across = mesh
        .edges
        .iter()
        .flat_map(|line| line.iter().zip(line.iter().skip(1)))
        .filter(|(a, b)| (a.y - b.y).abs() > 1e-3 || (a.z - b.z).abs() > 1e-3)
        .map(|(a, b)| (a.x.min(b.x), a.x.max(b.x)));
    let holes = bores.iter().map(|bore| {
        let radius = bore.diameter / 2.0;
        let (from, to) = (bore.entry.x.min(bore.tip.x), bore.entry.x.max(bore.tip.x));
        (from - radius, to + radius)
    });
    let places = marks.iter().map(|mark| (mark.point.x, mark.point.x));
    let mut busy: Vec<(f64, f64)> = across
        .chain(holes)
        .chain(places)
        .chain([(low, low), (high, high)])
        .collect();
    busy.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut plain = Vec::new();
    let mut at = low;
    for (from, to) in busy {
        if from > at + SAME && at < high {
            plain.push((at, from.min(high)));
        }
        at = at.max(to);
    }
    plain
}
