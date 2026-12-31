//! Decides which parts are the same workpiece.
//!
//! Two parts are identical if some proper rotation (no mirroring) of the second one's local frame
//! turns its blank onto the first one's blank and its cuts onto the first one's cuts, within the
//! tolerances, and material, section and (by setting) name agree. Cuts are compared as
//! descriptions: planes by normal and distance, boxes and prisms by their corner points, cylinders
//! by axis end points, direction and diameter. A bore or a box square to the blank counts only as
//! far as it is in the blank, because how far the other timber went on makes no difference to this one. Two other
//! descriptions of the same void are treated as different parts; the net volume only catches the
//! opposite error. Bodies from other
//! programs are the same only if their faces and edges are, one by one, in the same position in the
//! frame.

use std::collections::HashMap;

use frato_geom::{Aabb, Convex, Cut, DVec3, Frame, Shape, SharedBrep};

use crate::error::{ListError, Result};
use crate::part::{PartInput, Section};

/// Lengths, sizes and places that differ by no more than this are the same, in millimetres.
pub const LENGTH_TOLERANCE: f64 = 0.1;
/// Directions that differ by no more than this are the same, in degrees.
pub const ANGLE_TOLERANCE_DEG: f64 = 0.01;

/// Tolerances and options for the identity test.
#[derive(Debug, Clone, PartialEq)]
pub struct IdentitySettings {
    /// Points closer than this are the same point, in millimetres.
    pub length_tolerance: f64,
    /// Directions closer than this are the same direction, in degrees.
    pub angle_tolerance_deg: f64,
    /// Parts with different names are different parts.
    pub compare_names: bool,
    /// If both net volumes are known they may differ by this fraction at most, besides what the
    /// length tolerance on every side of the blank makes of the volume.
    pub volume_tolerance: f64,
}

impl Default for IdentitySettings {
    fn default() -> Self {
        Self {
            length_tolerance: LENGTH_TOLERANCE,
            angle_tolerance_deg: ANGLE_TOLERANCE_DEG,
            compare_names: true,
            volume_tolerance: 1e-3,
        }
    }
}

impl IdentitySettings {
    pub(crate) fn check(&self) -> Result<()> {
        let ok = |v: f64| v.is_finite() && v >= 0.0;
        if !ok(self.length_tolerance) {
            return Err(ListError::BadSetting("length tolerance"));
        }
        if !ok(self.angle_tolerance_deg) || self.angle_tolerance_deg > 45.0 {
            return Err(ListError::BadSetting("angle tolerance"));
        }
        if !ok(self.volume_tolerance) {
            return Err(ListError::BadSetting("volume tolerance"));
        }
        Ok(())
    }
}

/// A part as the first of its equals sees it.
#[derive(Debug, Clone, PartialEq)]
pub struct Twin {
    pub id: u64,
    /// Its local frame, given in the local frame of the first. For the first itself, and for a part
    /// that lies in its frame like the first, that is [`Frame::WORLD`].
    pub frame: Frame,
    /// For each cut of the first the place of the same cut among its own.
    pub cuts: Vec<usize>,
}

/// The groups of [`identical_groups`] with how each part has to be turned to be the first.
pub fn identical_twins(parts: &[PartInput], settings: &IdentitySettings) -> Result<Vec<Vec<Twin>>> {
    let twin = |found: Found| {
        let id = parts.get(found.index).map(|part| part.id)?;
        let frame = found.rigid.frame()?;
        let cuts = found.cuts;
        Some(Twin { id, frame, cuts })
    };
    let groups = compared(parts, settings)?.into_iter();
    Ok(groups
        .map(|group| group.into_iter().filter_map(twin).collect())
        .collect())
}

/// Every way in which a part can be turned so that it is the same workpiece in the same place, given like [`Twin::frame`]. The
/// first one is [`Frame::WORLD`]. A beam without cuts has the turns by 180 degrees about its length, width and height too. A
/// mirror image is no turn. Of the round timbers without cuts, which look the same however far they are turned, only half
/// turns are given, and none of bodies from other programs.
pub fn symmetries(part: &PartInput, settings: &IdentitySettings) -> Result<Vec<Frame>> {
    settings.check()?;
    part.validate()?;
    let own = Prepared::new(part, settings)?;
    let is_known = |known: &Frame, frame: &Frame| {
        (known.x() - frame.x()).length() < 1e-6 && (known.y() - frame.y()).length() < 1e-6
    };
    let mut found = vec![Frame::WORLD];
    for (rigid, _) in own.turns_of(&own, settings) {
        if let Some(frame) = rigid.frame()
            && !found.iter().any(|known| is_known(known, &frame))
        {
            found.push(frame);
        }
    }
    Ok(found)
}

