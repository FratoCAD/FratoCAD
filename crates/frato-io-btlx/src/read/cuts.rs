//! What a processing takes out of the wood, from its parameters. `docs/specs/btlx.md`, section 4, says how they are
//! understood. A processing whose parameters can be meant in two ways is not read: the caller names it.

use std::f64::consts::{FRAC_PI_2, PI};

use frato_geom::{Aabb, Convex, DVec2, DVec3, Frame, Plane};
use frato_timber::tenon_strokes;

use super::Gone;
use super::defaults::{limit, value};
use super::tree::{Tag, finite, yes};
use crate::boxes::UPRIGHT;
use crate::side::{Dims, RefSide};

/// What came of a processing.
#[derive(Debug, PartialEq)]
pub(super) enum Reading {
    /// The wood that goes, in part coordinates, and whether something of the processing is not in it.
    Cuts(Vec<Gone>, bool),
    /// It marks the wood and takes none away.
    Mark,
    Unknown,
}

/// Numbers of the file, in degrees or millimetres, are the same within this.
const SAME: f64 = 1e-6;
/// Less wood than this is none, in mm³.
const NOTHING: f64 = 1.0;
/// A cut that leaves less than this share of the blank leaves nothing.
const ALL: f64 = 1e-5;

/// A `Lap` whose start face is not upright. Its floor leans with it.
pub(super) fn is_leaning_lap(tag: &Tag) -> bool {
    let inclination = finite(value(tag, "Inclination", None));
    tag.name == "Lap" && inclination.is_some_and(|angle| angle.to_radians().cos().abs() > UPRIGHT)
}

/// `is_2_0`: whether the file is of version 2.0 of the format, if that is known. `was_level`: the floor of this lap was meant parallel to the side, see `is_leaning_lap`.
pub(super) fn read(
    tag: &Tag,
    planes: &[(u32, Frame)],
    dims: &Dims,
    mate: Option<f64>,
    is_2_0: Option<bool>,
    was_level: bool,
) -> Reading {
    // Rows of fasteners do not tell the rule that they came from. `StapleContour` is what 2.4 calls a `CrampContour`.
    if matches!(
        tag.name.as_str(),
        "Marking" | "Text" | "NailContour" | "CrampContour" | "StapleContour" | "ScrewContour"
    ) {
        return Reading::Mark;
    }
    let Some(spot) = Spot::of(tag, planes, dims, is_2_0) else {
        return Reading::Unknown;
    };
    let read = match tag.name.as_str() {
        "JackRafterCut" => spot.jack_rafter_cut(),
        "LongitudinalCut" => spot.longitudinal_cut(),
        "DoubleCut" => spot.double_cut(),
        "Drilling" => spot.drilling(),
        "Lap" => spot.lap(was_level),
        "Mortise" => spot.mortise(mate),
        "Tenon" => spot.tenon(),
        "BirdsMouth" => spot.birds_mouth(),
        "Pocket" => spot.pocket(),
        "SimpleScarf" => spot.simple_scarf(),
        "StepJointNotch" => spot.step_joint_notch(),
        _ => None,
    };
    let Some((cuts, partly)) = read else {
        return Reading::Unknown;
    };
    let Some(blank) = Convex::block(DVec3::ZERO, DVec3::new(dims.length, dims.hy, dims.wz)) else {
        return Reading::Unknown;
    };
    // The faces of a tenon that stands at the edge have no wood beside them.
    let mut left = Vec::new();
    for cut in cuts {
        match share(&cut, &blank) {
            Some(gone) if gone > blank.volume() * (1.0 - ALL) => return Reading::Unknown,
            Some(gone) if gone > NOTHING => left.push(cut),
            _ => {}
        }
    }
    Reading::Cuts(left, partly)
}

