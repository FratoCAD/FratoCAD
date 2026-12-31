//! A part of the file as a timber or a sheet of ours.

use std::collections::BTreeMap;

use frato_geom::{DVec2, DVec3, Frame, Plane, Region};
use frato_kernel::Solid;
use frato_timber::{Kind, Model, Section};

use super::cuts::{Reading, aligned_pockets, is_leaning_lap, read as read_cut};
use super::settle::settle;
use super::tree::{FileInfo, Tag};
use super::{Gone, ReadPart, Unread};
use crate::side::Dims;

/// A part without an outline is a sheet if it is at least this wide and so many times wider than thick (mm).
const SHEET: (f64, f64) = (300.0, 5.0);
/// Chords of an arc leave it by no more than this, in mm.
const CHORD: f64 = 0.05;
/// Most chords of one arc.
const MOST_CHORDS: f64 = 90.0;
/// Two sizes that differ by less are the same, in mm.
const SAME: f64 = 1e-3;
/// Our own attributes begin like this and are none of the user.
const OURS: &str = "FratoCAD.";

pub(super) fn joint_ids(tag: &Tag) -> impl Iterator<Item = &str> {
    tag.all("UserAttributes", "UserAttribute")
        .filter(|a| a.attr("Name") == "FratoCAD.Joint")
        .flat_map(|a| a.attr("Value").split(','))
        .filter(|id| !id.is_empty())
}

/// `None` if its sizes make no part.
pub(super) fn part(
    tag: &Tag,
    count: usize,
    tenons: &BTreeMap<String, f64>,
    info: &FileInfo,
) -> Option<ReadPart> {
    let size = |name: &str| tag.attr_number(name).filter(|size| *size > 0.0);
    let dims = Dims {
        length: size("Length")?,
        hy: size("Height")?,
        wz: size("Width")?,
        // X along the part, Z over its height: a rafter stands upright in its own frame, a sheet lies with its
        // outline on top.
        place: Frame::new(DVec3::Y * size("Width")?, DVec3::X, DVec3::Z).ok()?,
    };
    let mut unread = Unread::default();
    let user: Vec<(String, String)> = tag
        .all("UserAttributes", "UserAttribute")
        .map(|own| (own.attr("Name").to_owned(), own.attr("Value").to_owned()))
        .collect();
    let ours = |name: &str| {
        let mut own = user.iter();
        let found = own.find(|(key, _)| key.strip_prefix(OURS) == Some(name));
        found.map(|(_, value)| value.as_str())
    };
    let (outlined, used) = outline(tag, &dims, &mut unread);
    let kind = match outlined {
        Some(outline) => Kind::Panel {
            outline,
            thickness: dims.hy,
        },
        None if is_wide(&dims) => Kind::Panel {
            outline: Region::rectangle(dims.length, dims.wz).ok()?,
            thickness: dims.hy,
        },
        None => Kind::Beam {
            section: section(&dims, ours("Section")),
            length: dims.length,
        },
    };
    let own_planes: Vec<(u32, Frame)> = tag
        .all("UserReferencePlanes", "UserReferencePlane")
        .filter_map(|plane| Some((plane.attr("ID").parse().ok()?, position(plane)?)))
        .collect();
    let mut cuts = Vec::new();
    let mut pockets = Vec::new();
    let mut wrong_laps = 0;
    let left = processings(tag).enumerate();
    for (_, processing) in left.filter(|(at, _)| !used.contains(at)) {
        let mate = joint_ids(processing).find_map(|id| tenons.get(id).copied());
        let was_level = info.has_level_laps() && is_leaning_lap(processing);
        match read_cut(
            processing,
            &own_planes,
            &dims,
            mate,
            info.is_2_0(),
            was_level,
        ) {
            Reading::Mark => unread.marks += 1,
            Reading::Unknown => *unread.kinds.entry(processing.name.clone()).or_default() += 1,
            Reading::Cuts(found, partly) => {
                wrong_laps += usize::from(was_level && !found.is_empty());
                unread.partly += usize::from(partly);
                unread.idle += usize::from(found.is_empty());
                if processing.name == "Pocket" && matches!(found.as_slice(), [Gone::Between(_)]) {
                    pockets.push(cuts.len());
                }
                let found = found.iter().map(|cut| in_element(cut, &dims));
                cuts.extend(found.collect::<Option<Vec<Gone>>>()?);
            }
        }
    }
    let frames: Vec<Frame> = tag
        .all("Transformations", "Transformation")
        .filter_map(|place| {
            let lies = position(place)?;
            // The frame of the element, in which `place` is that of the part.
            let own = dims.place.relative(&Frame::WORLD).ok()?;
            lies.compose(&own).ok()
        })
        .collect();
    let elements = ours("Elements").map(str::to_owned);
    let first = elements.as_deref().map(|ids| {
        let first = ids.split(',').next().unwrap_or_default();
        first.trim().to_owned()
    });
    let number = tag.attr("SingleMemberNumber");
    let name = tag.attr("Designation");
    let mut part = ReadPart {
        kind,
        size: DVec3::new(dims.length, dims.wz, dims.hy),
        loose: count.saturating_sub(frames.len()),
        frames,
        cuts,
        // A timber without a name goes by the one that the program gives it.
        name: if first.as_deref() == Some(name) {
            String::new()
        } else {
            name.to_owned()
        },
        storey: tag.attr("Storey").to_owned(),
        group: tag.attr("Group").to_owned(),
        subgroup: tag.attr("Package").to_owned(),
        material: tag.attr("Material").to_owned(),
        comment: tag.attr("Comment").to_owned(),
        number: number.to_owned(),
        is_ours: first.is_some(),
        // Without part numbers our files have the code of the first timber there.
        is_numbered: first.is_some_and(|first| first.trim_start_matches('E') != number),
        user: user
            .into_iter()
            .filter(|(name, _)| !name.is_empty() && !name.starts_with(OURS))
            .collect(),
        unread,
        wrong_laps,
    };
    if let Some(aligned) = aligned_pockets(&part.cuts, &pockets, part.size) {
        let original = std::mem::replace(&mut part.cuts, aligned);
        let idle = settle(&mut part.cuts, &part.kind);
        if builds(&part).is_some() {
            part.unread.idle += idle;
            return Some(part);
        }
        part.cuts = original;
    }
    part.unread.idle += settle(&mut part.cuts, &part.kind);
    Some(part)
}

