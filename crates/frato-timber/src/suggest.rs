//! Joint parameters found from element ids alone.
//!
//! The functions look at the model, decide which end and which face a joint belongs to, and return
//! ready `JointParams`, or the plain reason why no joint can be made. A suggestion is returned only
//! if the joint, added to a copy of the model, evaluates without any issue. Nothing here changes
//! the model.

use frato_geom::{DVec3, Plane};

use crate::element::{Element, ElementId, Kind};
use crate::ends::angles;
use crate::fastener::Bodies;
use crate::geometry::{
    ALIGNED, Beam, MAX_END_GAP, MEET_TOLERANCE, MIN_COS, face_plane, host_plane,
};
use crate::joint::{
    Birdsmouth, Bridle, Dovetail, Drilling, End, EndCut, Face, HalfLap, JointId, JointParams,
    RidgeCut, Splice, SpliceKind, Step, StepKind, Tenon, TenonDirection, TenonShape, Trim,
};
use crate::model::{Model, wood_on_axis};
use crate::part::IssueKind;
use crate::solve::{axis_crossing, beam, line_in_box, rect_beam, ridge_apex, shoulder_toe};
use crate::steel::{Bracket, Hanger, Side, best_corner, lowest_side};
use crate::step::check_lean;
use crate::strain::Parts;
use crate::tenon::{room, slants};

/// A plane that leans less than this against the end face of a beam is square to the beam, in radians.
const SQUARE: f64 = 1e-6;
/// Wood that ends nearer to a place than this ends there, in millimetres.
const INSIDE: f64 = 1e-3;

/// Why no joint was suggested.
pub type Refusal = IssueKind;

/// The side faces of a host, in the order ties are resolved.
const SIDE_FACES: [Face; 4] = [Face::YMin, Face::YMax, Face::ZMin, Face::ZMax];
/// Every face of a beam, in the order ties are resolved.
const ALL_FACES: [Face; 6] = [
    Face::XMin,
    Face::XMax,
    Face::YMin,
    Face::YMax,
    Face::ZMin,
    Face::ZMax,
];

/// What a tenon looks like when the user names only the two elements.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TenonOptions {
    /// Along the guest's local Y. Default 40.
    pub thickness: f64,
    /// Along the guest's local Z. Default: 70 percent of the guest height, rounded down to whole
    /// 10 mm and never more than the height, or than a square tenon has wood.
    pub width: Option<f64>,
    /// Default: [`usual_tenon_length`].
    pub length: Option<f64>,
    /// Default 0.
    pub play: f64,
    /// Default: [`TenonDirection::USUAL`], and along the guest if that leans to both of its sides, where nothing else goes.
    pub direction: Option<TenonDirection>,
    pub shape: TenonShape,
    /// Out of the middle of the guest along its Y and Z. Default: none.
    pub offset: [f64; 2],
}

impl Default for TenonOptions {
    fn default() -> Self {
        Self {
            thickness: 40.0,
            width: None,
            length: None,
            play: 0.0,
            direction: None,
            shape: TenonShape::Square,
            offset: [0.0; 2],
        }
    }
}

/// How long a tenon is if nobody says it. Where its length is the depth of a mortise under a slanting timber, that is as deep
/// at 45 degrees as one of 80 along the axis goes there: 80 sin 45 = 56.6, in steps of 5 mm.
pub fn usual_tenon_length(slants: bool, direction: TenonDirection) -> f64 {
    workshop_tenon_length(slants, direction, 80.0)
}

/// A workshop's axial length replaces 80, not the depth of a mortise under a slanting timber.
pub fn workshop_tenon_length(slants: bool, direction: TenonDirection, length: f64) -> f64 {
    if slants && direction != TenonDirection::Axis {
        55.0
    } else {
        length
    }
}

/// Whether the length of this tenon is the depth of a mortise under a slanting timber, where [`usual_tenon_length`] goes its own way.
pub fn is_as_deep_as_usual(model: &Model, tenon: &Tenon) -> bool {
    tenon.direction != TenonDirection::Axis && slants(model, tenon)
}

/// What a dovetail looks like when the user names only the two elements.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DovetailOptions {
    pub length: f64,
    /// At the tip. Default: 70 percent of the guest's width, rounded down to whole 10 mm.
    pub width: Option<f64>,
    /// Default: three quarters of the guest's height, rounded down to whole 10 mm.
    pub height: Option<f64>,
    pub flank: f64,
    pub clearance: f64,
    /// The side of the guest that looks to where it is put in from. Default: see [`dovetail`].
    pub entry: Option<Face>,
}

/// What a step joint looks like when the user names only the two elements.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StepOptions {
    pub kind: StepKind,
    /// Default: a fifth of the host's height, measured square to the face the guest meets. This is
    /// a carpenter's rule of thumb, not a proof.
    pub depth: Option<f64>,
    /// Of a double step; left out, a quarter more than `depth`.
    pub heel_depth: Option<f64>,
    pub gap: f64,
    pub full_width: bool,
}

/// What a splice looks like when the user names only the two elements.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SpliceOptions {
    pub kind: SpliceKind,
    /// Default: twice the height of the beams, a carpenter's rule of thumb.
    pub length: Option<f64>,
    pub clearance: f64,
    /// Default: a sixth of the height of the beams.
    pub step: Option<f64>,
    pub face_clearance: f64,
    pub wedge: f64,
}