/// Groups of identical parts as element ids. Each group is sorted by id and the groups are ordered
/// by their lowest id, so the result does not depend on the order of `parts`.
pub fn identical_groups(parts: &[PartInput], settings: &IdentitySettings) -> Result<Vec<Vec<u64>>> {
    Ok(clusters(parts, settings)?
        .into_iter()
        .map(|members| {
            members
                .into_iter()
                .filter_map(|index| parts.get(index).map(|p| p.id))
                .collect()
        })
        .collect())
}

/// Indices into `parts`, grouped; see [`identical_groups`].
pub(crate) fn clusters(
    parts: &[PartInput],
    settings: &IdentitySettings,
) -> Result<Vec<Vec<usize>>> {
    let groups = compared(parts, settings)?.into_iter();
    Ok(groups
        .map(|group| group.into_iter().map(|found| found.index).collect())
        .collect())
}

/// One part of a group: its index and how it becomes the first one.
struct Found {
    index: usize,
    rigid: Rigid,
    cuts: Vec<usize>,
}

fn compared(parts: &[PartInput], settings: &IdentitySettings) -> Result<Vec<Vec<Found>>> {
    settings.check()?;
    let mut order: Vec<usize> = (0..parts.len()).collect();
    order.sort_by_key(|&i| parts.get(i).map_or(0, |p| p.id));
    let mut prepared = Vec::with_capacity(parts.len());
    let mut last_id = None;
    for &index in &order {
        let Some(part) = parts.get(index) else {
            continue;
        };
        if last_id == Some(part.id) {
            return Err(ListError::DuplicateId(part.id));
        }
        last_id = Some(part.id);
        part.validate()?;
        prepared.push((index, Prepared::new(part, settings)?));
    }

    // Tolerance is not transitive. Choose between overlapping groups by size, not
    // by arrival: the short and long ends must never share a number via the middle.
    // Keep only distinct witnesses, so a run of identical studs stays linear.
    struct Group<'a> {
        witnesses: Vec<&'a Prepared>,
        members: Vec<usize>,
    }
    let mut by_size: Vec<_> = prepared.iter().enumerate().collect();
    by_size.sort_by_cached_key(|(_, (_, item))| item.size_key());
    let mut buckets: HashMap<BucketKey, Vec<Group>> = HashMap::new();
    for (position, (_, item)) in by_size {
        let groups = buckets
            .entry(item.bucket_key(settings.compare_names))
            .or_default();
        let fits = |other: &&Prepared| *other == item || other.equivalent(item, settings).is_some();
        if let Some(group) = groups.iter_mut().find(|g| g.witnesses.iter().all(fits)) {
            if !group.witnesses.contains(&item) {
                group.witnesses.push(item);
            }
            group.members.push(position);
        } else {
            groups.push(Group {
                witnesses: vec![item],
                members: vec![position],
            });
        }
    }

    // Twin frames and cut indices always refer to the lowest id, even if it
    // was not the smallest blank. Do not compose approximate transformations.
    let mut result = Vec::new();
    for mut group in buckets.into_values().flatten() {
        group.members.sort_unstable();
        let mut members = group.members.iter().filter_map(|&i| prepared.get(i));
        let Some((index, first)) = members.next() else {
            continue;
        };
        let single = |index, item: &Prepared| Found {
            index,
            rigid: Rigid::NONE,
            cuts: (0..item.features.len()).collect(),
        };
        let mut found = vec![single(*index, first)];
        for (index, item) in members {
            if let Some((rigid, cuts)) = first.equivalent(item, settings) {
                found.push(Found {
                    index: *index,
                    rigid,
                    cuts,
                });
            } else {
                // A numerical boundary may admit the reverse turn only.
                result.push(vec![single(*index, item)]);
            }
        }
        result.push(found);
    }
    result.sort_by_key(|g| g.first().and_then(|f| parts.get(f.index)).map(|p| p.id));
    Ok(result)
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct BucketKey {
    material: String,
    name: Option<String>,
    section_rank: u8,
    blank_rank: u8,
    counts: [usize; 4],
}