/// Check the complete cut sequence, not just the two notches in isolation.
fn builds(part: &ReadPart) -> Option<()> {
    let mut model = Model::new();
    let frame = part.frames.first().copied().unwrap_or(Frame::WORLD);
    let id = model.add_element(part.element(frame).ok()?).ok()?;
    for joint in part.joints(id, &frame) {
        model.add_joint(joint).ok()?;
    }
    let timber = model.part(id).ok()?;
    if !timber.issues.is_empty() {
        return None;
    }
    let cuts: Vec<_> = timber.cuts.into_iter().map(|c| c.cut).collect();
    Solid::build(&timber.blank, &cuts).ok()?;
    Some(())
}

/// Our own files say how a square timber lies and whether it is round.
fn section(dims: &Dims, ours: Option<&str>) -> Section {
    let round = ours.and_then(|text| text.strip_prefix('d')?.parse::<f64>().ok());
    let is_like = |size: f64| (dims.wz - size).abs() < SAME && (dims.hy - size).abs() < SAME;
    match round.filter(|diameter| is_like(*diameter)) {
        Some(diameter) => Section::Round { diameter },
        None => Section::Rect {
            width: dims.wz,
            height: dims.hy,
        },
    }
}

/// The `Position` in a transformation or a reference plane.
fn position(tag: &Tag) -> Option<Frame> {
    let position = tag.kid("Position")?;
    let vector = |name: &str| point(position.kid(name)?);
    Frame::new(
        vector("ReferencePoint")?,
        vector("XVector")?,
        vector("YVector")?,
    )
    .ok()
}