/// What a bridle joint looks like when the user names only the two elements.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BridleOptions {
    /// Default: a third of the wood that both have in common, so that the cheeks beside it are whole millimetres.
    pub thickness: Option<f64>,
    pub clearance: f64,
}

/// What a half lap looks like when the user names only the two elements.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LapOptions {
    /// Of the overlap, cut from the first beam.
    pub ratio: f64,
    pub clearance: f64,
    /// Default: the clearance.
    pub side_clearance: Option<f64>,
    /// Default: the beams end as drawn.
    pub back_cut: Option<f64>,
}

/// A share of a dimension in whole 10 mm, rounded down; all of it if that leaves nothing.
pub(crate) fn share_of(size: f64, share: f64) -> f64 {
    let rounded = (share * size / 10.0).floor() * 10.0;
    if rounded > 0.0 { rounded } else { size }
}

/// The face whose outward normal points most towards a world direction, and how much it does; ties
/// go to the first one.
fn most_towards(
    beam: &Beam,
    faces: impl IntoIterator<Item = Face>,
    direction: DVec3,
) -> Option<(f64, Face)> {
    faces.into_iter().fold(None, |best, face| {
        let (_, outward) = face_plane(beam, face);
        let value = beam.frame.vector_to_world(outward).dot(direction);
        if best.is_none_or(|(top, _)| value > top + 1e-9) {
            Some((value, face))
        } else {
            best
        }
    })
}

/// Adds the joint to a copy of the model and returns it only if no element reports an issue and the timbers do more than
/// touch.
fn verified(model: &Model, params: JointParams) -> Result<JointParams, Refusal> {
    let mut trial = model.clone();
    let id = trial
        .add_joint(params.clone())
        .map_err(|error| match error {
            crate::ModelError::UnknownElement(missing) => IssueKind::MissingElement(missing),
            other
                if matches!(
                    params,
                    JointParams::Hanger(_) | JointParams::Bracket(_) | JointParams::RidgeCut(_)
                ) =>
            {
                size_outside(&other)
            }
            _ => IssueKind::Degenerate,
        })?;
    let mut parts = Parts::of(&trial);
    for element in params.elements() {
        let part = parts.part(element).ok_or(IssueKind::Degenerate)?;
        let mut own = part.issues.iter().filter(|issue| issue.joint == id);
        if let Some(issue) = own.find(|issue| !issue.kind.is_advice()) {
            return Err(issue.kind.clone());
        }
    }
    parts.idle(id).map_or(Ok(params), Err)
}

/// The value that is too small or too large, if it is that.
fn size_outside(error: &crate::ModelError) -> Refusal {
    match *error {
        crate::ModelError::Limits {
            name,
            value,
            low,
            high,
            ..
        } => IssueKind::SizeOutside {
            name,
            value,
            low,
            high,
        },
        crate::ModelError::Unfit(ref why) => why.clone(),
        _ => IssueKind::Degenerate,
    }
}

/// The guest end and the host face that belong together.
///
/// Rule: the guest axis is extended at both ends. A candidate is an end and a side face of the
/// host that the axis enters from outside, hitting inside the face, at most 1000 mm from the end.
/// The gap (end in front of the face) or the overlap (end already inside the host, which then
/// counts as reaching the face it came through) is measured along the axis; the smallest wins.
/// Equal distances go to the start end, then to the face order -Y, +Y, -Z, +Z.
fn reaching(model: &Model, guest: ElementId, host: ElementId) -> Result<(End, Face), Refusal> {
    reaching_by(model, guest, host).map(|(_, end, face)| (end, face))
}

/// How far the end of `guest` that reaches `host` is from it (a gap or an overlap, always
/// positive): the smaller, the better the guest fits the role. `None` if it does not reach.
pub fn reach(model: &Model, guest: ElementId, host: ElementId) -> Option<f64> {
    reaching_by(model, guest, host)
        .ok()
        .map(|(distance, _, _)| distance)
}

fn reaching_by(
    model: &Model,
    guest: ElementId,
    host: ElementId,
) -> Result<(f64, End, Face), Refusal> {
    let [start, end] = crossings(model, guest, host)?;
    let nearest = match (start, end) {
        (Some(start), Some(end)) if end.reach.abs() < start.reach.abs() - 1e-9 => end,
        (Some(start), _) => start,
        (None, Some(end)) => end,
        (None, None) => return Err(IssueKind::DoNotMeet),
    };
    let Crossing { end, face, reach } = nearest;
    if reach > MAX_END_GAP {
        Err(IssueKind::EndsBefore { end, gap: reach })
    } else if reach < -MAX_END_GAP {
        Err(IssueKind::GoesPast { end, by: -reach })
    } else {
        Ok((reach.abs(), end, face))
    }
}

/// Where the axis of a guest goes into its host, seen from one of its ends.
#[derive(Debug, Clone, Copy)]
struct Crossing {
    end: End,
    face: Face,
    /// So far beyond the drawn end; below zero inside the timber.
    reach: f64,
}

