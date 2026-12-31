//! The profile at the free end of a rafter or a purlin ("Sparrenkopf", "Pfettenkopf"). It takes the corner between the
//! end face and one long side, and is given from there: nothing has to be moved when the timber changes.

use std::f64::consts::{FRAC_PI_2, FRAC_PI_4};

use frato_geom::{Cut, DVec2, DVec3, Frame, Plane, Region, Shape};
use serde::{Deserialize, Serialize};

use crate::element::{ElementId, MAX_DIMENSION};
use crate::error::{ModelError, Result, bounded, positive_bounded};
use crate::fastener::Bodies;
use crate::geometry::{ALIGNED, Beam, MIN_COS, OVERSHOOT, Solve};
use crate::joint::{End, Face, Joint, JointId, JointParams};
use crate::model::Model;
use crate::part::IssueKind;
use crate::solve::{Contribution, beam, solve};

/// A curve goes in straight strokes that miss it by no more than this, in millimetres.
pub const HEAD_STROKE: f64 = 0.1;
/// Lengths below this are nothing, in millimetres.
const NOTHING: f64 = 1e-6;
/// Two cuts at an end whose insets differ by less are the same one, in millimetres.
const SAME_CUT: f64 = 0.01;

/// What the line of a head looks like from the end face to the long side.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum HeadShape {
    /// Straight across the corner.
    Slope,
    /// Back along the timber, then out to the side.
    Step,
    /// A quarter of a circle hollowed out round the corner.
    Cove,
    /// The corner rounded.
    Round,
    /// An S: rounded at the end face, hollowed out towards the side.
    Ogee,
}

/// How the end face stands that the head is measured from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum HeadFace {
    /// Square to the timber.
    Square,
    /// Cut plumb. It stays so when the pitch of the timber changes, and leans when the finished timber is tilted.
    Plumb,
}

/// The profile at one end of a timber. `length` counts from the corner along `side`, `depth` from there along the end
/// face. A curve with a `length` other than its `depth` is part of an ellipse.
///
/// The head cuts no end face of its own: `face` and `inset` say where the one lies that is there. `inset` counts as
/// that of an end cut does, back from the plane through the corner that stays longest; it is negative if the timber
/// goes on beyond its drawn end.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Head {
    pub element: ElementId,
    pub end: End,
    /// The long side that it opens to.
    pub side: Face,
    pub shape: HeadShape,
    pub length: f64,
    pub depth: f64,
    pub face: HeadFace,
    pub inset: f64,
}

/// The directions of a head in the frame of its timber.
struct Place {
    /// Where the end face meets the side, in the middle of that.
    corner: DVec3,
    /// From the corner back along the timber.
    back: DVec3,
    /// From the corner along the end face.
    up: DVec3,
    /// Square to the side, into the wood.
    into: DVec3,
    /// Along the edge between both.
    along: DVec3,
}

impl HeadShape {
    /// Whether its line is one that goes in strokes.
    pub fn is_curved(self) -> bool {
        matches!(self, Self::Cove | Self::Round | Self::Ogee)
    }