#[derive(Debug, Clone, PartialEq)]
enum Feature {
    Plane {
        origin: DVec3,
        normal: DVec3,
        rim: Vec<DVec3>,
    },
    Poly {
        points: Vec<DVec3>,
    },
    Cyl {
        a: DVec3,
        b: DVec3,
        radius: f64,
    },
    /// Where its frame lies with X and Y, and the middle of its box.
    Body {
        origin: DVec3,
        x: DVec3,
        y: DVec3,
        middle: DVec3,
        brep: SharedBrep,
    },
}

#[derive(Debug, Clone, PartialEq)]
enum Blank {
    Poly { points: Vec<DVec3>, diameter: f64 },
    Cyl { a: DVec3, b: DVec3, radius: f64 },
    Body(SharedBrep),
}

#[derive(PartialEq)]
struct Prepared {
    material: String,
    profile: String,
    name: String,
    section: Section,
    length: f64,
    net_volume: Option<f64>,
    blank: Blank,
    features: Vec<Feature>,
}

impl Prepared {
    fn new(part: &PartInput, _settings: &IdentitySettings) -> Result<Self> {
        let blank = blank_of(&part.blank);
        let inside = square_box(&part.blank);
        let wood = trimmed_blank(&blank, &part.cuts);
        let features = part
            .cuts
            .iter()
            .map(|cut| feature_of(cut, inside, wood.as_ref()));
        let features: Vec<Feature> = features.collect();
        let finite = match &blank {
            Blank::Poly { points, .. } => points.iter().all(|p| p.is_finite()),
            Blank::Cyl { a, b, radius } => a.is_finite() && b.is_finite() && radius.is_finite(),
            Blank::Body(_) => true,
        } && features.iter().all(|f| match f {
            Feature::Plane { origin, normal, .. } => origin.is_finite() && normal.is_finite(),
            Feature::Poly { points } => points.iter().all(|p| p.is_finite()),
            Feature::Cyl { a, b, radius } => a.is_finite() && b.is_finite() && radius.is_finite(),
            Feature::Body { .. } => true,
        });
        if !finite {
            return Err(ListError::BadValue {
                id: part.id,
                what: "shape",
            });
        }
        Ok(Self {
            material: part.material.clone(),
            profile: part.profile.clone(),
            name: part.name.clone(),
            section: part.section,
            length: part.length,
            net_volume: part.net_volume,
            blank,
            features,
        })
    }

    // Positive dimensions sort like their bit patterns. The ends of a
    // through bore are interchangeable, as is the order of the holes.
    fn size_key(&self) -> ([u64; 3], Vec<[u64; 7]>) {
        let (_, w, h) = self.section.key();
        let mut holes: Vec<_> = self
            .features
            .iter()
            .filter_map(|f| {
                let Feature::Cyl { a, b, radius } = f else {
                    return None;
                };
                let mut ends = [
                    a.to_array().map(f64::to_bits),
                    b.to_array().map(f64::to_bits),
                ];
                ends.sort_unstable();
                let [[x, y, z], [u, v, w]] = ends;
                Some([radius.to_bits(), x, y, z, u, v, w])
            })
            .collect();
        holes.sort_unstable();
        ([self.length, w, h].map(f64::to_bits), holes)
    }

    fn bucket_key(&self, with_name: bool) -> BucketKey {
        let mut counts = [0usize; 4];
        for feature in &self.features {
            let slot = match feature {
                Feature::Plane { .. } => 0,
                Feature::Poly { .. } => 1,
                Feature::Cyl { .. } => 2,
                Feature::Body { .. } => 3,
            };
            if let Some(count) = counts.get_mut(slot) {
                *count += 1;
            }
        }
        BucketKey {
            material: self.material.clone(),
            name: with_name.then(|| self.name.clone()),
            section_rank: self.section.key().0,
            blank_rank: match self.blank {
                Blank::Poly { .. } => 0,
                Blank::Cyl { .. } => 1,
                Blank::Body(_) => 2,
            },
            counts,
        }
    }

    /// How `other` becomes `self`, and for each cut of `self` the one of `other`. `None` if they are
    /// not the same workpiece. Of several ways it is the one that turns `other` least.
    fn equivalent(&self, other: &Self, s: &IdentitySettings) -> Option<(Rigid, Vec<usize>)> {
        self.turns_of(other, s).next()
    }