/// For the start and for the end of the guest where its axis enters the host from there, however far away that is.
fn crossings(
    model: &Model,
    guest: ElementId,
    host: ElementId,
) -> Result<[Option<Crossing>; 2], Refusal> {
    let g = beam(model, guest)?;
    let h = rect_beam(model, host)?;
    let mut found = [None; 2];
    for (best, end) in found.iter_mut().zip([End::Start, End::End]) {
        for face in SIDE_FACES {
            let plane = host_plane(g.frame, &h, face)?;
            if let Ok(reach) = axis_crossing(&g, end, &h, face, &plane) {
                let is_nearer = |best: Crossing| reach.abs() < best.reach.abs() - 1e-9;
                if best.is_none_or(is_nearer) {
                    *best = Some(Crossing { end, face, reach });
                }
            }
        }
    }
    Ok(found)
}

/// Cuts the end of `guest` flush with the side face of `host` that it reaches.
pub fn trim(model: &Model, guest: ElementId, host: ElementId) -> Result<JointParams, Refusal> {
    let (guest_end, host_face) = reaching(model, guest, host)?;
    verified(
        model,
        JointParams::Trim(Trim {
            guest,
            guest_end,
            host,
            host_face,
        }),
    )
}

/// A cut of a guest at the face of its host, and what has to be done to the guest before.
#[derive(Debug, Clone, PartialEq)]
pub struct VisibleTrim {
    pub trim: Trim,
    /// So much shorter the drawn timber has to be at this end first; 0 where the cut reaches it.
    pub back: f64,
    /// So much longer it has to be drawn at its other end first, as the part that stays lies beyond that; else 0.
    pub out: f64,
}

/// [`crossings`], and where the axis comes out of an end of the host instead of a side the crossing with that end. Behind it is
/// from where to where the axis runs inside the host, along the guest from its drawn start.
#[allow(clippy::type_complexity)]
fn ways_through(
    model: &Model,
    guest: ElementId,
    host: ElementId,
) -> Result<([Option<Crossing>; 2], Option<(f64, f64)>), Refusal> {
    let mut found = crossings(model, guest, host)?;
    let (g, h) = (beam(model, guest)?, rect_beam(model, host)?);
    let origin = g.frame.point_to_world(g.centre(0.0));
    let (origin, along) = (
        h.frame.point_to_local(origin),
        h.frame.vector_to_local(g.frame.x()),
    );
    let all = (f64::MIN, f64::MAX);
    let inside = line_in_box(origin, along, all, (DVec3::ZERO, h.size()));
    if found.iter().all(Option::is_none) {
        return Ok((found, inside));
    }
    // An end that another joint shapes is not where it was drawn.
    let own = model.element(host).ok_or(IssueKind::MissingElement(host))?;
    let (from, to) = wood_on_axis(&Bodies::new(model), host, own).unwrap_or((0.0, h.length));
    let ends = [(Face::XMin, from), (Face::XMax, to - h.length)];
    let ends = ends.into_iter().filter(|(_, by)| by.abs() < INSIDE);
    let ends: Vec<Face> = ends.map(|(face, _)| face).collect();
    for (best, end) in found.iter_mut().zip([End::Start, End::End]) {
        if best.is_some() {
            continue;
        }
        for face in ends.iter().copied() {
            let plane = host_plane(g.frame, &h, face)?;
            let reach = axis_crossing(&g, end, &h, face, &plane);
            let reach = reach.ok().map(|reach| Crossing { end, face, reach });
            *best = best.or(reach);
        }
    }
    Ok((found, inside))
}