    /// The line from the end face at (0, 1) to the side at (1, 0), where the corner is the origin.
    ///
    /// The strokes of a curve are chords at its ends and lie a little further out between them, so that they enclose just as
    /// much as the curve does.
    pub(crate) fn line(self, size: f64) -> Vec<DVec2> {
        // Half the angle of a stroke that misses a circle of this size by just as much as it may.
        let half = (1.0 - (HEAD_STROKE / size).min(1.0)).acos();
        let strokes = (FRAC_PI_2 / (2.0 * half)).ceil().clamp(4.0, 600.0);
        // The corners between the ends are `out` times the radius from the centre: `strokes - 2` triangles between two of them
        // and two at the ends have the area of the quarter, pi / 4.
        let one = (FRAC_PI_2 / strokes).sin();
        let most = (strokes - 2.0) * one / 2.0;
        let out = ((one * one + 4.0 * most * FRAC_PI_4).sqrt() - one) / (2.0 * most);
        let last = strokes as u16;
        let quarter = |centre: DVec2, radius: f64, from: DVec2, to: DVec2| {
            // The cast is safe: it is a whole number up to 600.
            (0..=last).map(move |i| {
                let (sin, cos) = (FRAC_PI_2 * f64::from(i) / strokes).sin_cos();
                let radius = if i == 0 || i == last {
                    radius
                } else {
                    radius * out
                };
                centre + (from * cos + to * sin) * radius
            })
        };
        let v = DVec2::new;
        match self {
            Self::Slope => vec![v(0.0, 1.0), v(1.0, 0.0)],
            Self::Step => vec![v(0.0, 1.0), v(1.0, 1.0), v(1.0, 0.0)],
            Self::Cove => quarter(DVec2::ZERO, 1.0, DVec2::Y, DVec2::X).collect(),
            Self::Round => quarter(DVec2::ONE, 1.0, DVec2::NEG_X, DVec2::NEG_Y).collect(),
            Self::Ogee => {
                let first = quarter(v(0.5, 1.0), 0.5, DVec2::NEG_X, DVec2::NEG_Y);
                let second = quarter(v(0.5, 0.0), 0.5, DVec2::Y, DVec2::X);
                first.chain(second.skip(1)).collect()
            }
        }
    }
}

/// Out of the long side.
fn normal_of(side: Face) -> Solve<DVec3> {
    match side {
        Face::YMin => Ok(DVec3::NEG_Y),
        Face::YMax => Ok(DVec3::Y),
        Face::ZMin => Ok(DVec3::NEG_Z),
        Face::ZMax => Ok(DVec3::Z),
        Face::XMin | Face::XMax => Err(IssueKind::Degenerate),
    }
}

/// The middle of the long side at the start of the timber.
fn middle_of(beam: &Beam<'_>, side: Face) -> Solve<DVec3> {
    let half = beam.size().with_x(0.0) / 2.0;
    Ok(half + normal_of(side)? * half)
}

/// How far out along the side the plane of a cut is met.
fn met_at(plane: &Plane, middle: DVec3, out: DVec3) -> f64 {
    let n = plane.normal();
    n.dot(plane.origin() - middle) / n.x * out.x
}

/// The end face as it stands in the frame of the timber, out of the wood.
fn face_normal(beam: &Beam<'_>, end: End, face: HeadFace) -> Solve<DVec3> {
    let out = Beam::outward(end);
    match face {
        HeadFace::Square => Ok(out),
        HeadFace::Plumb => {
            let flat = beam.frame.vector_to_world(out).with_z(0.0);
            // That length is the cosine between the end face and the square one.
            if flat.length() < MIN_COS {
                return Err(IssueKind::AngleTooSteep);
            }
            Ok(beam.frame.vector_to_local(flat.normalize()))
        }
    }
}

/// Where an end is met first on the way out along a long side.
struct Met<'a> {
    beam: Beam<'a>,
    /// Out of the wood, square to what is met there.
    normal: DVec3,
    /// Where that is, in the middle of the side.
    at: DVec3,
}

impl<'a> Met<'a> {
    fn of(model: &'a Model, (element, end, side): (ElementId, End, Face)) -> Result<Self> {
        let timber = model
            .element(element)
            .ok_or(ModelError::UnknownElement(element))?;
        let beam = Beam::of(timber).ok_or(ModelError::Invalid("only a timber has a head"))?;
        let middle = middle_of(&beam, side)
            .map_err(|_| ModelError::Invalid("a head opens to a long side"))?;
        let part = model.part(element)?;
        let out = Beam::outward(end);
        let beyond = match end {
            End::Start => part.extension.0,
            End::End => part.extension.1,
        };
        // The face that is met first on the way out along the side.
        let mut last = beam.end_x(end) * out.x + beyond;
        let mut normal = out;
        for cut in &part.cuts {
            let Cut::Trim(plane) = &cut.cut else { continue };
            let n = plane.normal();
            if n.dot(out) < MIN_COS {
                continue;
            }
            let x = met_at(plane, middle, out);
            if x <= last + NOTHING {
                (last, normal) = (x, n);
            }
        }
        Ok(Self {
            beam,
            normal,
            at: middle + out * last,
        })
    }