    /// All the ways in which `other` becomes `self`, the one that turns it least first.
    fn turns_of(
        &self,
        other: &Self,
        s: &IdentitySettings,
    ) -> impl Iterator<Item = (Rigid, Vec<usize>)> {
        let (tol, cos_tol) = (s.length_tolerance, s.angle_tolerance_deg.to_radians().cos());
        let axis = self.axis();
        let candidates = self.candidates(other, s).unwrap_or_default();
        candidates.into_iter().filter_map(move |rigid| {
            if rigid.vec(axis).dot(axis).abs() <= 0.999 {
                return None;
            }
            let moved: Vec<Feature> = other.features.iter().map(|f| rigid.feature(f)).collect();
            let cuts = features_match(&self.features, &moved, tol, cos_tol)?;
            Some((rigid, cuts))
        })
    }

    /// The way that stays the way of the part however it is turned: that of the grain, or square to a panel.
    fn axis(&self) -> DVec3 {
        match self.section {
            Section::Panel { .. } => DVec3::Z,
            _ => DVec3::X,
        }
    }

    /// The turns that bring the blank of `other` onto this one, if the two agree in all but their cuts.
    fn candidates(&self, other: &Self, s: &IdentitySettings) -> Option<Vec<Rigid>> {
        let tol = s.length_tolerance;
        if self.material != other.material
            || self.profile != other.profile
            || (s.compare_names && self.name != other.name)
            || (self.length - other.length).abs() > tol
            || self.features.len() != other.features.len()
        {
            return None;
        }
        let (_, wa, ha) = self.section.key();
        let (_, wb, hb) = other.section.key();
        if self.section.key().0 != other.section.key().0
            || (wa - wb).abs() > tol
            || (ha - hb).abs() > tol
        {
            return None;
        }
        // A batten of 15 x 10.26 mm and one of 15 x 10.34 mm are the same, so their volumes may
        // differ by the 0.08 mm too.
        let surface = 2.0 * (wa * ha + self.length * (wa + ha));
        if let (Some(va), Some(vb)) = (self.net_volume, other.net_volume)
            && (va - vb).abs() > s.volume_tolerance * va.max(vb) + tol * surface
        {
            return None;
        }
        let axis = self.axis();
        let mut candidates = match (&self.blank, &other.blank) {
            (
                Blank::Poly {
                    points: a,
                    diameter: da,
                },
                Blank::Poly {
                    points: b,
                    diameter: db,
                },
            ) => {
                if (da - db).abs() > 2.0 * tol {
                    return None;
                }
                poly_candidates(a, b, axis, tol)
            }
            (
                Blank::Cyl {
                    a: aa,
                    b: ab,
                    radius: ra,
                },
                Blank::Cyl {
                    a: ba,
                    b: bb,
                    radius: rb,
                },
            ) => cyl_candidates(
                Axis {
                    a: *aa,
                    b: *ab,
                    radius: *ra,
                },
                Axis {
                    a: *ba,
                    b: *bb,
                    radius: *rb,
                },
                &self.features,
                &other.features,
                tol,
            ),
            (Blank::Body(a), Blank::Body(b)) if a == b => vec![Rigid::NONE],
            _ => return None,
        };
        // Turns that are the same but for the last digits stay in their order, so that equal parts get the same one.
        let kept = |rigid: &Rigid| ((rigid.c0.x + rigid.c1.y + rigid.c2.z) * 1e6).round();
        candidates.sort_by(|a, b| kept(b).total_cmp(&kept(a)));
        Some(candidates)
    }
}

fn blank_of(shape: &Shape) -> Blank {
    match shape {
        Shape::Cylinder { .. } => {
            let (a, b, radius) = cylinder_parts(shape);
            Blank::Cyl { a, b, radius }
        }
        Shape::Body { brep, .. } => Blank::Body(brep.clone()),
        _ => {
            let points = poly_points(shape);
            let mut diameter = 0.0_f64;
            for p in &points {
                for q in &points {
                    diameter = diameter.max(p.distance(*q));
                }
            }
            Blank::Poly { points, diameter }
        }
    }
}

fn is_square(frame: &Frame) -> bool {
    let axes = [frame.x(), frame.y(), frame.z()];
    axes.iter()
        .all(|axis| axis.abs().max_element() > 1.0 - 1e-12)
}

/// The room of a box that lies along the axes.
fn square_box(shape: &Shape) -> Option<Aabb> {
    match shape {
        Shape::Block { frame, .. } if is_square(frame) => Aabb::around(poly_points(shape)),
        _ => None,
    }
}