/// The cut of `guest` at `host` where that crosses the wood that can be seen of it, however far that is from the drawn
/// end.
///
/// Of the two sides of the host the one stays that was `clicked`, given as a place on the guest in the world; else the
/// longer one, and of equal ones that at the start. If that one cannot be cut at this host, there is no cut. Where the host
/// crosses no visible wood the rule of [`trim`] holds; a gap is measured from the visible end.
pub fn trim_visible(
    model: &Model,
    guest: ElementId,
    host: ElementId,
    clicked: Option<DVec3>,
) -> Result<VisibleTrim, Refusal> {
    let (found, through) = ways_through(model, guest, host)?;
    let g = beam(model, guest)?;
    let own = model
        .element(guest)
        .ok_or(IssueKind::MissingElement(guest))?;
    // A joint can make the timber longer than it is drawn.
    let seen = wood_on_axis(&Bodies::new(model), guest, own);
    let (from, to) = seen.unwrap_or((0.0, g.length));
    // Along the guest from its drawn start.
    let place = |crossing: &Crossing| match crossing.end {
        End::Start => -crossing.reach,
        End::End => g.length + crossing.reach,
    };
    let gap = |crossing: &Crossing| match crossing.end {
        End::Start => from - place(crossing),
        End::End => place(crossing) - to,
    };
    let inside = found
        .map(|crossing| crossing.filter(|own| (from + INSIDE..to - INSIDE).contains(&place(own))));
    // Whether the part before the host is meant, which begins and ends there.
    let keeps_start = |(behind, before): (f64, f64)| {
        clicked.map_or(to - behind <= before - from + 1e-9, |at| {
            g.frame.point_to_local(at).x < behind.midpoint(before)
        })
    };
    let chosen = match inside {
        [Some(start), Some(end)] => Some(if keeps_start((place(&start), place(&end))) {
            end
        } else {
            start
        }),
        [one, other] => {
            let one = one.or(other);
            if let (Some(one), Some((low, high))) = (one, through) {
                let (is_first, rest) = match one.end {
                    End::End => (true, to - high),
                    End::Start => (false, low - from),
                };
                let has_no_cut = found.iter().any(Option::is_none);
                if has_no_cut && rest > INSIDE && keeps_start((high, low)) != is_first {
                    return Err(IssueKind::OutOfEnd(host));
                }
            }
            // The wood may end at the host already, and only its drawn end lies far beyond.
            one.or_else(|| {
                let mut far = found.iter().flatten();
                let ends_there =
                    |own: &&Crossing| own.reach < -MAX_END_GAP && gap(own).abs() <= MEET_TOLERANCE;
                far.find(ends_there).copied()
            })
        }
    };
    if let Some(crossing) = chosen {
        let trim = Trim {
            guest,
            guest_end: crossing.end,
            host,
            host_face: crossing.face,
        };
        let h = rect_beam(model, host)?;
        let plane = host_plane(g.frame, &h, crossing.face)?;
        let toe = shoulder_toe(&g, &plane);
        // What stays has to reach beyond the cut as it is drawn.
        let out = match crossing.end {
            End::Start if g.length <= place(&crossing) + toe => (to - g.length).max(0.0),
            End::End if place(&crossing) - toe <= 0.0 => (-from).max(0.0),
            _ => 0.0,
        };
        let is_near = crossing.reach >= -MAX_END_GAP;
        if is_near && out <= 0.0 {
            verified(model, JointParams::Trim(trim))?;
        }
        let back = if is_near {
            0.0
        } else {
            // The drawn end goes to the outermost point of the cut, so that nothing has to grow for it.
            -crossing.reach - if toe < MAX_END_GAP { toe } else { 0.0 }
        };
        return Ok(VisibleTrim { trim, back, out });
    }
    match trim(model, guest, host) {
        Ok(JointParams::Trim(trim)) => {
            let own = found.iter().flatten().find(|own| own.end == trim.guest_end);
            // Something else ends the wood before that, so this cut would do nothing.
            let is_short = match trim.guest_end {
                End::Start => from > INSIDE,
                End::End => to < g.length - INSIDE,
            };
            match own.map(|own| (own.end, gap(own))) {
                Some((end, gap)) if is_short && gap > MEET_TOLERANCE => {
                    Err(IssueKind::EndsBefore { end, gap })
                }
                _ => Ok(VisibleTrim {
                    trim,
                    back: 0.0,
                    out: 0.0,
                }),
            }
        }
        Ok(_) => Err(IssueKind::Degenerate),
        Err(IssueKind::EndsBefore { .. } | IssueKind::GoesPast { .. }) => {
            let gaps = found.iter().flatten().map(|own| (own.end, gap(own)));
            let nearest = gaps
                .filter(|(_, gap)| *gap > 0.0)
                .min_by(|a, b| a.1.total_cmp(&b.1));
            let (end, gap) = nearest.ok_or(IssueKind::DoNotMeet)?;
            Err(IssueKind::EndsBefore { end, gap })
        }
        Err(why) => Err(why),
    }
}

/// This cut, if it can be made in the model as it is.
pub fn trim_as(model: &Model, trim: Trim) -> Result<JointParams, Refusal> {
    verified(model, JointParams::Trim(trim))
}

/// What makes a beam end at a plane.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Reach {
    /// The end that is nearer to the plane, measured along the axis.
    pub end: End,
    /// So much longer the beam gets there.
    pub by: f64,
    /// The cut that the end then needs; none if the plane is square to the beam.
    pub cut: Option<EndCut>,
}

/// What makes this beam end at a plane in the world, whatever joints it has there.
pub fn up_to(model: &Model, id: ElementId, plane: &Plane) -> Result<Reach, Refusal> {
    let beam = beam(model, id)?;
    let normal = beam.frame.vector_to_local(plane.normal());
    if normal.x.abs() < MIN_COS {
        return Err(IssueKind::AngleTooSteep);
    }
    let level = normal.dot(beam.frame.point_to_local(plane.origin()));
    let from_middle = level - normal.dot(beam.centre(beam.length / 2.0));
    let end = if from_middle / normal.x < 0.0 {
        End::Start
    } else {
        End::End
    };
    let out = Beam::outward(end);
    let turn = normal.dot(out).signum();
    let (normal, level) = (normal * turn, level * turn);
    // The end cut goes through the corner that stays longest, so that one lies on the plane.
    let by = (level - beam.support_min(beam.end_x(end), normal)) / normal.dot(out);
    let is_square = normal.with_x(0.0).length() < SQUARE;
    let (mitre, plumb) = angles(end, normal).ok_or(IssueKind::AngleTooSteep)?;
    let cut = (!is_square).then_some(EndCut {
        element: id,
        end,
        mitre,
        plumb,
        inset: 0.0,
    });
    Ok(Reach { end, by, cut })
}