/// How much of the blank goes. For a hole it is only a number between nothing and all.
fn share(cut: &Gone, blank: &Convex) -> Option<f64> {
    let gone = match cut {
        Gone::Behind(plane) => blank.in_front(plane)?,
        Gone::Between(planes) => clipped(planes, blank)?,
        Gone::Bore { .. } => return Some(blank.volume() / 2.0),
    };
    Some(gone.volume())
}

fn clipped(faces: &[Plane], blank: &Convex) -> Option<Convex> {
    faces
        .iter()
        .try_fold(blank.clone(), |left, plane| left.in_front(plane))
}

/// BTLx 2.1, pp. 46–47: with a right internal angle, length follows the rotated X,
/// width follows Y, and the limits refer to those axes. Neither has to be longer.
/// Two pockets may therefore describe the same plane from different corners and
/// with different axes. Rounding leaves a sliver where the second cut meets the first.
/// Reuse common faces of pockets whose extents overlap, only within this part.
#[derive(Default)]
struct Pockets {
    earlier: Vec<(Aabb, Vec<Plane>)>,
    pairs: usize,
}

/// A separate set of cuts only when a pocket really changes. The original remains
/// available until the timber with the shared planes has been built.
pub(super) fn aligned_pockets(cuts: &[Gone], indices: &[usize], size: DVec3) -> Option<Vec<Gone>> {
    if indices.len() < 2 {
        return None;
    }
    let blank = Convex::block(DVec3::ZERO, size)?;
    let mut pockets = Pockets::default();
    let mut candidate = None;
    for &index in indices {
        if let Some(Gone::Between(faces)) = cuts.get(index)
            && let Some(aligned) = pockets.align(faces, &blank)
        {
            let changed = candidate.get_or_insert_with(|| cuts.to_vec());
            *changed.get_mut(index)? = Gone::Between(aligned);
        }
    }
    candidate
}

impl Pockets {
    fn align(&mut self, faces: &[Plane], blank: &Convex) -> Option<Vec<Plane>> {
        // Bound the work on files with thousands of pockets in a single part.
        self.pairs += self.earlier.len();
        if self.pairs > 200_000 {
            return None;
        }
        let wood = clipped(faces, blank)?;
        let bounds = Aabb::around(wood.corners().iter().copied())?;
        let mut aligned = Vec::with_capacity(faces.len());
        let mut shared = 0;
        for face in faces {
            // Same sense, and no more than a micron apart anywhere in the blank:
            // the difference of the signed distances is affine, so the corners suffice.
            let same = |other: &&Plane| {
                face.normal().dot(other.normal()) >= crate::bounds::SAME
                    && blank.corners().iter().all(|&at| {
                        (face.signed_distance(at) - other.signed_distance(at)).abs() <= 0.001
                    })
            };
            let mut candidates = self
                .earlier
                .iter()
                .filter(|(area, _)| area.overlaps(&bounds))
                .flat_map(|(_, planes)| planes);
            if let Some(other) = candidates.find(same) {
                // Recess::tool takes the first two independent normals for its axes.
                // A far wall rounded separately would turn the shared walls away again.
                aligned.insert(shared, *other);
                shared += 1;
            } else {
                aligned.push(*face);
            }
        }
        let changed = if aligned != faces {
            let volume = clipped(&aligned, blank)?.volume();
            if volume <= NOTHING || volume > blank.volume() * (1.0 - ALL) {
                return None;
            }
            Some(aligned.clone())
        } else {
            None
        };
        self.earlier.push((bounds, aligned));
        changed
    }
}

type Cuts = Option<(Vec<Gone>, bool)>;

/// A processing at its reference side.
struct Spot<'a> {
    tag: &'a Tag,
    is_2_0: Option<bool>,
    side: RefSide,
    /// How thick the part is under the side, if it is one of the six.
    thick: Option<f64>,
}

/// Turned about a unit axis, counter-clockwise seen against it.
fn turned(v: DVec3, axis: DVec3, angle: f64) -> DVec3 {
    let (sin, cos) = angle.sin_cos();
    v * cos + axis.cross(v) * sin + axis * axis.dot(v) * (1.0 - cos)
}