/// The ends of a cut face count only as far as the other trims leave it.
/// For non-rectangular stock the enclosing box gives a conservative bound.
fn trimmed_blank(blank: &Blank, cuts: &[Cut]) -> Option<Convex> {
    let mut trims = cuts
        .iter()
        .filter_map(|cut| match cut {
            Cut::Trim(plane) => Some(plane),
            Cut::Remove(_) => None,
        })
        .peekable();
    trims.peek()?;
    let room = match blank {
        Blank::Poly { points, .. } => Aabb::around(points.iter().copied())?,
        Blank::Cyl { a, b, radius } => Aabb {
            min: a.min(*b) - DVec3::splat(*radius),
            max: a.max(*b) + DVec3::splat(*radius),
        },
        Blank::Body(brep) => brep.bounds()?,
    };
    trims.try_fold(Convex::block(room.min, room.max)?, |wood, plane| {
        wood.behind(plane)
    })
}

/// `inside` is the room of the blank, if it is a box along the axes.
fn feature_of(cut: &Cut, inside: Option<Aabb>, wood: Option<&Convex>) -> Feature {
    match cut {
        Cut::Trim(plane) => Feature::Plane {
            origin: plane.origin(),
            normal: plane.normal(),
            rim: wood
                .into_iter()
                .flat_map(Convex::corners)
                .copied()
                .filter(|p| plane.signed_distance(*p).abs() <= 1e-6)
                .collect(),
        },
        Cut::Remove(shape @ Shape::Cylinder { .. }) => {
            let (a, b, radius) = cylinder_parts(shape);
            let (a, b) = inside
                .and_then(|room| bore_in_box(a, b, radius, room))
                .unwrap_or((a, b));
            Feature::Cyl { a, b, radius }
        }
        Cut::Remove(Shape::Body { frame, brep }) => {
            let middle = brep.bounds().map_or(DVec3::ZERO, |bounds| bounds.centre());
            Feature::Body {
                origin: frame.origin(),
                x: frame.x(),
                y: frame.y(),
                middle: frame.point_to_world(middle),
                brep: brep.clone(),
            }
        }
        Cut::Remove(shape) => {
            let mut points = poly_points(shape);
            if let (Some(room), Some(_)) = (inside, square_box(shape)) {
                for point in &mut points {
                    *point = point.clamp(room.min, room.max);
                }
            }
            Feature::Poly { points }
        }
    }
}

/// A slanting drill is not clear when its axis leaves: the last point of
/// the disk must clear the face too. Keep the end points on the same axis.
fn bore_in_box(a: DVec3, b: DVec3, radius: f64, room: Aabb) -> Option<(DVec3, DVec3)> {
    let axis = (b - a).try_normalize()?;
    let mut from = 0.0_f64;
    let mut to = a.distance(b);
    for normal in [DVec3::X, DVec3::Y, DVec3::Z] {
        let along = normal.dot(axis);
        if along.abs() < 1e-12 {
            continue;
        }
        let rim = radius * normal.cross(axis).length();
        let low = (normal.dot(room.min - a) - rim) / along;
        let high = (normal.dot(room.max - a) + rim) / along;
        from = from.max(low.min(high));
        to = to.min(low.max(high));
    }
    // At an edge several faces may bound the same disk.
    let middle = (room.centre() - a).dot(axis);
    let reach = room.size().dot(axis.abs()) / 2.;
    from = from.max(middle - reach);
    to = to.min(middle + reach);
    (from < to).then_some((a + axis * from, a + axis * to))
}

fn cylinder_parts(shape: &Shape) -> (DVec3, DVec3, f64) {
    match shape {
        Shape::Cylinder {
            frame,
            radius,
            height,
        } => (
            frame.point_to_world(DVec3::ZERO),
            frame.point_to_world(DVec3::new(0.0, 0.0, *height)),
            *radius,
        ),
        _ => (DVec3::ZERO, DVec3::ZERO, 0.0),
    }
}

fn poly_points(shape: &Shape) -> Vec<DVec3> {
    match shape {
        Shape::Block { frame, size } => (0..8u8)
            .map(|i| {
                let pick = |bit: u8, extent: f64| if i & bit == 0 { 0.0 } else { extent };
                frame.point_to_world(DVec3::new(
                    pick(1, size.x),
                    pick(2, size.y),
                    pick(4, size.z),
                ))
            })
            .collect(),
        Shape::Prism {
            frame,
            region,
            height,
        } => {
            let mut points = Vec::new();
            for z in [0.0, *height] {
                for corner in region.outer().iter().chain(region.holes().iter().flatten()) {
                    points.push(frame.point_to_world(DVec3::new(corner.x, corner.y, z)));
                }
            }
            points
        }
        Shape::Cylinder { .. } | Shape::Body { .. } => Vec::new(),
    }
}

