//! Finds out whether a body of flat faces is a timber or a sheet that can be worked on like one of
//! ours: a box with straight cuts, or an outline of the same thickness everywhere. Only what comes
//! out exactly the same counts; everything else stays a body.

use frato_geom::brep::Surface;
use frato_geom::{Brep, Carving, DVec2, DVec3, Frame, Plane, Region};

use crate::holes::{Round, filled};
use crate::model::{Drill, Section};
use crate::shape::{
    GAP, axes_along, box_around, directions, enclosed, largest_faces, rings_of_face,
};
use crate::solid::{box_corners, span};

/// Files are rounded: points this close to a side (mm) lie in it.
const NEAR: f64 = 0.005;
/// A timber with more straight cuts than this stays a body.
pub(crate) const MOST_CUTS: usize = 12;
/// With more round holes than this a part is a body.
pub(crate) const MOST_DRILLS: usize = 200;
/// An outline with more corners than this stays a body.
const MOST_CORNERS: usize = 2000;
/// A cut that takes away less than this (mm) is none.
const LEAST_DEPTH: f64 = 1e-4;
/// A timber with notches still has this much of its wood. An I or an angle of steel has less, and is no
/// timber with grooves along it.
const LEAST_WOOD: f64 = 0.5;

/// What the class of an element in the file says about its shape.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Lean {
    Bar,
    Flat,
    Either,
}