/// The end of `guest` and the large face of a sheet that belong together: the nearer to each other, the better.
fn reaching_sheet(
    model: &Model,
    guest: ElementId,
    host: ElementId,
) -> Result<(End, Face), Refusal> {
    let g = beam(model, guest)?;
    let mut best: Option<(f64, End, Face)> = None;
    for end in [End::Start, End::End] {
        for face in [Face::ZMin, Face::ZMax] {
            let side = Side::of(model, host, face)?;
            let along = -side.out.dot(g.frame.vector_to_world(Beam::outward(end)));
            if along < MIN_COS {
                continue;
            }
            let from = g.frame.point_to_world(g.centre(g.end_x(end)));
            let reach = (side.out.dot(from - side.point) / along).abs();
            if best.is_none_or(|(least, _, _)| reach < least - 1e-9) {
                best = Some((reach, end, face));
            }
        }
    }
    let (_, end, face) = best.ok_or(IssueKind::DoNotMeet)?;
    Ok((end, face))
}

/// A hanger like this one on the end of `guest` that reaches `host`, found as for [`trim`], under the side of the guest that
/// looks down. The host may be a sheet as well.
pub fn hanger(model: &Model, like: Hanger) -> Result<JointParams, Refusal> {
    let (guest, host) = (like.guest, like.host);
    let is_sheet = |element: &Element| matches!(element.kind, Kind::Panel { .. });
    let (guest_end, host_face) = if model.element(host).is_some_and(is_sheet) {
        reaching_sheet(model, guest, host)?
    } else {
        reaching(model, guest, host)?
    };
    let element = model
        .element(guest)
        .ok_or(IssueKind::MissingElement(guest))?;
    let hanger = Hanger {
        guest_end,
        host_face,
        seat: lowest_side(element).ok_or(IssueKind::NotABeam(guest))?,
        ..like
    };
    hanger_sizes(model, &hanger)?;
    verified(model, JointParams::Hanger(hanger))
}

/// Refuses sizes that no hanger has, or none for this timber.
pub fn hanger_sizes(model: &Model, hanger: &Hanger) -> Result<(), Refusal> {
    hanger
        .check_sizes(model)
        .map_err(|error| size_outside(&error))
}

/// Brackets like these in the corner between two timbers that has the most wood under both legs, or in the one at the
/// `wanted` side of the guest.
pub fn bracket(model: &Model, like: Bracket, wanted: Option<Face>) -> Result<JointParams, Refusal> {
    let (guest_face, host_face) = best_corner(model, &like, wanted)?;
    verified(
        model,
        JointParams::Bracket(Bracket {
            guest_face,
            host_face,
            ..like
        }),
    )
}

/// The width of a tenon on a timber of this height that has wood for it.
pub(crate) fn usual_tenon_width(height: f64) -> f64 {
    share_of(height, 0.7).min(height)
}

/// The width of a tenon for which none was given.
pub(crate) fn tenon_width(model: &Model, p: &Tenon) -> Result<f64, Refusal> {
    let usual = usual_tenon_width(beam(model, p.guest)?.height());
    Ok(match room(model, p)? {
        Some(room) if room < usual => share_of(room.max(1.0), 1.0),
        _ => usual,
    })
}

/// A tenon on the end of `guest` that reaches `host`, found as for [`trim`]. The tenon is centred
/// in the guest section, or in the wood that a square one has.
pub fn tenon(
    model: &Model,
    guest: ElementId,
    host: ElementId,
    options: TenonOptions,
) -> Result<JointParams, Refusal> {
    tenon_with_usual(
        model,
        guest,
        host,
        options,
        usual_tenon_length(false, TenonDirection::Axis),
    )
}

/// Suggests a tenon with a workshop length when the command has left it open.
pub fn tenon_with_usual(
    model: &Model,
    guest: ElementId,
    host: ElementId,
    options: TenonOptions,
    usual_length: f64,
) -> Result<JointParams, Refusal> {
    let (guest_end, host_face) = reaching(model, guest, host)?;
    let height = beam(model, guest)?.height();
    let mut tenon = Tenon {
        guest,
        guest_end,
        host,
        host_face,
        thickness: options.thickness,
        width: options.width.unwrap_or(height),
        length: options.length.unwrap_or(1.0),
        offset_y: options.offset[0],
        offset_z: options.offset[1],
        play: options.play,
        direction: options.direction.unwrap_or(TenonDirection::USUAL),
        shape: options.shape,
    };
    if options.width.is_none() {
        tenon.width = tenon_width(model, &tenon)?;
    }
    let leans = slants(model, &tenon);
    let length = |direction| {
        let usual = workshop_tenon_length(leans, direction, usual_length);
        options.length.unwrap_or(usual)
    };
    tenon.length = length(tenon.direction);
    let along = Tenon {
        direction: TenonDirection::Axis,
        length: length(TenonDirection::Axis),
        ..tenon
    };
    match verified(model, JointParams::Tenon(tenon)) {
        Err(IssueKind::Askew) if options.direction.is_none() => {
            verified(model, JointParams::Tenon(along))
        }
        found => found,
    }
}