/// A rigid motion: `p -> to + M (p - from)`, with `M` given by its columns.
#[derive(Debug, Clone, Copy)]
struct Rigid {
    c0: DVec3,
    c1: DVec3,
    c2: DVec3,
    from: DVec3,
    to: DVec3,
}

impl Rigid {
    const NONE: Self = Self {
        c0: DVec3::X,
        c1: DVec3::Y,
        c2: DVec3::Z,
        from: DVec3::ZERO,
        to: DVec3::ZERO,
    };

    fn vec(&self, v: DVec3) -> DVec3 {
        self.c0 * v.x + self.c1 * v.y + self.c2 * v.z
    }

    fn point(&self, p: DVec3) -> DVec3 {
        self.to + self.vec(p - self.from)
    }

    /// The frame that it moves the one of the world to.
    fn frame(&self) -> Option<Frame> {
        let (x, y) = (self.vec(DVec3::X), self.vec(DVec3::Y));
        Frame::new(self.point(DVec3::ZERO), x, y).ok()
    }

    fn between(from_axes: [DVec3; 3], to_axes: [DVec3; 3], from: DVec3, to: DVec3) -> Self {
        let [f0, f1, f2] = from_axes;
        let [t0, t1, t2] = to_axes;
        Self {
            c0: t0 * f0.x + t1 * f1.x + t2 * f2.x,
            c1: t0 * f0.y + t1 * f1.y + t2 * f2.y,
            c2: t0 * f0.z + t1 * f1.z + t2 * f2.z,
            from,
            to,
        }
    }

    /// Followed by a turn of `angle` about the unit vector `axis`.
    fn then_turn(&self, axis: DVec3, angle: f64) -> Self {
        let (sin, cos) = angle.sin_cos();
        let turn = |v: DVec3| v * cos + axis.cross(v) * sin + axis * (axis.dot(v) * (1.0 - cos));
        Self {
            c0: turn(self.c0),
            c1: turn(self.c1),
            c2: turn(self.c2),
            from: self.from,
            to: self.to,
        }
    }

    fn feature(&self, feature: &Feature) -> Feature {
        match feature {
            Feature::Plane {
                origin,
                normal,
                rim,
            } => Feature::Plane {
                origin: self.point(*origin),
                normal: self.vec(*normal),
                rim: rim.iter().map(|p| self.point(*p)).collect(),
            },
            Feature::Poly { points } => Feature::Poly {
                points: points.iter().map(|p| self.point(*p)).collect(),
            },
            Feature::Cyl { a, b, radius } => Feature::Cyl {
                a: self.point(*a),
                b: self.point(*b),
                radius: *radius,
            },
            Feature::Body {
                origin,
                x,
                y,
                middle,
                brep,
            } => Feature::Body {
                origin: self.point(*origin),
                x: self.vec(*x),
                y: self.vec(*y),
                middle: self.point(*middle),
                brep: brep.clone(),
            },
        }
    }
}

fn centroid(points: &[DVec3]) -> DVec3 {
    if points.is_empty() {
        return DVec3::ZERO;
    }
    points.iter().copied().sum::<DVec3>() / points.len() as f64
}

/// A right-handed frame from three points, if they are not on a line.
fn frame_of(p0: DVec3, p1: DVec3, p2: DVec3) -> Option<[DVec3; 3]> {
    let x = (p1 - p0).try_normalize()?;
    let y = (p2 - p0 - x * (p2 - p0).dot(x)).try_normalize()?;
    Some([x, y, x.cross(y)])
}

fn point_sets_match(a: &[DVec3], b: &[DVec3], tol: f64) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut used = vec![false; a.len()];
    b.iter().all(|q| {
        let found = a
            .iter()
            .zip(used.iter_mut())
            .find(|(p, taken)| !**taken && p.distance(*q) <= tol);
        match found {
            Some((_, taken)) => {
                *taken = true;
                true
            }
            None => false,
        }
    })
}