/// Uncut material: X from 0 to the length, the section as with [`Section`].
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Blank {
    pub frame: Frame,
    pub section: Section,
    pub length: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Found {
    /// The material, or for a shape of its own the box around it.
    pub blank: Blank,
    /// Straight cuts that make the shape of the blank; what lies on the side of the normal is gone.
    pub cuts: Vec<Plane>,
    /// The planes of notches; what lies on the side of the normals of all planes of one is gone.
    pub notches: Vec<Vec<Plane>>,
    /// Its round holes.
    pub drills: Vec<Drill>,
    /// The shape itself, in the frame of the blank, if the blank with its cuts is not it.
    pub shape: Option<Brep>,
}

impl Blank {
    /// The lowest and the highest corner in its frame.
    pub fn extent(&self) -> (DVec3, DVec3) {
        let (low, high) = self.section.bounds();
        let point = |x: f64, p: DVec2| DVec3::new(x, p.x, p.y);
        (point(0.0, low), point(self.length, high))
    }

    pub fn corners(&self) -> Vec<DVec3> {
        let (low, high) = self.extent();
        box_corners(&self.frame, low, high)
    }

    pub fn block(frame: Frame, size: DVec3) -> Self {
        Self {
            frame,
            section: Section::Rect {
                width: size.y,
                height: size.z,
            },
            length: size.x,
        }
    }
}

/// What a body is. A bar is seen in the axes of `hint` if they fit: they say which way it runs, however
/// short it is. `None` if there is nothing to see of the body.
pub(crate) fn recognise(brep: &Brep, lean: Lean, hint: Option<&Frame>) -> Option<Found> {
    let hint = hint.filter(|_| lean != Lean::Flat);
    if let Some((whole, drills)) = filled(brep, MOST_DRILLS, &Round::Others)
        && let Some(found) = worked(&whole, lean, hint)
    {
        return Some(Found { drills, ..found });
    }
    worked(brep, lean, hint).or_else(|| body(brep, hint))
}

/// The timber or the sheet that the body was worked from, if there is no more to it than straight cuts
/// and notches.
fn worked(brep: &Brep, lean: Lean, hint: Option<&Frame>) -> Option<Found> {
    if is_plain(brep) {
        let faces = largest_faces(brep);
        let along = directions(brep, 4).into_iter();
        let axes: Vec<Frame> = hint
            .copied()
            .into_iter()
            .chain(along.filter_map(|x| axes_along(x, &faces)))
            .collect();
        // Seen another way it is no timber that is shorter than the file draws it: a post with sloping
        // sides would be a short piece with two cuts.
        let depth = hint.and_then(|axes| box_around(brep, axes));
        let depth = depth.map_or(0.0, |(_, size)| size.x - NEAR);
        let bar = |most: usize| {
            let mut found = axes.iter().filter_map(|axes| bar(brep, axes, most));
            found.find(|found| found.blank.length >= depth)
        };
        let notched = || {
            let mut found = axes.iter().filter_map(|axes| notched(brep, axes));
            found.find(|found| found.blank.length >= depth)
        };
        let found = match lean {
            Lean::Bar => bar(MOST_CUTS).or_else(notched),
            Lean::Flat => bar(0)
                .or_else(|| sheet(brep, &faces))
                .or_else(|| bar(MOST_CUTS)),
            Lean::Either => bar(MOST_CUTS)
                .or_else(|| sheet(brep, &faces))
                .or_else(notched),
        };
        return found;
    }
    None
}

/// The body as it is, with the box around it: in the axes of `hint`, or else the smallest one.
pub(crate) fn body(brep: &Brep, hint: Option<&Frame>) -> Option<Found> {
    let axes = match hint {
        Some(axes) => *axes,
        None => lying(brep)?,
    };
    let around = brep.seen_from(&axes).ok()?.bounds()?;
    let frame = axes.moved(axes.vector_to_world(around.min)).ok()?;
    // A single flat face has no height.
    let size = around.size().max(DVec3::splat(GAP));
    Some(Found {
        shape: Some(brep.seen_from(&frame).ok()?),
        blank: Blank::block(frame, size),
        cuts: Vec::new(),
        notches: Vec::new(),
        drills: Vec::new(),
    })
}

/// The axes in which the box around a body is smallest. X runs along the longest line from end to end of
/// an edge, along an axis that something is round about or square to a flat face, and Z square to the
/// largest flat face beside that.
pub(crate) fn lying(brep: &Brep) -> Option<Frame> {
    /// So many ways of each kind are tried.
    const MOST_WAYS: usize = 8;
    /// Another box has to be smaller by this part.
    const SMALLER: f64 = 1e-3;
    /// The length is measured from one end that is square to it to the other. One that runs askew has to
    /// make a box that is smaller by this part: beside a pole that gets thinner it nearly does.
    const ASKEW: f64 = 0.02;
    let point = |vertex: u32| brep.vertices.get(usize::try_from(vertex).ok()?).copied();
    let lines = brep.edges.iter().filter_map(|edge| {
        let [a, b] = edge.vertices;
        let line = point(b)? - point(a)?;
        Some((line, (line.length() / GAP).round()))
    });
    let mut lines: Vec<(DVec3, f64)> = lines.collect();
    // Equal lengths keep the order of the edges.
    lines.sort_by(|a, b| b.1.total_cmp(&a.1));
    let mut lines = lines.into_iter().map(|(line, _)| line);
    let round = brep.faces.iter().filter_map(|face| match &face.surface {
        Surface::Cylinder { frame, .. }
        | Surface::Cone { frame, .. }
        | Surface::Sphere { frame, .. }
        | Surface::Torus { frame, .. } => Some(frame.z()),
        _ => None,
    });
    let faces = largest_faces(brep);
    let normals = faces.iter().map(|(normal, _)| *normal);
    let square: Vec<DVec3> = round.chain(normals).collect();
    let mut others = square.iter().copied();
    let ways: [&mut dyn Iterator<Item = DVec3>; 2] = [&mut lines, &mut others];
    let mut best: Option<(f64, Frame)> = None;
    for ways in ways {
        let mut found: Vec<DVec3> = Vec::new();
        for way in ways.filter_map(DVec3::try_normalize) {
            if found.len() == MOST_WAYS {
                break;
            }
            if found.iter().any(|f| f.dot(way).abs() >= 1.0 - 1e-9) {
                continue;
            }
            // The same body looks the same way, however its edges run.
            let way = if way.element_sum() < 0.0 { -way } else { way };
            found.push(way);
            let axes = axes_along(way, &faces)?;
            let room = brep.seen_from(&axes).ok()?.bounds()?.size();
            let is_square = square.iter().any(|s| s.dot(way).abs() > 1.0 - 1e-9);
            let room = room.element_product() * if is_square { 1.0 } else { 1.0 + ASKEW };
            if best.is_none_or(|(least, _)| room < least * (1.0 - SMALLER)) {
                best = Some((room, axes));
            }
        }
    }
    best.map(|(_, axes)| axes)
}

/// The same for a part whose blank the file knows, if the body lies inside it. `bores`: which of its
/// holes are round.
pub(crate) fn from_blank(brep: &Brep, blank: &Blank, bores: &Round<'_>) -> Option<Found> {
    let (low, high) = blank.extent();
    let (frame, size) = box_around(brep, &blank.frame)?;
    let from = blank.frame.point_to_local(frame.origin());
    if (from - low).min(high - from - size).min_element() < -NEAR {
        return None;
    }
    let made = |cuts: Vec<Plane>, notches: Vec<Vec<Plane>>| Found {
        blank: blank.clone(),
        cuts,
        notches,
        drills: Vec::new(),
        shape: None,
    };
    if is_plain(brep) {
        match &blank.section {
            Section::Rect { .. } => {
                let cut = |brep: &Brep| {
                    let cuts = cuts_of(brep, &blank.frame, low, high, MOST_CUTS);
                    let cuts = cuts.map(|(cuts, _)| made(cuts, Vec::new()));
                    cuts.or_else(|| {
                        let (cuts, notches) = carving_of(brep, &blank.frame, low, high)?;
                        Some(made(cuts, notches))
                    })
                };
                if let Some((whole, drills)) = filled(brep, MOST_DRILLS, bores)
                    && let Some(found) = cut(&whole)
                {
                    return Some(Found { drills, ..found });
                }
                if let Some(found) = cut(brep) {
                    return Some(found);
                }
            }
            Section::Outline(outline) => {
                // An older file has the openings that were drawn, and these are no bores.
                let corner = |corner: &DVec2| {
                    let corner = DVec3::new(0.0, corner.x, corner.y);
                    blank.frame.point_to_world(corner)
                };
                let drawn = outline.holes().iter().flatten().map(corner);
                let older = match bores {
                    Round::Older(_) => Some(Round::Older(drawn.collect())),
                    _ => None,
                };
                let bores = older.as_ref().unwrap_or(bores);
                let sheet = |brep: &Brep| {
                    let (start, end, outline) = drawn_along_x(brep, &blank.frame)?;
                    let is_as_thick = start.abs() <= NEAR && (end - blank.length).abs() <= NEAR;
                    is_as_thick.then(|| Found {
                        blank: Blank {
                            section: Section::Outline(outline),
                            ..blank.clone()
                        },
                        ..made(Vec::new(), Vec::new())
                    })
                };
                if let Some((whole, drills)) = filled(brep, MOST_DRILLS, bores)
                    && let Some(found) = sheet(&whole)
                {
                    return Some(Found { drills, ..found });
                }
                if let Some(found) = sheet(brep) {
                    return Some(found);
                }
            }
            Section::Round { .. } => {}
        }
    }
    if matches!(blank.section, Section::Outline(_)) {
        return body(brep, None);
    }
    Some(Found {
        shape: Some(brep.seen_from(&blank.frame).ok()?),
        ..made(Vec::new(), Vec::new())
    })
}

/// One piece without hollows.
fn is_plain(brep: &Brep) -> bool {
    brep.is_closed()
        && matches!(brep.pieces.as_slice(), [piece] if piece.shells.len() == 1)
        && enclosed(brep) > 0.0
}

/// A timber in these axes with at most so many straight cuts. All four long sides must be there: of a
/// pyramid one could say as well that it is a timber with four cuts.
fn bar(brep: &Brep, axes: &Frame, most: usize) -> Option<Found> {
    let (frame, size) = box_around(brep, axes)?;
    let (cuts, sides) = cuts_of(brep, &frame, DVec3::ZERO, size, most)?;
    let all_long = sides.iter().skip(2).all(|there| *there);
    (all_long && size.min_element() > NEAR).then(|| Found {
        blank: Blank::block(frame, size),
        cuts,
        notches: Vec::new(),
        drills: Vec::new(),
        shape: None,
    })
}

/// A timber in these axes with straight cuts and notches, if they make exactly this body.
fn notched(brep: &Brep, axes: &Frame) -> Option<Found> {
    let (frame, size) = box_around(brep, axes)?;
    if size.min_element() <= NEAR || enclosed(brep) < LEAST_WOOD * size.element_product() {
        return None;
    }
    // Each long side must be there, as with a timber without notches.
    let mut lying = [false; 4];
    for face in &brep.faces {
        let corners = rings_of_face(brep, face).into_iter().flatten();
        let corners: Vec<DVec3> = corners.map(|c| frame.point_to_local(c)).collect();
        let sides = [
            (DVec3::Y, 0.0),
            (DVec3::Y, size.y),
            (DVec3::Z, 0.0),
            (DVec3::Z, size.z),
        ];
        for ((axis, level), lying) in sides.iter().zip(&mut lying) {
            *lying |= corners.iter().all(|c| (c.dot(*axis) - level).abs() <= NEAR);
        }
    }
    if lying != [true; 4] {
        return None;
    }
    let (cuts, notches) = carving_of(brep, &frame, DVec3::ZERO, size)?;
    Some(Found {
        blank: Blank::block(frame, size),
        cuts,
        notches,
        drills: Vec::new(),
        shape: None,
    })
}

/// The straight cuts and the notches that make the body of a box, given like the body.
fn carving_of(
    brep: &Brep,
    frame: &Frame,
    low: DVec3,
    high: DVec3,
) -> Option<(Vec<Plane>, Vec<Vec<Plane>>)> {
    let found = Carving::of(&brep.seen_from(frame).ok()?, low, high, NEAR, MOST_CUTS)?;
    let back = |planes: Vec<Plane>| {
        let planes = planes.iter().map(|plane| {
            let (at, normal) = (plane.origin(), plane.normal());
            Plane::new(frame.point_to_world(at), frame.vector_to_world(normal)).ok()
        });
        planes.collect::<Option<Vec<_>>>()
    };
    let notches = found.notches.into_iter().map(back);
    Some((back(found.cuts)?, notches.collect::<Option<_>>()?))
}

/// The straight cuts that make the body of a box, and which sides of the box it still has: the two
/// ends first. `None` if there is more to it, such as a notch.
///
/// If all corners of a body without hollows lie behind each of its faces, it is what these faces
/// leave of the whole space. If each face lies in a side of the box or in a cut, it is therefore
/// what the cuts leave of the box.
fn cuts_of(
    brep: &Brep,
    frame: &Frame,
    low: DVec3,
    high: DVec3,
    most: usize,
) -> Option<(Vec<Plane>, [bool; 6])> {
    if brep.faces.len() > 6 + most {
        return None;
    }
    let seen: Vec<DVec3> = brep
        .vertices
        .iter()
        .map(|v| frame.point_to_local(*v))
        .collect();
    let sides = [
        (DVec3::NEG_X, -low.x),
        (DVec3::X, high.x),
        (DVec3::NEG_Y, -low.y),
        (DVec3::Y, high.y),
        (DVec3::NEG_Z, -low.z),
        (DVec3::Z, high.z),
    ];
    let mut there = [false; 6];
    let mut cuts = Vec::new();
    for face in &brep.faces {
        let Surface::Plane(plane) = &face.surface else {
            return None;
        };
        let normal = if face.forward { plane.z() } else { -plane.z() };
        let normal = frame.vector_to_local(normal);
        let origin = frame.point_to_local(plane.origin());
        if seen.iter().any(|v| (*v - origin).dot(normal) > NEAR) {
            return None;
        }
        let corners: Vec<DVec3> = rings_of_face(brep, face)
            .into_iter()
            .flatten()
            .map(|corner| frame.point_to_local(corner))
            .collect();
        let in_a_side = sides.iter().zip(&mut there).find(|((out, at), _)| {
            let mut off = corners.iter().map(|corner| corner.dot(*out) - at);
            normal.dot(*out) > 0.9 && off.all(|off| off.abs() <= NEAR)
        });
        if let Some((_, there)) = in_a_side {
            *there = true;
            continue;
        }
        if cuts.len() == most {
            return None;
        }
        // Two cuts that meet at the end of the timber would leave a face as narrow as the file is
        // rounded there, so each runs through the end itself.
        let at_the_end = corners.iter().find_map(|corner| {
            let end = [low.x, high.x]
                .into_iter()
                .find(|end| (corner.x - end).abs() <= NEAR)?;
            Some(corner.with_x(end))
        });
        let through = frame.point_to_world(at_the_end.unwrap_or(origin));
        cuts.push(Plane::new(through, frame.vector_to_world(normal)).ok()?);
    }
    Some((cuts, there))
}

/// A part of the same thickness everywhere, with sides square to its faces. The thickness is its
/// smallest measure.
fn sheet(brep: &Brep, faces: &[(DVec3, f64)]) -> Option<Found> {
    let mut tried: Vec<DVec3> = Vec::new();
    for (up, _) in faces {
        if tried.iter().any(|known| known.dot(*up).abs() > 1.0 - 1e-9) {
            continue;
        }
        if tried.len() == 3 {
            return None;
        }
        tried.push(*up);
        let up = if up.element_sum() < 0.0 { -*up } else { *up };
        let along = directions(brep, 4)
            .into_iter()
            .find(|way| way.dot(up).abs() < 1e-4);
        let Some(axes) = along.and_then(|y| Frame::new(DVec3::ZERO, up, y).ok()) else {
            continue;
        };
        let Some((frame, size)) = box_around(brep, &axes) else {
            continue;
        };
        if size.x > size.y.min(size.z) + NEAR {
            continue;
        }
        if let Some((_, _, outline)) = drawn_along_x(brep, &frame) {
            return Some(Found {
                blank: Blank {
                    frame,
                    section: Section::Outline(outline),
                    length: size.x,
                },
                cuts: Vec::new(),
                notches: Vec::new(),
                drills: Vec::new(),
                shape: None,
            });
        }
    }
    None
}

/// Where a body starts and ends along the X axis of a frame and its outline in Y and Z, if it is the
/// same everywhere between.
fn drawn_along_x(brep: &Brep, frame: &Frame) -> Option<(f64, f64, Region)> {
    if brep.vertices.len() > 2 * MOST_CORNERS {
        return None;
    }
    let seen: Vec<DVec3> = brep
        .vertices
        .iter()
        .map(|v| frame.point_to_local(*v))
        .collect();
    let (start, end) = span(seen.iter().map(|corner| corner.x));
    let is_at = |corner: &DVec3, place: f64| (corner.x - place).abs() <= NEAR;
    let flat = |corner: &DVec3| DVec2::new(corner.y, corner.z);
    let (low, high): (Vec<&DVec3>, Vec<&DVec3>) =
        seen.iter().partition(|corner| is_at(corner, start));
    let matches = |corner: &&DVec3| low.iter().any(|c| flat(c).distance(flat(corner)) <= NEAR);
    let straight = low.len() == high.len()
        && high.iter().all(|corner| is_at(corner, end))
        && high.iter().all(matches);
    if !straight || end - start <= 2.0 * NEAR {
        return None;
    }
    let (mut first, mut last) = (None, 0);
    for face in &brep.faces {
        let Surface::Plane(plane) = &face.surface else {
            return None;
        };
        let rings = rings_of_face(brep, face);
        let rings: Vec<Vec<DVec3>> = rings
            .iter()
            .map(|ring| ring.iter().map(|c| frame.point_to_local(*c)).collect())
            .collect();
        let mut corners = rings.iter().flatten();
        if corners.clone().all(|corner| is_at(corner, start)) {
            if first.replace(rings).is_some() {
                return None;
            }
        } else if corners.all(|corner| is_at(corner, end)) {
            last += 1;
        } else if plane.z().dot(frame.x()).abs() > 1e-4 {
            return None;
        }
    }
    let mut rings: Vec<Vec<DVec2>> = first
        .filter(|_| last == 1)?
        .iter()
        .map(|ring| ring.iter().map(flat).collect())
        .collect();
    // The outline is the ring that reaches farthest.
    let reach = |ring: &Vec<DVec2>| span(ring.iter().map(|corner| corner.x)).1;
    rings.sort_by(|a, b| reach(b).total_cmp(&reach(a)));
    let mut rings = rings.into_iter();
    let outline = Region::new(rings.next()?, rings.collect()).ok()?;
    Some((start, end, outline))
}

/// Takes away what cuts take wholly off the blank, so that it is no longer than the part needs, and
/// the cuts that then only touch it. A bar keeps its section. `None` if nothing is left.
pub(crate) fn trimmed(blank: Blank, cuts: Vec<Plane>, lean: Lean) -> Option<(Blank, Vec<Plane>)> {
    let (low, high) = blank.extent();
    let mut local = Vec::with_capacity(cuts.len());
    for cut in cuts {
        let normal = blank.frame.vector_to_local(cut.normal());
        let level = normal.dot(blank.frame.point_to_local(cut.origin()));
        local.push((cut, normal, level));
    }
    let sides = [
        (DVec3::NEG_X, -low.x),
        (DVec3::X, high.x),
        (DVec3::NEG_Y, -low.y),
        (DVec3::Y, high.y),
        (DVec3::NEG_Z, -low.z),
        (DVec3::Z, high.z),
    ];
    let planes: Vec<(DVec3, f64)> = sides
        .into_iter()
        .chain(local.iter().map(|(_, normal, level)| (*normal, *level)))
        .collect();
    // The corners of what is left: where three planes meet behind all others.
    let mut left: Option<(DVec3, DVec3)> = None;
    for (i, (a, p)) in planes.iter().enumerate() {
        for (j, (b, q)) in planes.iter().enumerate().skip(i + 1) {
            for (c, r) in planes.iter().skip(j + 1) {
                let whole = a.dot(b.cross(*c));
                if whole.abs() < 1e-9 {
                    continue;
                }
                let corner = (b.cross(*c) * *p + c.cross(*a) * *q + a.cross(*b) * *r) / whole;
                if planes.iter().all(|(n, at)| n.dot(corner) <= at + 1e-6) {
                    left = Some(left.map_or((corner, corner), |(low, high)| {
                        (low.min(corner), high.max(corner))
                    }));
                }
            }
        }
    }
    let (from, to) = left?;
    if (to - from).min_element() <= LEAST_DEPTH {
        return None;
    }
    let blank = match &blank.section {
        Section::Rect { .. } | Section::Round { .. } => {
            let flat = lean == Lean::Flat && matches!(blank.section, Section::Rect { .. });
            let (from, to) = if flat {
                (from, to)
            } else {
                (low.with_x(from.x), high.with_x(to.x))
            };
            let by = blank.frame.vector_to_world(from - low);
            let section = match blank.section {
                Section::Rect { .. } => Section::Rect {
                    width: to.y - from.y,
                    height: to.z - from.z,
                },
                ref other => other.clone(),
            };
            Blank {
                frame: blank.frame.moved(by).ok()?,
                section,
                length: to.x - from.x,
            }
        }
        Section::Outline(_) => blank,
    };
    let corners = blank.corners();
    let cuts = local.into_iter().map(|(cut, ..)| cut).filter(|cut| {
        let mut ahead = corners.iter().map(|corner| cut.signed_distance(*corner));
        ahead.any(|ahead| ahead > LEAST_DEPTH)
    });
    let cuts = cuts.collect();
    Some((blank, cuts))
}