/// A step joint at the end of `guest` that reaches `host`, found as for [`trim`].
pub fn step(
    model: &Model,
    guest: ElementId,
    host: ElementId,
    options: StepOptions,
) -> Result<JointParams, Refusal> {
    let (g, h) = (rect_beam(model, guest)?, rect_beam(model, host)?);
    let between = g.frame.x().cross(h.frame.x()).length().min(1.0).asin();
    if between < 1e-3 {
        return Err(IssueKind::ParallelAxes);
    }
    // How steep the guest stands depends on the face; one that is too flat is so on every face.
    check_lean(between.min(std::f64::consts::FRAC_PI_4))?;
    let (guest_end, host_face) = reaching(model, guest, host)?;
    let (_, out) = face_plane(&h, host_face);
    verified(
        model,
        JointParams::Step(Step {
            guest,
            guest_end,
            host,
            host_face,
            kind: options.kind,
            depth: options.depth.unwrap_or(out.dot(h.size()).abs() / 5.0),
            heel_depth: options.heel_depth,
            gap: options.gap,
            full_width: options.full_width,
        }),
    )
}

/// Side faces that look up by less than this more than another (the sine of the angle) are as good as that.
const AS_HIGH: f64 = 0.05;

/// The face of the host that the pocket is open to. The guest is put in with both ends at once, so a dovetail
/// at its other end says the side. Else it comes from above, and where both sides look up alike, as with a post or a
/// rafter, from the front of the guest (-Y): that is one and the same side at both of its ends.
fn entry_of(
    model: &Model,
    (guest, g): (ElementId, &Beam),
    guest_end: End,
    (h, host_face): (&Beam, Face),
    wanted: Option<Face>,
) -> Result<Face, Refusal> {
    let beside = || {
        SIDE_FACES
            .into_iter()
            .filter(|face| !face.same_axis(host_face))
    };
    let towards = |way: DVec3| most_towards(h, beside(), way).ok_or(IssueKind::DoNotMeet);
    let out = |beam: &Beam, face: Face| beam.frame.vector_to_world(face_plane(beam, face).1);
    if let Some(wanted) = wanted {
        let (value, entry) = towards(out(g, wanted))?;
        return (value > ALIGNED)
            .then_some(entry)
            .ok_or(IssueKind::EntryClosed);
    }
    let other = model.joints().find_map(|joint| match &joint.params {
        JointParams::Dovetail(p) if p.guest == guest && p.guest_end != guest_end => {
            Some(out(&beam(model, p.host).ok()?, p.entry))
        }
        _ => None,
    });
    if let Some(other) = other {
        let (value, entry) = towards(other)?;
        if value > ALIGNED {
            return Ok(entry);
        }
    }
    let (highest, up) = towards(DVec3::Z)?;
    let alike = beside().filter(|face| out(h, *face).z > highest - AS_HIGH);
    if alike.count() < 2 {
        return Ok(up);
    }
    Ok(towards(out(g, Face::YMin))?.1)
}

/// The side of the guest that looks to where it is put in from.
pub fn dovetail_entry(model: &Model, p: &Dovetail) -> Option<Face> {
    let (guest, host) = (beam(model, p.guest).ok()?, beam(model, p.host).ok()?);
    let up = host.frame.vector_to_world(face_plane(&host, p.entry).1);
    let (value, face) = most_towards(&guest, SIDE_FACES, up)?;
    (value > ALIGNED).then_some(face)
}

/// A dovetail on the end of `guest` that reaches `host`, found as for [`trim`]. The guest is put in from one of the
/// two side faces of the host beside the one it meets: the wanted one, else the one that `entry_of` finds.
pub fn dovetail(
    model: &Model,
    guest: ElementId,
    host: ElementId,
    options: DovetailOptions,
) -> Result<JointParams, Refusal> {
    let (g, h) = (rect_beam(model, guest)?, rect_beam(model, host)?);
    let (guest_end, host_face) = reaching(model, guest, host)?;
    let entry = entry_of(
        model,
        (guest, &g),
        guest_end,
        (&h, host_face),
        options.entry,
    )?;
    let up = h.frame.vector_to_world(face_plane(&h, entry).1);
    let (height, width) = g.section_along(g.frame.vector_to_local(up))?;
    verified(
        model,
        JointParams::Dovetail(Dovetail {
            guest,
            guest_end,
            host,
            host_face,
            entry,
            length: options.length,
            width: options.width.unwrap_or_else(|| share_of(width, 0.7)),
            height: options.height.unwrap_or_else(|| share_of(height, 0.75)),
            flank: options.flank,
            clearance: options.clearance,
        }),
    )
}