/// The proper rotations that turn blank `b` onto blank `a`, found from a reference triangle of `b`
/// and every congruent triangle of `a`, and kept if all corners agree.
fn poly_candidates(a: &[DVec3], b: &[DVec3], axis: DVec3, tol: f64) -> Vec<Rigid> {
    let mut found = Vec::new();
    let (Some(&v0), true) = (b.first(), a.len() == b.len()) else {
        return found;
    };
    let Some(v1) = b
        .iter()
        .copied()
        .max_by(|p, q| p.distance(v0).total_cmp(&q.distance(v0)))
    else {
        return found;
    };
    let line = (v1 - v0).try_normalize();
    let Some(line) = line else {
        return found;
    };
    let Some(v2) = b.iter().copied().max_by(|p, q| {
        let off = |x: &DVec3| (*x - v0 - line * (*x - v0).dot(line)).length();
        off(p).total_cmp(&off(q))
    }) else {
        return found;
    };
    let Some(fb) = frame_of(v0, v1, v2) else {
        return found;
    };
    let (d01, d02, d12) = (v0.distance(v1), v0.distance(v2), v1.distance(v2));
    let (cb, ca) = (centroid(b), centroid(a));
    for (i, &p0) in a.iter().enumerate() {
        for (j, &p1) in a.iter().enumerate() {
            if i == j || (p0.distance(p1) - d01).abs() > tol {
                continue;
            }
            for (k, &p2) in a.iter().enumerate() {
                if k == i
                    || k == j
                    || (p0.distance(p2) - d02).abs() > tol
                    || (p1.distance(p2) - d12).abs() > tol
                {
                    continue;
                }
                let Some(fa) = frame_of(p0, p1, p2) else {
                    continue;
                };
                let rigid = Rigid::between(fb, fa, cb, ca);
                let moved: Vec<DVec3> = b.iter().map(|p| rigid.point(*p)).collect();
                if rigid.vec(axis).dot(axis).abs() > 0.999 && point_sets_match(a, &moved, tol) {
                    found.push(rigid);
                }
            }
        }
    }
    found
}

#[derive(Clone, Copy)]
struct Axis {
    a: DVec3,
    b: DVec3,
    radius: f64,
}

fn perp(v: DVec3, u: DVec3) -> DVec3 {
    v - u * v.dot(u)
}

/// A direction that fixes the turn about the axis, and whether its sign is arbitrary.
fn radial_reference(feature: &Feature, point: DVec3, u: DVec3, tol: f64) -> Option<(DVec3, bool)> {
    let unit = |v: DVec3, min: f64, ambiguous: bool| {
        (v.length() > min)
            .then(|| v.try_normalize())
            .flatten()
            .map(|d| (d, ambiguous))
    };
    match feature {
        Feature::Plane { normal, .. } => unit(perp(*normal, u), 1e-3, false),
        Feature::Poly { points } => unit(perp(centroid(points) - point, u), tol, false),
        Feature::Cyl { a, b, .. } => unit(perp((*a + *b) * 0.5 - point, u), tol, false)
            .or_else(|| unit(perp(*b - *a, u), 1e-3 * a.distance(*b), true)),
        Feature::Body { middle, .. } => unit(perp(*middle - point, u), tol, false),
    }
}

fn any_perpendicular(u: DVec3) -> DVec3 {
    let helper = if u.x.abs() <= u.y.abs() && u.x.abs() <= u.z.abs() {
        DVec3::X
    } else if u.y.abs() <= u.z.abs() {
        DVec3::Y
    } else {
        DVec3::Z
    };
    u.cross(helper).try_normalize().unwrap_or(DVec3::X)
}

/// Round blanks: any turn about the axis and either end first. The turns to try come from the
/// radial directions of the cuts.
fn cyl_candidates(
    a: Axis,
    b: Axis,
    a_features: &[Feature],
    b_features: &[Feature],
    tol: f64,
) -> Vec<Rigid> {
    let mut found = Vec::new();
    let (la, lb) = (a.a.distance(a.b), b.a.distance(b.b));
    if (a.radius - b.radius).abs() > tol || (la - lb).abs() > tol {
        return found;
    }
    let (Some(ua), Some(ub)) = ((a.b - a.a).try_normalize(), (b.b - b.a).try_normalize()) else {
        return found;
    };
    let (mid_a, mid_b) = ((a.a + a.b) * 0.5, (b.a + b.b) * 0.5);
    let eb = any_perpendicular(ub);
    let b_axes = [ub, eb, ub.cross(eb)];
    let b_ref = b_features
        .iter()
        .find_map(|f| radial_reference(f, mid_b, ub, tol));
    let a_refs: Vec<(DVec3, bool)> = a_features
        .iter()
        .filter_map(|f| radial_reference(f, mid_a, ua, tol))
        .collect();
    for target in [ua, -ua] {
        let ea = any_perpendicular(target);
        let base = Rigid::between(b_axes, [target, ea, target.cross(ea)], mid_b, mid_a);
        let mut angles = vec![0.0];
        if let Some((rb, b_ambiguous)) = b_ref {
            let rb = perp(base.vec(rb), target);
            for (ra, a_ambiguous) in &a_refs {
                let theta = target.dot(rb.cross(*ra)).atan2(rb.dot(*ra));
                angles.push(theta);
                if *a_ambiguous || b_ambiguous {
                    angles.push(theta + std::f64::consts::PI);
                }
            }
        }
        found.extend(
            angles
                .into_iter()
                .take(64)
                .map(|t| base.then_turn(target, t)),
        );
    }
    found
}