    /// How the end face stands from which a head there is measured, and its inset.
    fn face(&self, end: End, is_plumb: bool) -> (HeadFace, f64) {
        let (face, n) = if is_plumb {
            (HeadFace::Plumb, self.normal)
        } else {
            (HeadFace::Square, Beam::outward(end))
        };
        let inset = self.beam.support_min(self.beam.end_x(end), n) - n.dot(self.at);
        (face, if inset.abs() > NOTHING { inset } else { 0.0 })
    }
}

impl Head {
    /// A head for an end as it is cut at the moment.
    pub fn new(
        model: &Model,
        (element, end, side): (ElementId, End, Face),
        shape: HeadShape,
        (length, depth): (f64, f64),
    ) -> Result<Self> {
        let met = Met::of(model, (element, end, side))?;
        let plumb = face_normal(&met.beam, end, HeadFace::Plumb);
        let is_plumb = met.normal.dot(Beam::outward(end)) <= ALIGNED
            && plumb.is_ok_and(|p| p.dot(met.normal) > ALIGNED);
        let (face, inset) = met.face(end, is_plumb);
        Ok(Self {
            element,
            end,
            side,
            shape,
            length,
            depth,
            face,
            inset,
        })
    }

    /// The way out of the wood of the cut at which this head lies, in the frame of the timber; none if it lies elsewhere.
    /// `own` is the joint that it is. Whether the cut is plumb does not count: turning the timber changes that.
    pub fn cut_out(&self, model: &Model, own: JointId) -> Option<DVec3> {
        let met = Met::of(model, (self.element, self.end, self.side)).ok()?;
        let range = model.part(self.element).ok()?.extension;
        let range = (-range.0, met.beam.length + range.1);
        let n = self.face_out(model, own, &met.beam, range).ok()?;
        let corner = self.place(&met.beam, n).ok()?.corner;
        ((corner.x - met.at.x).abs() < SAME_CUT).then_some(met.normal)
    }

    /// The same head at the end as it is cut now, for a timber that was turned since the head was made. Its face stands to the
    /// timber as before if it is that of the same cut, whose way out was `cut`; otherwise it is square.
    pub fn at_cut(&self, model: &Model, cut: DVec3) -> Result<Self> {
        let met = Met::of(model, (self.element, self.end, self.side))?;
        let is_plumb = self.face == HeadFace::Plumb && met.normal.dot(cut) > ALIGNED;
        let (face, inset) = met.face(self.end, is_plumb);
        Ok(Self {
            face,
            inset,
            ..*self
        })
    }

    pub(crate) fn validate(&self) -> Result<()> {
        if normal_of(self.side).is_err() {
            return Err(ModelError::Invalid("a head opens to a long side"));
        }
        positive_bounded(self.length, MAX_DIMENSION, "head length")?;
        positive_bounded(self.depth, MAX_DIMENSION, "head depth")?;
        bounded(self.inset, MAX_DIMENSION, "inset")?;
        Ok(())
    }