/// The direction of what goes behind a face with this angle pair, in the coordinates of the side.
fn slanting(angle: f64, inclination: f64, end: bool) -> DVec3 {
    let (h, v) = if end {
        (FRAC_PI_2 - angle, FRAC_PI_2 - inclination)
    } else {
        (angle - FRAC_PI_2, inclination - FRAC_PI_2)
    };
    let away = DVec3::new(h.cos() * v.cos(), h.sin() * v.cos(), -v.sin());
    if end { away } else { -away }
}

impl<'a> Spot<'a> {
    fn of(
        tag: &'a Tag,
        planes: &[(u32, Frame)],
        dims: &Dims,
        is_2_0: Option<bool>,
    ) -> Option<Self> {
        let id: u32 = tag.attr("ReferencePlaneID").parse().ok()?;
        let own = u8::try_from(id)
            .ok()
            .and_then(|id| dims.side(id).zip(Some(id)));
        let (side, thick) = match own {
            Some((side, id)) => (side, Some(dims.thickness(id))),
            None => {
                let (_, frame) = planes.iter().find(|(own, _)| *own == id)?;
                let side = RefSide {
                    o: frame.origin(),
                    x: frame.x(),
                    y: frame.y(),
                    z: frame.z(),
                };
                (side, None)
            }
        };
        Some(Self {
            tag,
            is_2_0,
            side,
            thick,
        })
    }

    fn point(&self, at: DVec3) -> DVec3 {
        self.side.o + self.way(at)
    }

    fn way(&self, v: DVec3) -> DVec3 {
        self.side.x * v.x + self.side.y * v.y + self.side.z * v.z
    }

    /// A plane through a point of the side; the wood that it points to goes.
    fn plane(&self, (at, away): (DVec3, DVec3)) -> Option<Plane> {
        Plane::new(self.point(at), self.way(away)).ok()
    }

    fn behind(&self, at: DVec3, away: DVec3) -> Option<Gone> {
        self.plane((at, away)).map(Gone::Behind)
    }

    fn between(&self, faces: impl IntoIterator<Item = (DVec3, DVec3)>) -> Option<Gone> {
        let planes: Option<Vec<Plane>> = faces.into_iter().map(|face| self.plane(face)).collect();
        // One face alone is a cut and no notch.
        match planes?.as_slice() {
            [] => None,
            [plane] => Some(Gone::Behind(*plane)),
            planes => Some(Gone::Between(planes.to_vec())),
        }
    }