fn point(tag: &Tag) -> Option<DVec3> {
    let along = |name: &str| match tag.attr(name) {
        "" => Some(0.0),
        _ => tag.attr_number(name),
    };
    Some(DVec3::new(along("X")?, along("Y")?, along("Z")?))
}

/// From the part's own system into that of the element.
fn in_element(cut: &Gone, dims: &Dims) -> Option<Gone> {
    let place = &dims.place;
    let turned = |plane: &Plane| {
        let at = place.point_to_world(plane.origin());
        Plane::new(at, place.vector_to_world(plane.normal())).ok()
    };
    Some(match cut {
        Gone::Behind(plane) => Gone::Behind(turned(plane)?),
        Gone::Between(planes) => Gone::Between(planes.iter().map(turned).collect::<Option<_>>()?),
        Gone::Bore {
            origin,
            direction,
            diameter,
            depth,
        } => Gone::Bore {
            origin: place.point_to_world(*origin),
            direction: place.vector_to_world(*direction),
            diameter: *diameter,
            depth: *depth,
        },
    })
}

/// The outline of a sheet with its holes, and which of its processings are in it.
fn outline(tag: &Tag, dims: &Dims, unread: &mut Unread) -> (Option<Region>, Vec<usize>) {
    let on = |side: &str| {
        let mut all = tag.all("Outlines", "Outline");
        all.find(|own| own.attr("ReferencePlaneID") == side)
    };
    let drawn = on("3").or_else(|| on("1"));
    let mut outer = None;
    let mut holes = Vec::new();
    if let Some(own) = drawn {
        let all = std::iter::once(own).chain(own.all("Apertures", "Aperture"));
        let rings: Vec<_> = all
            .map(|ring| contour(ring.kid("Contour")?, own, dims))
            .collect();
        let whole = rings.iter().filter(|ring| matches!(ring, Some((_, true))));
        unread.outlines += rings.len() - whole.count();
        let mut rings = rings.into_iter();
        outer = rings.next().flatten().map(|(points, _)| points);
        holes.extend(rings.flatten().map(|(points, _)| points));
    }
    // Many programs write a sheet as its box, and saw its outline and its openings out as free contours.
    let mut used = Vec::new();
    let is_sheet = drawn.is_some() || is_wide(dims);
    for (at, processing) in processings(tag).enumerate() {
        match sawn(processing, dims) {
            Some((points, true)) => {
                outer = Some(points);
                used.push(at);
            }
            Some((points, false)) if is_sheet => {
                holes.push(points);
                used.push(at);
            }
            _ => {}
        }
    }
    if drawn.is_none() && used.is_empty() {
        return (None, used);
    }
    let whole = Region::rectangle(dims.length, dims.wz).ok();
    let outer = outer.or_else(|| Some(whole.as_ref()?.outer().to_vec()));
    let region = outer.and_then(|outer| {
        let region = Region::new(outer.clone(), holes).ok();
        region.or_else(|| {
            unread.outlines += 1;
            Region::new(outer, Vec::new()).ok()
        })
    });
    if region.is_none() {
        unread.outlines += 1;
    }
    (region.or(whole), used)
}

/// A free contour that goes right through the sheet, and whether the wood in it is what stays.
fn sawn(processing: &Tag, dims: &Dims) -> Option<(Vec<DVec2>, bool)> {
    if processing.name != "FreeContour" {
        return None;
    }
    let line = processing.kid("Contour")?;
    let depth = line.attr_number("Depth").filter(|depth| *depth > 0.0);
    let is_through = match (depth, line.attr_yes_or("DepthBounded", depth.is_some())) {
        (Some(depth), true) => depth >= dims.hy - SAME,
        (None, true) => false,
        (_, false) => true,
    };
    if !is_through || !is_closed(line)? {
        return None;
    }
    let (points, is_plain) = contour(line, processing, dims)?;
    if !is_plain {
        return None;
    }
    if processing.attr_yes_or("CounterSink", false) {
        return Some((points, false));
    }
    // The tool runs in what goes: on the left of a line that turns to the left it is inside.
    let is_left = match processing.attr("ToolPosition") {
        "left" => true,
        "right" => false,
        _ => return None,
    };
    let next = points.iter().cycle().skip(1);
    let area: f64 = points.iter().zip(next).map(|(a, b)| a.perp_dot(*b)).sum();
    // Seen from below, the side turns the other way round.
    let turns_left = (area > 0.0) != (processing.attr("ReferencePlaneID") == "1");
    Some((points, is_left != turns_left))
}