/// A birdsmouth of `rafter` on `purlin`.
///
/// Rule: the seat is the purlin face (of all six) whose outward normal points most towards world
/// up, and it must point up clearly (more than 0.3). The rafter's axis is turned to rise, and its
/// horizontal part gives the downhill direction. The heel is a face on a different axis than the
/// seat whose outward normal points downhill, again clearly (more than 0.3); of several, the one
/// that the rafter reaches first behind the seat, which makes the least deep notch. A hip rafter
/// that crosses a purlin at 45 degrees or more finds its side and not its far end this way, and a
/// rafter on the end of a tie beam that end. Reason: the rafter rests with its weight on the seat,
/// and its load pushes it down the slope. The heel on the eaves side is the vertical wall the foot
/// pushes against, so the purlin holds the rafter from the outside and the notch cannot slide off.
/// Ties go to the sides before the ends. A level or plumb rafter has no downhill side and is
/// refused.
pub fn birdsmouth(
    model: &Model,
    rafter: ElementId,
    purlin: ElementId,
    max_depth: Option<f64>,
) -> Result<JointParams, Refusal> {
    let r = beam(model, rafter)?;
    let p = rect_beam(model, purlin)?;
    let mut axis = r.frame.x();
    if axis.z < 0.0 {
        axis = -axis;
    }
    let level = DVec3::new(axis.x, axis.y, 0.0);
    if axis.z < 0.01 || level.length() < 0.01 {
        return Err(IssueKind::NoPitch);
    }
    let downhill = -level.normalize();
    let (up, seat) = most_towards(&p, ALL_FACES, DVec3::Z).ok_or(IssueKind::NoContact)?;
    if up < 0.3 {
        return Err(IssueKind::NoContact);
    }
    let is_heel = |face: Face| {
        let (_, outward) = face_plane(&p, face);
        !face.same_axis(seat) && p.frame.vector_to_world(outward).dot(downhill) >= 0.3
    };
    let heels = SIDE_FACES
        .into_iter()
        .chain([Face::XMin, Face::XMax])
        .filter(|face| is_heel(*face));
    let heel = first_behind(&r, -axis, &p, seat, heels)
        // Nothing lies behind the seat: the check below says what is wrong.
        .or_else(|| ALL_FACES.into_iter().find(|face| is_heel(*face)))
        .ok_or(IssueKind::NoContact)?;
    verified(
        model,
        JointParams::Birdsmouth(Birdsmouth {
            rafter,
            purlin,
            seat,
            heel,
            max_depth,
        }),
    )
}

/// Which of the faces of `host` the lowest line of `rafter` reaches first, going from where it
/// passes the plane of `seat` along `slope`, its axis pointing down.
fn first_behind(
    rafter: &Beam,
    slope: DVec3,
    host: &Beam,
    seat: Face,
    faces: impl IntoIterator<Item = Face>,
) -> Option<Face> {
    // Square to the axis, as far down as possible, and the size of the section that way.
    let under = (DVec3::NEG_Z + slope * slope.z).try_normalize()?;
    let half = rafter.size() / 2.0;
    let depth =
        rafter.frame.y().dot(under).abs() * half.y + rafter.frame.z().dot(under).abs() * half.z;
    let lowest = rafter.frame.point_to_world(rafter.centre(0.0)) + under * depth;
    // How far it is along the slope from the start of the rafter to the plane of a face.
    let reached = |face: Face| {
        let (point, outward) = face_plane(host, face);
        let normal = host.frame.vector_to_world(outward);
        let along = normal.dot(slope);
        (along.abs() > 1e-9).then(|| normal.dot(host.frame.point_to_world(point) - lowest) / along)
    };
    let start = reached(seat)?;
    let mut best: Option<(f64, Face)> = None;
    for face in faces {
        if let Some(distance) = reached(face).map(|at| at - start)
            && distance > -1e-6
            && best.is_none_or(|(top, _)| distance < top - 1e-3)
        {
            best = Some((distance, face));
        }
    }
    best.map(|(_, face)| face)
}

/// The ends of two beams that lie nearest to each other, measured between the centres of the end
/// faces, among the pairs that `fits` accepts by their outward directions in the world. Ties go to
/// the start end, first beam first.
fn nearest_ends(a: &Beam, b: &Beam, fits: impl Fn(DVec3, DVec3) -> bool) -> Option<(End, End)> {
    let centre = |beam: &Beam, end: End| beam.frame.point_to_world(beam.centre(beam.end_x(end)));
    let outward = |beam: &Beam, end: End| beam.frame.vector_to_world(Beam::outward(end));
    let mut best: Option<(f64, End, End)> = None;
    for first in [End::Start, End::End] {
        for second in [End::Start, End::End] {
            let distance = centre(a, first).distance(centre(b, second));
            if fits(outward(a, first), outward(b, second))
                && best.is_none_or(|(top, _, _)| distance < top - 1e-9)
            {
                best = Some((distance, first, second));
            }
        }
    }
    best.map(|(_, first, second)| (first, second))
}

/// A splice of two beams in one line, at the ends that look at each other. `first` loses its half
/// from the side face that looks most upwards, so `second` lies on top; ties, as with posts, go to
/// the face order -Y, +Y, -Z, +Z.
pub fn splice(
    model: &Model,
    first: ElementId,
    second: ElementId,
    options: SpliceOptions,
) -> Result<JointParams, Refusal> {
    let (a, b) = (rect_beam(model, first)?, rect_beam(model, second)?);
    let (first_end, second_end) =
        nearest_ends(&a, &b, |u, v| u.dot(v) < -ALIGNED).ok_or(IssueKind::NotInLine)?;
    let (_, open) = most_towards(&a, SIDE_FACES, DVec3::Z).ok_or(IssueKind::NotInLine)?;
    let (_, up) = face_plane(&a, open);
    verified(
        model,
        JointParams::Splice(Splice {
            first,
            first_end,
            second,
            second_end,
            open,
            kind: options.kind,
            length: options.length.unwrap_or(2.0 * up.dot(a.size()).abs()),
            clearance: options.clearance,
            step: options.step,
            face_clearance: options.face_clearance,
            wedge: options.wedge,
        }),
    )
}