    /// What the file says or the default of the schema. The rest here asks for values only through this and `limited`.
    fn word(&self, name: &str) -> &'a str {
        value(self.tag, name, self.is_2_0)
    }

    fn number(&self, name: &str) -> Option<f64> {
        finite(self.word(name))
    }

    fn size(&self, name: &str) -> Option<f64> {
        self.number(name).filter(|size| *size > 0.0)
    }

    /// An interior angle.
    fn angle(&self, name: &str) -> Option<f64> {
        let angle = self.number(name)?;
        (angle > 0.0 && angle < 180.0).then(|| angle.to_radians())
    }

    /// An angle by which something is turned.
    fn turn(&self, name: &str) -> Option<f64> {
        self.number(name).map(f64::to_radians)
    }

    fn is(&self, name: &str, value: f64) -> Option<()> {
        ((self.number(name)? - value).abs() < SAME).then_some(())
    }

    fn yes(&self, name: &str) -> Option<bool> {
        yes(self.word(name))
    }

    /// Whether the processing looks at the end of the part.
    fn end(&self) -> Option<bool> {
        match self.word("Orientation") {
            "end" => Some(true),
            "start" => Some(false),
            _ => None,
        }
    }

    fn start(&self) -> Option<DVec3> {
        let depth = self.number("StartDepth")?;
        Some(DVec3::new(
            self.number("StartX")?,
            self.number("StartY")?,
            -depth,
        ))
    }

    /// The limits of a lap or a pocket: whether there is a wall.
    fn limited(&self, name: &str) -> Option<bool> {
        yes(limit(self.tag, name))
    }

    /// Whether the corners are drawn as sharp here and are not in the file.
    fn is_round(&self) -> bool {
        !matches!(self.word("Shape"), "square" | "automatic")
    }

    fn jack_rafter_cut(&self) -> Cuts {
        let away = slanting(
            self.angle("Angle")?,
            self.angle("Inclination")?,
            self.end()?,
        );
        Some((vec![self.behind(self.start()?, away)?], false))
    }

    fn longitudinal_cut(&self) -> Cuts {
        let inclination = self.number("Inclination")?;
        if inclination.abs() >= 90.0 || self.yes("DepthLimited")? {
            return None;
        }
        let (sin, cos) = inclination.to_radians().sin_cos();
        let from = self.number("StartX")?;
        let at = DVec3::new(from, self.number("StartY")?, 0.0);
        let mut faces = vec![(at, DVec3::new(0.0, -sin, cos))];
        if self.yes("StartLimited")? {
            self.is("AngleStart", 90.0)?;
            faces.push((DVec3::X * from, DVec3::X));
        }
        if self.yes("EndLimited")? {
            self.is("AngleEnd", 90.0)?;
            let to = from + self.size("Length")?;
            faces.push((DVec3::X * to, DVec3::NEG_X));
        }
        Some((vec![self.between(faces)?], false))
    }

    fn double_cut(&self) -> Cuts {
        let at = DVec3::new(self.number("StartX")?, self.number("StartY")?, 0.0);
        let (one, two) = (self.angle("Angle1")?, self.angle("Angle2")?);
        let end = self.end()?;
        let first = slanting(one, self.angle("Inclination1")?, end);
        let second = slanting(two, self.angle("Inclination2")?, end);
        let cuts = if one < two {
            vec![self.between([(at, first), (at, second)])?]
        } else {
            // The end comes to a point.
            vec![self.behind(at, first)?, self.behind(at, second)?]
        };
        Some((cuts, false))
    }

    fn drilling(&self) -> Cuts {
        let turn = self.turn("Angle")?;
        let inclination = self.angle("Inclination")?;
        let (sin, cos) = inclination.sin_cos();
        let into = DVec3::new(-turn.cos() * cos, turn.sin() * cos, -sin);
        let at = DVec3::new(self.number("StartX")?, self.number("StartY")?, 0.0);
        let depth = if self.yes("DepthLimited")? {
            Some(self.size("Depth")? / sin)
        } else {
            None
        };
        let bore = Gone::Bore {
            origin: self.point(at),
            direction: self.way(into),
            diameter: self.size("Diameter")?,
            depth,
        };
        Some((vec![bore], false))
    }

    fn lap(&self, was_level: bool) -> Cuts {
        self.is("Slope", 0.0)?;
        let is_plain = self.yes("LeadAngleParallel")? && self.yes("LeadInclinationParallel")?;
        let is_open = !self.limited("FaceLimitedTop")?;
        let end = self.end()?;
        let is_from = self.limited("FaceLimitedStart")?;
        let is_to = self.limited("FaceLimitedEnd")?;
        // Seen from the end, either face may be the one called start.
        if !is_plain || !is_open || end && is_from != is_to {
            return None;
        }
        let into = slanting(self.angle("Angle")?, self.angle("Inclination")?, !end);
        let start = DVec3::X * self.number("StartX")?;
        let mut faces = Vec::new();
        if is_from {
            faces.push((start, into));
        }
        if is_to {
            faces.push((start + into * self.size("Length")?, -into));
        }
        if self.limited("FaceLimitedBottom")? {
            // Square to the start face; `Depth` goes straight down from its line on the side, to where the two meet.
            let up = if was_level {
                DVec3::Z
            } else {
                DVec3::Z.reject_from_normalized(into).normalize_or_zero()
            };
            faces.push((start - up * (self.size("Depth")? / up.z), up));
        }
        let from = self.number("StartY")?;
        let has_front = self.limited("FaceLimitedFront")?;
        let has_back = self.limited("FaceLimitedBack")?;
        if from.abs() > SAME || has_front || has_back {
            // Where an oblique one begins, and how its walls stand, can be read in two ways.
            self.is("Angle", 90.0)?;
        }
        if has_front {
            faces.push((DVec3::Y * from, DVec3::Y));
        }
        if has_back {
            faces.push((DVec3::Y * (from + self.size("Width")?), DVec3::NEG_Y));
        }
        Some((vec![self.between(faces)?], false))
    }

    /// One quarter, starting on the long side's end. The other three are its reflections.
    fn corner(&self, mate: Option<f64>) -> Option<Vec<DVec2>> {
        if !self.yes("LengthLimitedTop")? || !self.yes("LengthLimitedBottom")? {
            return None;
        }
        let half = DVec2::new(self.size("Length")?, self.size("Width")?) / 2.0;
        let radius = self.size("ShapeRadius")?;
        if radius > half.min_element() + 1e-6 {
            return None;
        }
        let n = tenon_strokes(mate.unwrap_or(radius).min(radius));
        let points = (0..=n).map(|i| {
            let angle = FRAC_PI_2 * f64::from(i) / f64::from(n);
            half - DVec2::splat(radius) + DVec2::from_angle(angle) * radius
        });
        Some(points.collect())
    }

    fn mortise(&self, mate: Option<f64>) -> Cuts {
        self.is("Inclination", 90.0)?;
        let turn = self.turn("Angle")?;
        let (along, across) = (
            DVec3::new(turn.cos(), turn.sin(), 0.0),
            DVec3::new(-turn.sin(), turn.cos(), 0.0),
        );
        let rise = FRAC_PI_2 - self.angle("Slope")?;
        let (along, up) = (turned(along, across, rise), turned(DVec3::Z, across, rise));
        let start = self.start()?;
        if self.word("Shape") == "radius" {
            let edge = self.corner(mate)?;
            let middle = start + along * (self.size("Length")? / 2.0);
            let floor = (middle - up * self.size("Depth")?, up);
            // Each band across the mouth is a trapezoid, so even a blind hole fits the
            // six-plane limit of an ordinary recess. The middle band may have zero width.
            let mut cuts = Vec::new();
            let first = *edge.first()?;
            if first.y > 1e-6 {
                cuts.push(self.between([
                    floor,
                    (middle - across * first.y, across),
                    (middle + across * first.y, -across),
                    (middle - along * first.x, along),
                    (middle + along * first.x, -along),
                ])?);
            }
            for (p, q) in edge.iter().zip(edge.iter().skip(1)) {
                let d = *q - *p;
                for y in [across, -across] {
                    let end = |x: DVec3| (middle + x * p.x + y * p.y, y * d.x - x * d.y);
                    cuts.push(self.between([
                        floor,
                        (middle + y * p.y, y),
                        (middle + y * q.y, -y),
                        end(along),
                        end(-along),
                    ])?);
                }
            }
            return Some((cuts, false));
        }
        let side = across * (self.size("Width")? / 2.0);
        let mut faces = vec![
            (start - up * self.size("Depth")?, up),
            (start - side, across),
            (start + side, -across),
        ];
        if self.yes("LengthLimitedTop")? {
            faces.push((start, along));
        }
        if self.yes("LengthLimitedBottom")? {
            faces.push((start + along * self.size("Length")?, -along));
        }
        Some((vec![self.between(faces)?], self.is_round()))
    }

    fn tenon(&self) -> Cuts {
        self.is("Rotation", 90.0)?;
        let away = slanting(
            self.angle("Angle")?,
            self.angle("Inclination")?,
            self.end()?,
        );
        let top = self.start()?;
        // Straight down the shoulder.
        let down = (DVec3::NEG_Z + away * away.z).try_normalize()?;
        let across = away.cross(down);
        let half = self.size("Width")? / 2.0;
        let mut cuts = vec![self.behind(top + away * self.size("Height")?, away)?];
        let mut beside = vec![
            (top - across * half, -across),
            (top + across * half, across),
        ];
        if self.yes("LengthLimitedTop")? {
            beside.push((top, -down));
        }
        if self.yes("LengthLimitedBottom")? {
            beside.push((top + down * self.size("Length")?, down));
        }
        for face in beside {
            cuts.push(self.between([(top, away), face])?);
        }
        let radius = self.word("Shape") == "radius";
        if radius {
            let edge = self.corner(None)?;
            let middle = top + down * (self.size("Length")? / 2.0);
            // Beyond the shoulder keep only what lies inside every chord of the rounded outline.
            for (p, q) in edge.iter().zip(edge.iter().skip(1)) {
                let d = *q - *p;
                for x in [down, -down] {
                    for y in [across, -across] {
                        let corner = (middle + x * p.x + y * p.y, x * d.y - y * d.x);
                        cuts.push(self.between([(top, away), corner])?);
                    }
                }
            }
        }
        let has_chamfer = self.yes("Chamfer")?;
        Some((cuts, has_chamfer || !radius && self.is_round()))
    }

    fn birds_mouth(&self) -> Cuts {
        let is_plain = self.yes("LeadAngleParallel")?
            && self.yes("LeadInclinationParallel")?
            && !self.yes("HeightCounterPartLimited")?;
        if !is_plain {
            return None;
        }
        let angle = self.angle("Angle")?;
        let start = self.start()?;
        let end = self.end()?;
        let run = angle.cos() / angle.sin() * if end { 1.0 } else { -1.0 };
        let width = self.number("Width")?;
        let valley = if width > 0.0 {
            let deeper = self.number("Depth")? + start.z;
            DVec3::new(run * width, width, -deeper)
        } else {
            DVec3::new(run, 1.0, 0.0)
        };
        // From here both inclinations count: level, square to the valley.
        let zero = DVec3::new(1.0, -run, 0.0).normalize() * if end { -1.0 } else { 1.0 };
        let up = zero.cross(valley).try_normalize()?;
        let up = if up.z < 0.0 { -up } else { up };
        let (one, two) = (self.angle("Inclination1")?, self.angle("Inclination2")?);
        if one >= two {
            return None;
        }
        let first = up * one.cos() - zero * one.sin();
        let second = zero * two.sin() - up * two.cos();
        let mut faces = vec![(start, first), (start, second)];
        if self.yes("WidthCounterPartLimited")? {
            // Measured along the first face; the third is parallel to the second.
            let breadth = self.size("WidthCounterPart")? * (two - one).sin();
            faces.push((start + second * breadth, -second));
        }
        for (name, at, into) in [
            ("FaceLimitedFront", start.y, DVec3::Y),
            ("FaceLimitedBack", start.y + width, DVec3::NEG_Y),
        ] {
            if self.yes(name)? {
                self.is("Angle", 90.0)?;
                faces.push((DVec3::Y * at, into));
            }
        }
        Some((vec![self.between(faces)?], self.yes("RafterNailHole")?))
    }

    fn pocket(&self) -> Cuts {
        self.is("InternalAngle", 90.0)?;
        let (angle, inclination) = (self.turn("Angle")?, self.turn("Inclination")?);
        let slope = self.turn("Slope")?;
        let (x, y) = (
            turned(DVec3::X, DVec3::Z, angle),
            turned(DVec3::Y, DVec3::Z, angle),
        );
        let (x, z) = (turned(x, y, inclination), turned(DVec3::Z, y, inclination));
        let (y, z) = (turned(y, x, slope), turned(z, x, slope));
        let near = self.start()?;
        let far = near + x * self.size("Length")? + y * self.size("Width")?;
        // Without a floor it goes right through; the walls still stand at its edges.
        let mut faces = Vec::new();
        if self.limited("FaceLimitedBottom")? {
            faces.push((near, z));
        }
        for (wall, tilt, at, into) in [
            ("FaceLimitedStart", "TiltStartSide", near, x),
            ("FaceLimitedEnd", "TiltEndSide", far, -x),
            ("FaceLimitedFront", "TiltRefSide", near, y),
            ("FaceLimitedBack", "TiltOppSide", far, -y),
        ] {
            let (sin, cos) = self.angle(tilt)?.sin_cos();
            if self.limited(wall)? {
                faces.push((at, into * sin - z * cos));
            }
        }
        if self.limited("FaceLimitedTop")? {
            return None;
        }
        Some((vec![self.between(faces)?], false))
    }

    fn simple_scarf(&self) -> Cuts {
        let thick = self.thick?;
        let out = if self.end()? { DVec3::X } else { DVec3::NEG_X };
        let length = self.size("Length")?;
        let (near, far) = (self.number("DepthRefSide")?, self.number("DepthOppSide")?);
        let tip = DVec3::X * self.number("StartX")?;
        let fall = thick - near - far;
        if fall <= 0.0 {
            return None;
        }
        // The slope goes from the blunt face at the tip down to the one that lies back.
        let under = (DVec3::NEG_Z * length + out * fall).normalize();
        let cuts = vec![
            self.behind(tip, out)?,
            self.between([(tip - out * length, out), (tip - DVec3::Z * near, under)])?,
        ];
        let has_holes = self.number("NumDrillHole")? > 0.0;
        Some((cuts, has_holes))
    }

    fn step_joint_notch(&self) -> Cuts {
        // The strut leans back over the start of the notch.
        let lean = PI - self.angle("StrutInclination")?;
        if lean >= FRAC_PI_2 || self.yes("Mortise")? {
            return None;
        }
        let along = if self.end()? { DVec3::NEG_X } else { DVec3::X };
        let front = self.size("StrutHeight")? / lean.sin();
        // Where the tooth begins, where it is deepest and where it ends, along the side.
        let heel = |depth: f64| {
            let bottom = depth / lean.tan();
            ([0.0, bottom, bottom + depth * lean.tan()], depth)
        };
        let step =
            |back: f64, depth: f64| ([back, front - depth * (lean / 2.0).tan(), front], depth);
        let (step_depth, heel_depth) = (self.size("StepDepth"), self.size("HeelDepth"));
        let teeth = match self.word("StepShape") {
            "step" => vec![step(0.0, step_depth?)],
            "heel" => vec![heel(heel_depth?)],
            "double" => {
                let first = heel(heel_depth?);
                let ([_, _, back], _) = first;
                vec![first, step(back, step_depth?)]
            }
            _ => return None,
        };
        let start = DVec3::X * self.number("StartX")?;
        let mut cuts = Vec::new();
        for ([back, bottom, front], depth) in teeth {
            if !(back < bottom && bottom < front) {
                return None;
            }
            let deepest = start + along * bottom - DVec3::Z * depth;
            // Square to a face that rises by the depth over this way, out of the wood that stays.
            let face = |way: f64| along * depth * -way.signum() + DVec3::Z * way.abs();
            let mut faces = vec![
                (deepest, face(front - bottom)),
                (deepest, face(back - bottom)),
            ];
            if self.yes("NotchLimited")? {
                let from = self.number("StartY")?;
                let to = from + self.size("NotchWidth")?;
                faces.push((DVec3::Y * from, DVec3::Y));
                faces.push((DVec3::Y * to, DVec3::NEG_Y));
            }
            cuts.push(self.between(faces)?);
        }
        Some((cuts, false))
    }
}