fn is_closed(line: &Tag) -> Option<bool> {
    let last = line.kids.last()?.kid("EndPoint")?;
    let ends = point(line.kid("StartPoint")?)?.distance(point(last)?);
    Some(ends < SAME)
}

/// The corners of a contour on side 3 or 1 of `on` in the frame of the element, arcs as chords, and whether all of
/// it is in them.
fn contour(tag: &Tag, on: &Tag, dims: &Dims) -> Option<(Vec<DVec2>, bool)> {
    // The angle by which an edge leans; it is square to the sheet here.
    let is_upright = |tag: &Tag| {
        let lean = tag.attr("Inclination");
        lean.is_empty() || lean.parse().is_ok_and(|lean: f64| lean.abs() < 1e-3)
    };
    let mut is_plain = is_upright(tag);
    let mut points: Vec<DVec2> = Vec::new();
    for step in &tag.kids {
        if step.name == "StartPoint" {
            points = vec![point(step)?.truncate()];
            continue;
        }
        let last = *points.last()?;
        let to = |name: &str| Some(point(step.kid(name)?)?.truncate());
        match step.name.as_str() {
            "Line" => points.push(to("EndPoint")?),
            "Arc" => points.extend(chords(last, to("PointOnArc")?, to("EndPoint")?)),
            _ => is_plain = false,
        }
        is_plain &= is_upright(step);
    }
    points.dedup_by(|a, b| a.distance(*b) < SAME);
    while points.len() > 1 && points.first()?.distance(*points.last()?) < SAME {
        points.pop();
    }
    match on.attr("ReferencePlaneID") {
        "3" => {}
        "1" => {
            for point in &mut points {
                point.y = dims.wz - point.y;
            }
        }
        _ => return None,
    }
    (points.len() >= 3).then_some((points, is_plain))
}

fn processings(tag: &Tag) -> impl Iterator<Item = &Tag> {
    let all = tag.kids.iter().filter(|kid| kid.name == "Processings");
    all.flat_map(|all| &all.kids)
}

/// Whether a part without an outline is a sheet.
fn is_wide(dims: &Dims) -> bool {
    dims.wz >= SHEET.0 && dims.wz >= dims.hy * SHEET.1
}

/// The points of an arc behind its first one.
fn chords(from: DVec2, over: DVec2, to: DVec2) -> Vec<DVec2> {
    let (a, b) = (over - from, to - from);
    let twice = 2.0 * a.perp_dot(b);
    if twice.abs() < SAME {
        return vec![to];
    }
    let centre = (a.length_squared() * b.perp() - b.length_squared() * a.perp()) / -twice;
    let radius = centre.length();
    // The way from the first point over the middle one to the last, counted in its own direction.
    let turn = std::f64::consts::TAU;
    let around = |p: DVec2| (-centre).angle_to(p - centre).rem_euclid(turn);
    let whole = around(b);
    let whole = if around(a) <= whole {
        whole
    } else {
        whole - turn
    };
    let step = 2.0 * (1.0 - CHORD / radius).clamp(-1.0, 1.0).acos();
    let count = (whole.abs() / step).ceil().clamp(1.0, MOST_CHORDS);
    let mut points = Vec::new();
    let mut at = 1.0;
    while at < count {
        let there = DVec2::from_angle(whole * at / count).rotate(-centre);
        points.push(from + centre + there);
        at += 1.0;
    }
    points.push(to);
    points
}