    /// Out of the wood, square to the end face that the head is measured from. A plumb face is one that was cut plumb: where
    /// the finished timber was tilted as a whole that cut leans now, and the head leans with it. The cut is known by its
    /// inset. Of several with the same one those from before the head count, and of these the one that [`Head::new`] takes.
    /// All of that is asked in the frame of the timber, so that no way of turning it changes the answer. Without its cut the
    /// face is plumb where the timber lies now.
    fn face_out(
        &self,
        model: &Model,
        own: JointId,
        beam: &Beam<'_>,
        range: (f64, f64),
    ) -> Solve<DVec3> {
        if self.face == HeadFace::Square {
            return face_normal(beam, self.end, self.face);
        }
        let out = Beam::outward(self.end);
        let middle = middle_of(beam, self.side)?;
        let is_cut = |joint: &&Joint| {
            joint.enabled
                && joint.elements().contains(&self.element)
                && matches!(
                    joint.params,
                    JointParams::EndCut(_)
                        | JointParams::PlaneCut(_)
                        | JointParams::Trim(_)
                        | JointParams::RidgeCut(_)
                )
        };
        let bodies = Bodies::new(model);
        // Whether the cut came after the head, where the side meets it, and out of the wood.
        let mut first: Option<(bool, f64, DVec3)> = None;
        for joint in model.joints().filter(is_cut) {
            let Ok(found) = solve(&bodies, joint, self.element, range) else {
                continue;
            };
            let is_later = joint.id > own;
            for cut in &found.cuts {
                let Cut::Trim(plane) = cut else { continue };
                let n = plane.normal();
                let inset = beam.support_min(beam.end_x(self.end), n) - n.dot(plane.origin());
                if !(MIN_COS..=ALIGNED).contains(&n.dot(out))
                    || (inset - self.inset).abs() >= SAME_CUT
                {
                    continue;
                }
                let x = met_at(plane, middle, out);
                let is_first = first.is_none_or(|(later, last, _)| {
                    (later && !is_later) || (later == is_later && x <= last + NOTHING)
                });
                if is_first {
                    first = Some((is_later, x, n));
                }
            }
        }
        first.map_or_else(
            || face_normal(beam, self.end, HeadFace::Plumb),
            |(_, _, n)| Ok(n),
        )
    }

    fn place(&self, beam: &Beam<'_>, normal: DVec3) -> Solve<Place> {
        let out = Beam::outward(self.end);
        let into = -normal_of(self.side)?;
        let along = into.cross(DVec3::X);
        let middle = middle_of(beam, self.side)?;
        let level = beam.support_min(beam.end_x(self.end), normal) - self.inset;
        let corner = middle.with_x((level - normal.dot(middle)) / normal.x);
        // In the plane of the profile, square to the end face.
        let up = normal.cross(along).try_normalize();
        let up = up.ok_or(IssueKind::Degenerate)?;
        Ok(Place {
            corner,
            back: -out,
            up: if up.dot(into) < 0.0 { -up } else { up },
            into,
            along,
        })
    }

    /// `own` is the joint that this head is.
    pub(crate) fn solve(
        &self,
        model: &Model,
        own: JointId,
        range: (f64, f64),
    ) -> Solve<Contribution> {
        let beam = beam(model, self.element)?;
        let place = self.place(&beam, self.face_out(model, own, &beam, range)?)?;
        let within = |name, value: f64, high: f64| {
            if value < high - NOTHING {
                return Ok(());
            }
            Err(IssueKind::SizeOutside {
                name,
                value,
                low: 0.0,
                high,
            })
        };
        let size = beam.size();
        within("head length", self.length, beam.length)?;
        let height = size.dot(place.into.abs()) / place.up.dot(place.into);
        within("head depth", self.depth, height)?;

        // The outline lies in X and across the side; what is open goes beyond the wood.
        let across = place.along.cross(DVec3::X);
        let flat = |at: DVec3| DVec2::new(at.x, at.dot(across));
        let reach = beam.farthest(place.corner, range) + OVERSHOOT;
        let line = self.shape.line(self.length.max(self.depth)).into_iter();
        let at = |p: DVec2| {
            place.corner + place.back * (p.x * self.length) + place.up * (p.y * self.depth)
        };
        let mut outline: Vec<DVec2> = line.map(|p| flat(at(p))).collect();
        let below = place.corner + place.back * self.length - place.into * OVERSHOOT;
        let beyond = place.corner - place.back * reach;
        outline.extend([
            flat(below),
            flat(beyond - place.into * OVERSHOOT),
            flat(beyond + place.into * (self.depth * place.up.dot(place.into))),
        ]);
        let width = size.dot(place.along.abs()) + 2.0 * OVERSHOOT;
        let base = place.corner - place.along * (width / 2.0);
        // `flat` counts from the origin of the timber, so the frame starts there, moved along the edge only.
        let origin = place.along * base.dot(place.along);
        let frame = Frame::new(origin, DVec3::X, across)?;
        let region = Region::new(outline, Vec::new())?;
        Ok(Contribution {
            cuts: vec![Cut::Remove(Shape::prism(frame, region, width)?)],
            ..Contribution::default()
        })
    }
}