fn compatible(a: &Feature, b: &Feature, tol: f64, cos_tol: f64) -> bool {
    match (a, b) {
        (
            Feature::Plane {
                origin: oa,
                normal: na,
                rim: a,
            },
            Feature::Plane {
                origin: ob,
                normal: nb,
                rim: b,
            },
        ) => {
            if a.is_empty() && b.is_empty() {
                // No surviving face to measure. Keep the conservative fallback.
                na.dot(*nb) >= cos_tol && ((*ob - *oa).dot(*na)).abs() <= tol
            } else {
                // Match every corner on both faces. On a slant, the distance
                // to the other plane alone understates how far an edge moved.
                na.dot(*nb) > 0. && point_sets_match(a, b, tol + 1e-8)
            }
        }
        (Feature::Poly { points: pa }, Feature::Poly { points: pb }) => {
            point_sets_match(pa, pb, tol)
        }
        (
            Feature::Cyl {
                a: a0,
                b: a1,
                radius: ra,
            },
            Feature::Cyl {
                a: b0,
                b: b1,
                radius: rb,
            },
        ) => {
            let axis = |a: DVec3, b: DVec3| (b - a).normalize_or_zero();
            2. * (ra - rb).abs() <= tol * (1. + 1e-12)
                && axis(*a0, *a1).dot(axis(*b0, *b1)).abs() >= cos_tol - 1e-14
                && ((a0.distance(*b0) <= tol && a1.distance(*b1) <= tol)
                    || (a0.distance(*b1) <= tol && a1.distance(*b0) <= tol))
        }
        (
            Feature::Body {
                origin: oa,
                x: xa,
                y: ya,
                brep: ba,
                ..
            },
            Feature::Body {
                origin: ob,
                x: xb,
                y: yb,
                brep: bb,
                ..
            },
        ) => {
            ba == bb && oa.distance(*ob) <= tol && xa.dot(*xb) >= cos_tol && ya.dot(*yb) >= cos_tol
        }
        _ => false,
    }
}

/// For every feature of `a` its own partner in `b` (bipartite matching, order is irrelevant).
fn features_match(a: &[Feature], b: &[Feature], tol: f64, cos_tol: f64) -> Option<Vec<usize>> {
    if a.len() != b.len() {
        return None;
    }
    let adjacency: Vec<Vec<usize>> = a
        .iter()
        .map(|fa| {
            b.iter()
                .enumerate()
                .filter(|(_, fb)| compatible(fa, fb, tol, cos_tol))
                .map(|(j, _)| j)
                .collect()
        })
        .collect();
    let mut owner: Vec<Option<usize>> = vec![None; b.len()];
    let all = (0..a.len()).all(|i| {
        let mut seen = vec![false; b.len()];
        augment(i, &adjacency, &mut seen, &mut owner)
    });
    let partner = |i: usize| owner.iter().position(|of| *of == Some(i));
    all.then(|| (0..a.len()).filter_map(partner).collect())
}

fn augment(
    i: usize,
    adjacency: &[Vec<usize>],
    seen: &mut [bool],
    owner: &mut [Option<usize>],
) -> bool {
    let Some(options) = adjacency.get(i) else {
        return false;
    };
    for &j in options {
        match seen.get_mut(j) {
            Some(flag) if !*flag => *flag = true,
            _ => continue,
        }
        let current = owner.get(j).copied().flatten();
        let free = match current {
            None => true,
            Some(other) => augment(other, adjacency, seen, owner),
        };
        if free {
            if let Some(slot) = owner.get_mut(j) {
                *slot = Some(i);
            }
            return true;
        }
    }
    false
}