/// A bridle joint of two timbers, at the end of each that lies nearest to the other one. `first` gets the tenon.
pub fn bridle(
    model: &Model,
    first: ElementId,
    second: ElementId,
    options: BridleOptions,
) -> Result<JointParams, Refusal> {
    let (a, b) = (rect_beam(model, first)?, rect_beam(model, second)?);
    let (first_end, second_end) = nearest_ends(&a, &b, |_, _| true).ok_or(IssueKind::DoNotMeet)?;
    let common = crate::bridle::common(model, (first, first_end), (second, second_end))?;
    let third = common - 2.0 * (common / 3.0).round();
    verified(
        model,
        JointParams::Bridle(Bridle {
            first,
            first_end,
            second,
            second_end,
            thickness: options.thickness.unwrap_or(third),
            clearance: options.clearance,
        }),
    )
}

/// The ridge cut of two rafters, at the end of each that lies nearest to the other one, with `gap` between them.
pub fn ridge(
    model: &Model,
    first: ElementId,
    second: ElementId,
    gap: f64,
) -> Result<JointParams, Refusal> {
    let a = beam(model, first)?;
    let b = beam(model, second)?;
    let (first_end, second_end) = nearest_ends(&a, &b, |_, _| true).ok_or(IssueKind::DoNotMeet)?;
    verified(
        model,
        JointParams::RidgeCut(RidgeCut::Pair {
            first,
            first_end,
            second,
            second_end,
            gap,
        }),
    )
}

/// What works the ends that a ridge cut or a bridle joint works anew: the other one of these two kinds between the same
/// ends, and the cuts that end one of the two rafters alone at the ridge that `params` makes, such as the plumb cuts
/// of a roof with unequal pitches. Left in place they would take from one side what the mitre gives it, and
/// leave a wedge open between both.
pub fn cuts_before_ridge(model: &Model, params: &JointParams) -> Vec<JointId> {
    let ends = |params: &JointParams| match params {
        JointParams::RidgeCut(RidgeCut::Pair {
            first,
            first_end,
            second,
            second_end,
            ..
        }) => Some([(*first, *first_end), (*second, *second_end)]),
        JointParams::Bridle(p) => Some([(p.first, p.first_end), (p.second, p.second_end)]),
        _ => None,
    };
    let Some([(first, first_end), (second, second_end)]) = ends(params) else {
        return Vec::new();
    };
    let (Ok(a), Ok(b)) = (beam(model, first), beam(model, second)) else {
        return Vec::new();
    };
    let (apex, _) = ridge_apex((&a, first_end), (&b, second_end));
    let is_end = |id: ElementId, end: End| {
        (id, end) == (first, first_end) || (id, end) == (second, second_end)
    };
    let kind = std::mem::discriminant(params);
    let ends_there = |params: &JointParams| match params {
        JointParams::EndCut(p) => is_end(p.element, p.end),
        JointParams::RidgeCut(RidgeCut::Plumb { element, end }) => is_end(*element, *end),
        JointParams::PlaneCut(p) => {
            let (own, end) = if p.element == first {
                (&a, first_end)
            } else if p.element == second {
                (&b, second_end)
            } else {
                return false;
            };
            let normal = p.normal.normalize_or_zero();
            let off = normal.dot(own.frame.point_to_local(apex) - p.point);
            let outward = Beam::outward(end);
            normal.dot(outward).abs() >= MIN_COS
                && normal.dot(outward) * normal.dot(p.keep - p.point) < 0.0
                && off.abs() < MEET_TOLERANCE
        }
        other if std::mem::discriminant(other) != kind => {
            ends(other).is_some_and(|both| both.into_iter().all(|(id, end)| is_end(id, end)))
        }
        _ => false,
    };
    let joints = model.joints().filter(|joint| joint.pieces.is_empty());
    let joints = joints.filter(|joint| ends_there(&joint.params));
    joints.map(|joint| joint.id).collect()
}

/// A half lap of two crossing beams. The evaluation checks that the axes are not parallel, cross
/// close enough, and that the sections overlap in depth.
pub fn half_lap(
    model: &Model,
    first: ElementId,
    second: ElementId,
    options: LapOptions,
) -> Result<JointParams, Refusal> {
    verified(
        model,
        JointParams::HalfLap(HalfLap {
            first,
            second,
            ratio: options.ratio,
            clearance: options.clearance,
            opposite: false,
            side_clearance: options.side_clearance,
            back_cut: options.back_cut,
        }),
    )
}

/// A hole along a line in world coordinates through the named elements.
pub fn drilling(
    model: &Model,
    elements: &[ElementId],
    start: DVec3,
    direction: DVec3,
    diameter: f64,
    depth: Option<f64>,
) -> Result<JointParams, Refusal> {
    verified(
        model,
        JointParams::Drilling(Drilling {
            elements: elements.to_vec(),
            origin: start,
            direction,
            diameter,
            depth,
            anchor: None,
        }),
    )
}

/// The end of a beam that is nearer to a world point; the start end if both are equally near.
pub fn end_at(model: &Model, element: ElementId, point: DVec3) -> Result<End, Refusal> {
    let b = beam(model, element)?;
    let distance = |end: End| {
        b.frame
            .point_to_world(b.centre(b.end_x(end)))
            .distance(point)
    };
    if distance(End::End) < distance(End::Start) - 1e-9 {
        Ok(End::End)
    } else {
        Ok(End::Start)
    }
}
