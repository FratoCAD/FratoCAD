//! Cutting through what a plane does not go across: a timber along its length, or a panel.
//!
//! Each piece is a timber of its own with the smallest blank that holds it. A joint stays one where a piece takes with
//! it exactly what the whole timber took there, and where the other timber keeps its cuts. All else becomes cuts
//! of the pieces' own, so that nothing changes but the cut that was asked for.

use std::borrow::Cow;
use std::collections::BTreeSet;
use std::panic::{AssertUnwindSafe, catch_unwind};

use frato_command::{CommandError, Language, Message};
use frato_geom::{Convex, Cut, DVec2, DVec3, Frame, Plane, Region};
use frato_timber::wood::sides;
use frato_timber::{
    Element, ElementId, IssueKind, Joint, JointId, JointParams, Kind, Model, ModelError, Part,
    PlaneCut, Section,
};

use crate::braces::mm;
use crate::fasteners::refit_all;
use crate::geometry::Geometry;
use crate::splitting::{
    Half, Halves, Left, TOLERANCE, bare_note, cuts_of, gone_note, joints_at_one_place, kept_note,
    share_list, twin_note, what_is_left,
};
use crate::taking::{self, NOTHING, taken};

/// A direction that leaves an axis by less runs along it.
const STRAIGHT: f64 = 1e-9;
/// Lengths that differ by less are the same (mm).
const SAME: f64 = 1e-6;
/// A part of a panel with less than this is dust (mm2).
const DUST: f64 = 1.0;
/// How often the blanks are made longer, because joints that did so are no longer there.
const ROUNDS: usize = 4;

/// The plane of the cut in the frame of the element.
pub(crate) struct Saw {
    pub(crate) point: DVec3,
    /// Of length 1, towards the second piece: along the element, unless the plane does so.
    pub(crate) normal: DVec3,
    /// Whether it goes through all four long edges of a beam.
    pub(crate) is_across: bool,
}

impl Saw {
    pub(crate) fn new(frame: &Frame, point: DVec3, normal: DVec3) -> Self {
        let normal = frame.vector_to_local(normal).normalize_or_zero();
        let is_tiny = normal.abs().cmplt(DVec3::splat(STRAIGHT));
        let normal = DVec3::select(is_tiny, DVec3::ZERO, normal).normalize_or_zero();
        let is_back = normal.x < 0.0;
        Self {
            point: frame.point_to_local(point),
            normal: if is_back { -normal } else { normal },
            is_across: false,
        }
    }

    /// Towards the axis that it is nearest to: a plane that hardly leaves the length of a timber parts it across that.
    fn towards_its_axis(&self) -> DVec3 {
        if self.is_across {
            return self.normal;
        }
        let parts = self.normal.to_array().into_iter();
        let most = parts.reduce(|most, part| {
            if part.abs() > most.abs() + STRAIGHT {
                part
            } else {
                most
            }
        });
        if most.is_some_and(|most| most < 0.0) {
            -self.normal
        } else {
            self.normal
        }
    }

    /// Where the wood of the two pieces ends, each with its normal towards what goes, and a point on either.
    fn faces(&self, gap: f64) -> Result<([Plane; 2], [DVec3; 2]), Message> {
        let normal = self.towards_its_axis();
        let by = normal * (gap / 2.0);
        let points = [self.point - by, self.point + by];
        let [a, b] = points;
        let face = |point, normal| {
            Plane::new(point, normal).map_err(|error| said(&ModelError::Geometry(error)))
        };
        Ok(([face(a, normal)?, face(b, -normal)?], points))
    }
}

pub(crate) fn misses() -> Message {
    Message::new(
        "the plane does not cut it",
        "die Ebene schneidet das Holz nicht",
    )
}

/// What a cut gives.
pub(crate) struct Sawn {
    pub(crate) model: Model,
    /// The first one has the number of the whole element.
    pub(crate) pieces: Vec<ElementId>,
    pub(crate) notes: Vec<Message>,
    pub(crate) receipts: crate::commands::Receipts,
}

/// A piece as it is sawn out of the whole element, whose frame everything is given in but the element itself.
struct Blank {
    element: Element,
    from: DVec3,
    wood: Convex,
    /// The plane that is left to be cut, its normal towards what goes.
    plane: Option<Plane>,
}

/// Measures that come out of the plane read as what they mean.
fn clean(value: DVec3) -> DVec3 {
    let rounded = (value * 1e6).round() / 1e6;
    let is_same = (value - rounded).abs().cmplt(DVec3::splat(1e-8));
    DVec3::select(is_same, rounded, value)
}

fn bounds(wood: &Convex) -> (DVec3, DVec3) {
    let start = (DVec3::splat(f64::MAX), DVec3::splat(f64::MIN));
    let corners = wood.corners().iter();
    let (low, high) = corners.fold(start, |(l, h), c| (l.min(*c), h.max(*c)));
    (clean(low), clean(high))
}

fn said(error: &ModelError) -> Message {
    Message::from(error)
}

fn moved_to(element: &Element, from: DVec3, kind: Kind) -> Result<Element, Message> {
    let mut piece = element.clone();
    let by = element.frame.vector_to_world(from);
    let frame = element.frame.moved(by);
    piece.frame = frame.map_err(|error| said(&ModelError::Geometry(error)))?;
    piece.kind = kind;
    Ok(piece)
}

/// What of a squared timber lies behind a plane. It is `extension` longer than it is drawn, and its pieces are made
/// longer by `more`. What the planes `gone` took from it before needs no blank.
fn beam_blank(
    element: &Element,
    length: f64,
    extension: (f64, f64),
    (plane, gone): (&Plane, &[Plane]),
    more: (f64, f64),
) -> Result<Vec<Blank>, Message> {
    let whole = taking::wood_between(element, -extension.0, length + extension.1);
    let mut planes = std::iter::once(plane).chain(gone);
    let left = whole.and_then(|whole| planes.try_fold(whole, |left, plane| left.behind(plane)));
    let Some((low, high)) = left.as_ref().map(bounds) else {
        return Ok(Vec::new());
    };
    if (high - low).min_element() <= TOLERANCE {
        return Ok(Vec::new());
    }
    let Some(wood) = Convex::block(low, high).and_then(|block| block.behind(plane)) else {
        return Ok(Vec::new());
    };
    // Joints make a timber longer, so its drawn length ends where that of the whole one did.
    let (mut from, mut to) = (low.x.max(0.0), high.x.min(length));
    if to - from <= TOLERANCE {
        (from, to) = (low.x, high.x);
    }
    let from = low.with_x(from - more.0);
    let size = clean(high.with_x(to + more.1) - from);
    let section = Section::Rect {
        width: size.y,
        height: size.z,
    };
    let length = size.x;
    let is_whole = (high - low).element_product() - wood.volume() <= NOTHING;
    Ok(vec![Blank {
        element: moved_to(element, from, Kind::Beam { section, length })?,
        from,
        wood,
        plane: (!is_whole).then_some(*plane),
    }])
}

/// The planes of its own that have cut an element before.
fn planes_before(model: &Model, part: &Part) -> Vec<Plane> {
    let gone = part.cuts.iter().filter_map(|cut| {
        let joint = model.joint(cut.joint)?;
        match (&joint.params, &cut.cut) {
            (JointParams::PlaneCut(_), Cut::Trim(plane)) => Some(*plane),
            _ => None,
        }
    });
    gone.collect()
}

/// Whether one of the pieces of a squared timber that is cut across needs less than its whole section, or is shorter than up to the plane,
/// because of what plane cuts took from it before.
pub(crate) fn needs_less(model: &Model, id: ElementId, saw: &Saw, gap: f64) -> bool {
    let (Some(element), Ok(part)) = (model.element(id), model.part(id)) else {
        return false;
    };
    let Kind::Beam {
        section: Section::Rect { .. },
        length,
    } = &element.kind
    else {
        return false;
    };
    let gone = planes_before(model, &part);
    let Ok((faces, _)) = saw.faces(gap) else {
        return false;
    };
    let size = |face: &Plane, gone: &[Plane]| {
        let blanks = beam_blank(element, *length, part.extension, (face, gone), (0.0, 0.0));
        match blanks.ok()?.first()?.element.kind {
            Kind::Beam { section, length } => {
                Some(DVec3::new(length, section.width(), section.height()))
            }
            Kind::Panel { .. } | Kind::Body(_) => None,
        }
    };
    let sizes = faces
        .iter()
        .filter_map(|face| Some(size(face, &[])? - size(face, &gone)?));
    let less = sizes.fold(DVec3::ZERO, DVec3::max);
    less.max_element() > TOLERANCE
}

/// Whether two ways to cut a timber do the same but for the blanks of its pieces: every joint is at the same timbers, and
/// the pieces and all that they are joined to have the same volume.
pub(crate) fn is_same(
    geometry: &dyn Geometry,
    (one, pieces): (&Model, &[ElementId]),
    (other, others): (&Model, &[ElementId]),
) -> bool {
    // The pieces have cuts of their own, which differ with their blanks.
    let attached = |model: &Model| {
        let joints = model.joints().filter_map(|joint| {
            let at: BTreeSet<ElementId> = joint.elements().into_iter().collect();
            match joint.params {
                JointParams::PlaneCut(_) | JointParams::Recess(_) => at
                    .is_disjoint(&pieces.iter().copied().collect())
                    .then_some((None, at)),
                _ => Some((Some(joint.id), at)),
            }
        });
        let mut all: Vec<_> = joints.collect();
        all.sort();
        all
    };
    let joints = attached(one);
    if pieces != others || joints != attached(other) {
        return false;
    }
    let near = joints.into_iter().map(|(_, at)| at);
    let near = near.filter(|at| pieces.iter().any(|piece| at.contains(piece)));
    let mut all: BTreeSet<ElementId> = near.flatten().collect();
    all.extend(pieces);
    all.into_iter().all(|id| {
        let (Ok(a), Ok(b)) = (one.part(id), other.part(id)) else {
            return false;
        };
        let volume = |part: &Part| taking::volume_left(geometry, part);
        a == b
            || volume(&a)
                .zip(volume(&b))
                .is_some_and(|(a, b)| (a - b).abs() <= NOTHING)
    })
}

/// What of an outline lies behind the line in which a plane leaves most of a panel between two heights.
fn behind_line(
    outline: &Region,
    plane: &Plane,
    heights: (f64, f64),
) -> Result<Vec<Region>, Message> {
    let (normal, up) = (plane.normal().truncate(), plane.normal().z);
    let most = (-up * heights.0).max(-up * heights.1);
    let level = plane.normal().dot(plane.origin()) + most;
    let mut corners = outline.outer().iter();
    if normal.length() < STRAIGHT || corners.all(|corner| normal.dot(*corner) < level + SAME) {
        return Ok(vec![outline.clone()]);
    }
    let on_line = normal * (level / normal.length_squared());
    outline.behind(on_line, normal).map_err(|_| {
        Message::new(
            "the plane goes just through a corner of an opening; move it a little",
            "die Ebene geht genau durch die Ecke eines Ausschnitts; verschiebe sie ein wenig",
        )
    })
}

/// What of a panel lies behind a plane: one part, or several if its outline comes apart. Each is as small as what the
/// planes `gone` left before allows. What is too small to be a part goes to `dust` with its size.
fn panel_blanks(
    element: &Element,
    outline: &Region,
    (plane, gone): (&Plane, &[Plane]),
    dust: &mut Vec<DVec3>,
) -> Result<Vec<Blank>, Message> {
    let Some(whole) = taking::wood(element) else {
        return Ok(Vec::new());
    };
    let start = bounds(&whole);
    let planes: Vec<Plane> = std::iter::once(plane).chain(gone).copied().collect();
    let Some(left) = planes
        .iter()
        .try_fold(whole, |left, plane| left.behind(plane))
    else {
        return Ok(Vec::new());
    };
    let (low, high) = bounds(&left);
    let mut parts = vec![outline.clone()];
    for plane in &planes {
        let mut next = Vec::new();
        for part in &parts {
            next.extend(behind_line(part, plane, (low.z, high.z))?);
        }
        parts = next;
    }
    let mut blanks = Vec::new();
    for part in parts {
        let around = part.box_behind((start.0.z, start.1.z), &planes);
        let Some((low, high)) = around.map(|(low, high)| (clean(low), clean(high))) else {
            continue;
        };
        let size = high - low;
        if part.area() <= DUST || size.min_element() <= SAME {
            dust.push(size);
            continue;
        }
        // Planes that lean against each other leave less than each of them does.
        let mut part = part;
        for (at, normal) in [
            (low, DVec3::NEG_X),
            (low, DVec3::NEG_Y),
            (high, DVec3::X),
            (high, DVec3::Y),
        ] {
            let side =
                Plane::new(at, normal).map_err(|error| said(&ModelError::Geometry(error)))?;
            if let [one] = behind_line(&part, &side, (low.z, high.z))?.as_slice() {
                part = one.clone();
            }
        }
        // Its outline keeps the distance from its frame that the whole one has.
        let from = clean(low - start.0);
        let shift = |ring: &Vec<DVec2>| {
            let corners = ring
                .iter()
                .map(|c| clean((*c - from.truncate()).extend(0.0)));
            corners.map(DVec3::truncate).collect::<Vec<DVec2>>()
        };
        let region = Region::new(
            shift(&part.outer().to_vec()),
            part.holes().iter().map(shift).collect(),
        );
        let outline = region.map_err(|error| said(&ModelError::Geometry(error)))?;
        let mut ends = part.outer().iter().flat_map(|corner| {
            let ends = [low.z, high.z].into_iter();
            ends.map(|z| plane.signed_distance(corner.extend(z)))
        });
        let is_cut = ends.any(|distance| distance > SAME);
        let Some(wood) = Convex::block(low, high).and_then(|block| block.behind(plane)) else {
            continue;
        };
        let thickness = size.z;
        blanks.push(Blank {
            element: moved_to(element, from, Kind::Panel { outline, thickness })?,
            from,
            wood,
            plane: is_cut.then_some(*plane),
        });
    }
    Ok(blanks)
}

/// Something of a panel that is no part.
fn dust_note(piece: &str, size: DVec3) -> Message {
    let named = |language| {
        let size = size.to_array().map(|side| mm(side, language));
        size.join(" x ")
    };
    let (en, de) = (named(Language::English), named(Language::German));
    Message::new(
        format!("A rest of {piece} is too small for a part and was left out: {en} mm"),
        format!("Ein Rest von {piece} ist zu klein für ein eigenes Teil und entfällt: {de} mm"),
    )
}

/// The whole element and what is known of it.
struct Whole<'a> {
    geometry: &'a dyn Geometry,
    before: &'a Model,
    id: ElementId,
}

/// Cuts one element through. The message says why it cannot be done.
pub(crate) fn saw(
    geometry: &dyn Geometry,
    before: &Model,
    id: ElementId,
    saw: &Saw,
    gap: f64,
) -> Result<Result<Sawn, Message>, CommandError> {
    let done = match sawn(geometry, before, id, saw, gap) {
        Ok(done) => done,
        Err(why) => return Ok(Err(why)),
    };
    let Sawn {
        mut model,
        pieces,
        mut notes,
        receipts,
    } = done;
    let both = |other: ElementId| {
        if other == id {
            pieces.clone()
        } else {
            vec![other]
        }
    };
    notes.extend(refit_all(before, &mut model, both)?);
    Ok(Ok(Sawn {
        model,
        pieces,
        notes,
        receipts,
    }))
}

fn sawn(
    geometry: &dyn Geometry,
    before: &Model,
    id: ElementId,
    saw: &Saw,
    gap: f64,
) -> Result<Sawn, Message> {
    let unknown = || said(&ModelError::UnknownElement(id));
    let element = before.element(id).ok_or_else(unknown)?;
    let mut solved = before.clone();
    for joint in before.joints().filter(|joint| !joint.enabled) {
        let switched = solved.set_joint_enabled(joint.id, true);
        switched.map_err(|error| said(&error))?;
    }
    let part = solved.part(id).map_err(|error| said(&error))?;
    let (planes, [point_a, point_b]) = saw.faces(gap)?;
    let normal = saw.towards_its_axis();
    // Only what is switched on makes it longer or has cut it before.
    let own = before.part(id).map_err(|error| said(&error))?;
    let gone = planes_before(before, &own);
    let blanks = |side: &Plane, gone: &[Plane], more, dust: &mut Vec<DVec3>| match &element.kind {
        Kind::Beam {
            section: Section::Rect { .. },
            length,
        } => beam_blank(element, *length, own.extension, (side, gone), more),
        Kind::Panel { outline, .. } => panel_blanks(element, outline, (side, gone), dust),
        Kind::Beam { .. } => Err(Message::new(
            "a round timber cannot be cut along its length, as half of it has no section that the lists know. Copy it and take one side off each of the two with \"cutoff\"",
            "ein Rundholz lässt sich nicht der Länge nach durchschneiden, weil ein halbes keinen Querschnitt hat, den die Listen kennen. Kopiere es und nimm mit „kappen“ von beiden je eine Seite weg",
        )),
        Kind::Body(body) if body.profile.is_some() => Err(Message::new(
            "it is a steel beam, and these are not parted yet. Copy it and take one side off each of the two with \"cutoff\"",
            "es ist ein Stahlträger, und die lassen sich noch nicht teilen. Kopiere ihn und nimm mit „kappen“ von beiden je eine Seite weg",
        )),
        Kind::Body(_) => Err(Message::new(
            "it is a body from another program and has no measures that two pieces could get. Copy it and take one side off each of the two with \"cutoff\"",
            "es ist ein Körper aus einem anderen Programm und hat keine Maße, die zwei Stücke bekommen könnten. Kopiere ihn und nimm mit „kappen“ von beiden je eine Seite weg",
        )),
    };
    let mut sides = Vec::new();
    for plane in planes {
        if blanks(&plane, &[], (0.0, 0.0), &mut Vec::new())?.is_empty() {
            return Err(misses());
        }
        sides.push(plane);
    }
    let left = what_is_left(geometry, before, id, (point_a, point_b, normal))?;
    if let Left::Only { second } = left {
        sides.remove(usize::from(!second));
    }
    let (mut more, mut dust) = (Vec::new(), Vec::new());
    for plane in &sides {
        let count = blanks(plane, &gone, (0.0, 0.0), &mut dust)?.len();
        if count == 0 {
            return Err(misses());
        }
        more.push(vec![(0.0, 0.0); count]);
    }
    let mut sides: Vec<_> = sides.into_iter().zip(more).collect();
    let whole = Whole {
        geometry,
        before,
        id,
    };
    for _ in 0..ROUNDS {
        let mut all = Vec::new();
        for (plane, more) in &sides {
            for (at, more) in more.iter().enumerate() {
                let made = blanks(plane, &gone, *more, &mut Vec::new())?;
                all.extend(made.into_iter().nth(at));
            }
        }
        let (mut done, halves) = whole.divided(&all, &part, left)?;
        // What joints had made longer has to be so still, where there is wood.
        let mut is_short = false;
        let more = sides.iter_mut().flat_map(|(_, more)| more);
        for ((more, piece), blank) in more.zip(&halves.pieces).zip(&all) {
            let lacks = lacking(&done.model, piece, blank, &own);
            is_short |= lacks.0 > SAME || lacks.1 > SAME;
            *more = (more.0 + lacks.0, more.1 + lacks.1);
        }
        if !is_short {
            whole.checked(&done, &halves)?;
            let name = before.called(id);
            let left_out = dust.iter().map(|size| dust_note(&name, *size));
            done.sawn.notes.extend(left_out);
            if left != Left::Both {
                done.sawn.notes.push(bare_note(&name));
            }
            return Ok(done.sawn);
        }
    }
    Err(Message::new(
        "its joints at the ends cannot be given to the pieces; delete them first and make them anew afterwards",
        "die Verbindungen an seinen Enden lassen sich nicht auf die Stücke verteilen; lösche sie vorher und setze sie danach neu",
    ))
}

/// How much the timber lacks at its start and at its end of what the whole one had there.
fn lacking(model: &Model, piece: &Half, blank: &Blank, whole: &Part) -> (f64, f64) {
    let (Kind::Beam { length, .. }, Ok(part)) = (&blank.element.kind, model.part(piece.id)) else {
        return (0.0, 0.0);
    };
    let planes = whole.cuts.iter().filter_map(|cut| match &cut.cut {
        Cut::Trim(plane) => Some(plane),
        Cut::Remove(_) => None,
    });
    let mut wood = piece.wood.clone();
    for plane in planes {
        wood = wood.and_then(|wood| wood.behind(plane));
    }
    let Some((low, high)) = wood.as_ref().map(bounds) else {
        return (0.0, 0.0);
    };
    let start = blank.from.x - part.extension.0;
    let end = blank.from.x + length + part.extension.1;
    ((start - low.x).max(0.0), (high.x - end).max(0.0))
}

/// Joints that cannot be shared, told once the lengths are right.
struct Divided {
    sawn: Sawn,
    refusal: Option<Message>,
}

impl std::ops::Deref for Divided {
    type Target = Sawn;

    fn deref(&self) -> &Sawn {
        &self.sawn
    }
}

impl Whole<'_> {
    /// The model with the pieces in the place of the element, and every joint where it belongs.
    fn divided(
        &self,
        blanks: &[Blank],
        part: &Part,
        left: Left,
    ) -> Result<(Divided, Halves), Message> {
        let wrong = |error: ModelError| said(&error);
        let mut model = self.before.clone();
        let mut pieces = Vec::new();
        for blank in blanks {
            let id = if pieces.is_empty() {
                let element = blank.element.clone();
                model.replace_element(self.id, element).map_err(wrong)?;
                self.id
            } else {
                model.add_element(blank.element.clone()).map_err(wrong)?
            };
            pieces.push(Half {
                id,
                wood: Some(blank.wood.clone()),
                from: blank.from,
            });
        }
        let halves = Halves {
            pieces,
            part: Some(part.clone()),
            // A single piece has the number of the whole element.
            left: match left {
                Left::Both => Left::Both,
                Left::Only { .. } => Left::Only { second: false },
            },
            across: None,
        };
        let mut notes = Vec::new();
        let mut refusal = None;
        let mut receipts = crate::commands::Receipts::default();
        for joint in joints_at_one_place(self.before) {
            if !joint.elements().contains(&self.id) {
                continue;
            }
            match self.placed(&model, joint, &halves, &mut receipts) {
                Ok((next, own)) => {
                    model = next;
                    notes.extend(own);
                }
                Err(why) => {
                    refusal.get_or_insert(why);
                }
            }
        }
        for (blank, piece) in blanks.iter().zip(&halves.pieces) {
            let Some(plane) = &blank.plane else {
                continue;
            };
            let point = plane.origin() - blank.from;
            let cut = PlaneCut {
                element: piece.id,
                point,
                normal: plane.normal(),
                keep: point - plane.normal(),
            };
            let cut = JointParams::PlaneCut(cut);
            model.add_joint(cut).map_err(wrong)?;
        }
        let ids = halves.pieces.iter().map(|piece| piece.id).collect();
        let sawn = Sawn {
            model,
            pieces: ids,
            notes,
            receipts,
        };
        Ok((Divided { sawn, refusal }, halves))
    }

    /// Gives a joint to the pieces that it takes wood from.
    fn placed(
        &self,
        model: &Model,
        joint: &Joint,
        halves: &Halves,
        receipts: &mut crate::commands::Receipts,
    ) -> Result<(Model, Vec<Message>), Message> {
        let hit = halves.hit(joint.id);
        let is_lost = !hit.contains(&true) && self.takes(joint.id, self.id);
        let mut model = model.clone();
        let wrong = |error: ModelError| said(&error);
        match &joint.params {
            // This loose cheek is on the peg, not under the mortise.
            // A second rip divides that piece again; it does not move
            // the tenon to it or put another joint on the strip.
            JointParams::Tenon(t)
                if !is_lost
                    && !hit.contains(&true)
                    && joint
                        .pieces
                        .iter()
                        .any(|p| p.of == t.host && p.id == self.id) =>
            {
                if let [first, second] = halves.pieces.as_slice() {
                    let divided = joint.split([first.id, second.id], [true, true], false);
                    model.rename_joint(divided).map_err(wrong)?;
                }
                Ok((model, Vec::new()))
            }
            JointParams::Drilling(_) | JointParams::Notch(_) => {
                let mut joint = joint.clone();
                if is_lost {
                    // It was in what the saw takes.
                    let rest = match &mut joint.params {
                        JointParams::Drilling(bore) => &mut bore.elements,
                        JointParams::Notch(notch) => &mut notch.hosts,
                        _ => return Ok((model, Vec::new())),
                    };
                    rest.retain(|id| *id != self.id);
                    let is_empty = rest.is_empty();
                    if is_empty {
                        model.remove_joint(joint.id).map_err(wrong)?;
                    } else {
                        let next = joint.params.clone();
                        model.replace_joint(joint.id, next).map_err(wrong)?;
                    }
                    let notes = vec![gone_note(joint.id)];
                    if is_empty {
                        receipts.named(&notes, [joint.id]);
                    }
                    return Ok((model, notes));
                }
                let notes = share_list(self.before, &mut model, &joint, &[halves]);
                let mut notes = notes.map_err(wrong)?;
                let has = model.joint(joint.id).map(Joint::elements);
                let has = has.unwrap_or_default();
                let is_bore = matches!(joint.params, JointParams::Drilling(_));
                if is_bore && !halves.pieces.iter().any(|piece| has.contains(&piece.id)) {
                    return Err(bore_in_cut(joint.id));
                }
                let mut others = others(&joint, self.id).into_iter();
                // The tools are the pieces now, and the saw took something between them.
                let is_same = others.all(|other| self.is_same_at(&model, joint.id, other));
                if !is_same || matches!(halves.left, Left::Only { .. }) {
                    notes.extend(self.kept(&mut model, joint.id, &[joint.id], &[], halves)?);
                }
                Ok((model, notes))
            }
            JointParams::PlaneCut(_) | JointParams::Recess(_) => {
                if is_lost {
                    model.remove_joint(joint.id).map_err(wrong)?;
                    let note = match joint.params {
                        JointParams::PlaneCut(_) => needless_note(joint.id),
                        _ => gone_note(joint.id),
                    };
                    receipts.named(std::slice::from_ref(&note), [joint.id]);
                    return Ok((model, vec![note]));
                }
                let mut notes = Vec::new();
                let pieces = halves.pieces.iter().zip(&hit);
                let mut at: Vec<&Half> = pieces.filter(|(_, h)| **h).map(|(p, _)| p).collect();
                if at.is_empty() {
                    at.extend(halves.pieces.first());
                }
                for (count, piece) in at.into_iter().enumerate() {
                    let own = own_joint(joint, self.id, piece);
                    if count == 0 {
                        model.rename_joint(own).map_err(wrong)?;
                        notes.extend(halves.placed(&model, joint.id, &[piece.id]));
                    } else {
                        let own = model.add_joint(own.params).map_err(wrong)?;
                        let switched = model.set_joint_enabled(own, joint.enabled);
                        switched.map_err(wrong)?;
                        notes.push(twin_note(joint.id, &model.called(piece.id), own));
                    }
                }
                Ok((model, notes))
            }
            _ => self.connected(model, joint, halves, &hit, receipts),
        }
    }

    /// The same for a joint between two timbers or at an end: it stays one at the pieces where it is what it was.
    fn connected(
        &self,
        mut model: Model,
        joint: &Joint,
        halves: &Halves,
        hit: &[bool],
        receipts: &mut crate::commands::Receipts,
    ) -> Result<(Model, Vec<Message>), Message> {
        let pieces = || halves.pieces.iter().zip(hit);
        let at: Vec<&Half> = pieces().filter(|(_, h)| **h).map(|(p, _)| p).collect();
        let beside = pieces().filter(|(_, h)| !**h).map(|(p, _)| p);
        let single = at.iter().copied().chain(beside).map(|piece| vec![piece]);
        // A joint with further pieces of a timber that was cut across names them all; there is no second one.
        let all = (at.len() > 1 && joint.pieces.is_empty()).then(|| at.clone());
        let mut ways = all.into_iter().chain(single);
        let found = ways.find_map(|way| {
            let made = self.tried(&model, joint, &way)?;
            // A piece that lies away from the joint would grow all the way to it.
            let is_there = |piece: &&Half| at.iter().any(|at| at.id == piece.id);
            let grows = way.iter().filter(|piece| !is_there(piece)).any(|piece| {
                let part = made.0.part(piece.id).ok();
                part.zip(halves.part.as_ref()).is_none_or(|(part, whole)| {
                    let (now, was) = (part.extension, whole.extension);
                    now.0 > was.0 + SAME || now.1 > was.1 + SAME
                })
            });
            (!grows).then_some((made, way))
        });
        let mut notes = Vec::new();
        let mut made = vec![joint.id];
        let mut has: Vec<ElementId> = Vec::new();
        if let Some(((next, ids), way)) = found {
            model = next;
            has.extend(way.iter().map(|piece| piece.id));
            let first = has.first().copied();
            notes.extend(halves.placed(&model, joint.id, first.as_slice()));
            for (piece, own) in way.iter().zip(&ids).skip(1) {
                notes.push(second_note(joint.id, &model.called(piece.id), *own));
            }
            // The mortise may lie in just one piece, but its peg still
            // passes through the loose cheek. Record that piece while the
            // saw proves its origin; touching faces alone prove nothing.
            if let JointParams::Tenon(t) = &joint.params
                && t.host == self.id
                && let [home] = has.as_slice()
                && let [a, b] = halves.pieces.as_slice()
                && self
                    .before
                    .fasteners()
                    .iter()
                    .any(|g| g.shafts.iter().any(|s| s.tenon == Some(joint.id)))
                && let Some(own) = model.joint(joint.id)
            {
                let other = if a.id == *home { b.id } else { a.id };
                let with_cheek = own.split([*home, other], [true, true], false);
                model
                    .rename_joint(with_cheek)
                    .map_err(|error| said(&error))?;
            }
            made = ids;
        } else if joint.enabled {
            model.remove_joint(joint.id).map_err(|error| said(&error))?;
            notes.push(Message::new(
                format!(
                    "Joint {} was taken apart: it fits none of the pieces as it was. What it took stays taken",
                    joint.id
                ),
                format!(
                    "Verbindung {} ist aufgelöst: Sie passt an keines der Stücke mehr so wie vorher. Was sie weggenommen hat, bleibt weg",
                    joint.id
                ),
            ));
            receipts.named(&notes, [joint.id]);
        } else if let Some(piece) = at.first().copied().or(halves.pieces.first()) {
            let own = own_joint(joint, self.id, piece);
            model.rename_joint(own).map_err(|error| said(&error))?;
            notes.extend(halves.placed(&model, joint.id, &[piece.id]));
            return Ok((model, notes));
        }
        notes.extend(self.kept(&mut model, joint.id, &made, &has, halves)?);
        Ok((model, notes))
    }

    /// The model before the cut, with this joint switched on.
    fn with(&self, joint: JointId) -> Cow<'_, Model> {
        let mut was = Cow::Borrowed(self.before);
        if self.before.joint(joint).is_some_and(|joint| !joint.enabled) {
            // It is there, so this does not fail.
            let _ = was.to_mut().set_joint_enabled(joint, true);
        }
        was
    }

    /// Whether another timber of a joint loses to it what it lost before.
    fn is_same_at(&self, model: &Model, joint: JointId, other: ElementId) -> bool {
        let (Ok(part), Ok(old)) = (model.part(other), self.before.part(other)) else {
            return true;
        };
        let was: Vec<Cut> = cuts_of(&old, joint).collect();
        let now: Vec<Cut> = cuts_of(&part, joint).collect();
        let is_exact = |cut: &Cut| match cut {
            Cut::Trim(_) => true,
            Cut::Remove(shape) => sides(shape).1,
        };
        if was == now {
            return true;
        }
        if was.iter().chain(&now).all(is_exact) {
            let wood = longest(self.before, other, &old);
            return wood.is_none_or(|wood| same_cuts(&was, &now, &wood));
        }
        // Of a tool with an inward corner only the solid tells.
        let volume = |part: &Part| {
            let made = catch_unwind(AssertUnwindSafe(|| self.geometry.evaluate(part)));
            made.ok()?.ok().map(|made| made.volume)
        };
        let volumes = volume(&old).zip(volume(&part));
        volumes.is_some_and(|(was, now)| (was - now).abs() <= NOTHING)
    }

    /// Whether a joint takes wood from this element.
    fn takes(&self, joint: JointId, id: ElementId) -> bool {
        self.cuts(joint, id).iter().any(|(_, is_hit)| *is_hit)
    }

    /// What a joint took from an element, and whether there was wood.
    fn cuts(&self, joint: JointId, id: ElementId) -> Vec<(Cut, bool)> {
        let was = self.with(joint);
        let Ok(part) = was.part(id) else {
            return Vec::new();
        };
        let wood = longest(&was, id, &part);
        let is_hit = |cut: &Cut| wood.as_ref().is_some_and(|wood| taken(cut, wood).is_some());
        let cuts = cuts_of(&part, joint);
        cuts.map(|cut| {
            let is_hit = is_hit(&cut);
            (cut, is_hit)
        })
        .collect()
    }

    /// The model with the joint at these pieces, if they and the other timbers lose what they lost before.
    fn tried(&self, model: &Model, joint: &Joint, way: &[&Half]) -> Option<(Model, Vec<JointId>)> {
        let mut model = model.clone();
        let mut made = Vec::new();
        for piece in way {
            let own = own_joint(joint, self.id, piece);
            if made.is_empty() {
                model.rename_joint(own).ok()?;
                model.set_joint_enabled(joint.id, true).ok()?;
                made.push(joint.id);
            } else {
                made.push(model.add_joint(own.params).ok()?);
            }
        }
        let was_on = self.with(joint.id);
        let known = was_on.issues();
        let known = |kind: &IssueKind| {
            let mut known = known.iter();
            known.any(|issue| issue.joint == joint.id && issue.kind == *kind)
        };
        let is_sound = |part: &Part| {
            let mut own = part.issues.iter().filter(|i| made.contains(&i.joint));
            own.all(|issue| issue.kind.is_advice() || known(&issue.kind))
        };
        let was = |id| -> Vec<Cut> {
            let cuts = self.cuts(joint.id, id).into_iter();
            cuts.map(|(cut, _)| cut).collect()
        };
        for (piece, own) in way.iter().zip(&made) {
            let part = model.part(piece.id).ok()?;
            let now = cuts_of(&part, *own);
            let now: Option<Vec<Cut>> = now.map(|cut| taking::moved(&cut, piece.from)).collect();
            let is_same = same_cuts(&was(self.id), &now?, piece.wood.as_ref()?);
            if !is_sound(&part) || !is_same {
                return None;
            }
        }
        for other in others(joint, self.id) {
            let part = model.part(other).ok()?;
            let old = was_on.part(other).ok()?;
            let now: Vec<Cut> = made.iter().flat_map(|own| cuts_of(&part, *own)).collect();
            let wood = longest(&was_on, other, &old)?;
            let is_same = is_as_long(&old, &part) && same_cuts(&was(other), &now, &wood);
            if !is_sound(&part) || !is_same {
                return None;
            }
        }
        for own in &made {
            model.set_joint_enabled(*own, joint.enabled).ok()?;
        }
        Some((model, made))
    }

    /// What a joint took and its successors `made` no longer take becomes a cut of its own: of the pieces that do not
    /// have the joint, and of the other timbers.
    fn kept(
        &self,
        model: &mut Model,
        joint: JointId,
        made: &[JointId],
        has: &[ElementId],
        halves: &Halves,
    ) -> Result<Vec<Message>, Message> {
        let Some(old) = self.before.joint(joint).filter(|joint| joint.enabled) else {
            return Ok(Vec::new());
        };
        let mut lost: Vec<(ElementId, DVec3, Vec<Cut>)> = Vec::new();
        let is_list = matches!(old.params, JointParams::Drilling(_) | JointParams::Notch(_));
        for piece in halves.pieces.iter().filter(|_| !is_list) {
            if !has.contains(&piece.id) {
                let cuts = halves.cuts(joint, piece).into_iter().cloned().collect();
                lost.push((piece.id, piece.from, cuts));
            }
        }
        for other in others(old, self.id) {
            let (Ok(part), Ok(was)) = (model.part(other), self.before.part(other)) else {
                continue;
            };
            if !is_as_long(&was, &part) {
                return Err(cannot_share(joint));
            }
            let now: Vec<Cut> = made.iter().flat_map(|own| cuts_of(&part, *own)).collect();
            let cuts = self.cuts(joint, other).into_iter();
            let cuts = cuts.filter(|(cut, is_hit)| *is_hit && !now.contains(cut));
            lost.push((other, DVec3::ZERO, cuts.map(|(cut, _)| cut).collect()));
        }
        let mut notes = Vec::new();
        for (id, from, cuts) in lost {
            let mut own = Vec::new();
            for cut in &cuts {
                let params = taking::own_cut(cut, id);
                let mut params = params.ok_or_else(|| cannot_share(joint))?;
                taking::shift(&mut params, -from);
                own.push(model.add_joint(params).map_err(|error| said(&error))?);
            }
            if !own.is_empty() {
                notes.push(kept_note(&model.called(id), &own));
            }
        }
        Ok(notes)
    }

    /// Whether every piece can be made: cuts that went into the whole timber may go right through a thinner one, one of
    /// them or several together.
    fn checked(&self, done: &Divided, halves: &Halves) -> Result<(), Message> {
        if let Some(why) = &done.refusal {
            return Err(why.clone());
        }
        let known = self.before.issues();
        let apart = || {
            Message::new(
                "one of the pieces would fall apart, as its notches and joints leave no wood there. Cut it across there first",
                "eines der Stücke fiele auseinander, weil seine Aussparungen und Verbindungen dort kein Holz stehen lassen. Schneide es dort zuerst quer durch",
            )
        };
        let old = self.before.part(self.id).map_err(|error| said(&error))?;
        for piece in &halves.pieces {
            let part = done.model.part(piece.id).map_err(|error| said(&error))?;
            let bodies = taking::bodies(self.geometry, &part);
            if bodies > 1 && bodies > taking::bodies(self.geometry, &old) {
                return Err(apart());
            }
            for issue in &part.issues {
                let is_known = known
                    .iter()
                    .any(|old| old.joint == issue.joint && old.kind == issue.kind);
                let is_cut = done.model.joint(issue.joint).is_some_and(|joint| {
                    !matches!(
                        joint.params,
                        JointParams::Fastener(_)
                            | JointParams::Hanger(_)
                            | JointParams::Bracket(_)
                            | JointParams::Drilling(_)
                            | JointParams::Notch(_)
                    )
                });
                if is_known || !is_cut || issue.kind.is_advice() {
                    continue;
                }
                if issue.kind == IssueKind::RecessCutsThrough {
                    return Err(apart());
                }
                let why = Message::from(&issue.kind);
                return Err(Message::new(
                    format!(
                        "one of its cuts no longer fits a piece ({}). Delete it first and make it anew afterwards",
                        why.en
                    ),
                    format!(
                        "einer seiner Schnitte passt an ein Stück nicht mehr ({}). Lösche ihn vorher und setze ihn danach neu",
                        why.de.trim_end_matches('.')
                    ),
                ));
            }
        }
        Ok(())
    }
}

/// The joint as it is at one of the pieces.
fn own_joint(joint: &Joint, whole: ElementId, piece: &Half) -> Joint {
    let mut own = joint.remapped(&|id| if id == whole { piece.id } else { id });
    taking::shift(&mut own.params, -piece.from);
    own
}

fn others(joint: &Joint, whole: ElementId) -> Vec<ElementId> {
    let mut others = joint.elements();
    others.retain(|id| *id != whole);
    others
}

/// The wood of an element with what joints made it longer by.
pub(crate) fn longest(model: &Model, id: ElementId, part: &Part) -> Option<Convex> {
    let element = model.element(id)?;
    match &element.kind {
        Kind::Beam { length, .. } => {
            let (before, beyond) = part.extension;
            taking::wood_between(element, -before, length + beyond)
        }
        Kind::Panel { .. } | Kind::Body(_) => taking::wood(element),
    }
}

fn is_as_long(a: &Part, b: &Part) -> bool {
    let (a, b) = (a.extension, b.extension);
    (a.0 - b.0).abs() < SAME && (a.1 - b.1).abs() < SAME
}

/// Whether these cuts take the same from this wood, also if what was one is now several side by side.
pub(crate) fn same_cuts(was: &[Cut], now: &[Cut], wood: &Convex) -> bool {
    let (more, less) = taking::compared(was, now, wood);
    if more > 0.0 || less <= 0.0 {
        return more <= 0.0;
    }
    let gone: Vec<Convex> = now.iter().filter_map(|cut| taken(cut, wood)).collect();
    let mut all: f64 = gone.iter().map(Convex::volume).sum();
    for (at, gone) in gone.iter().enumerate() {
        let later = now.iter().filter(|cut| taken(cut, wood).is_some());
        let shared = later.skip(at + 1).map(|cut| taking::volume(cut, gone));
        all -= shared.sum::<f64>();
    }
    let old: f64 = was.iter().map(|cut| taking::volume(cut, wood)).sum();
    all > old - NOTHING
}

/// The pieces would keep two grooves of a bore, and nothing that makes grooves of a round tool.
fn bore_in_cut(joint: JointId) -> Message {
    Message::new(
        format!(
            "the bore {joint} runs along in the cut, and neither piece could keep its part of it. Move the cut or the bore, or delete the bore first"
        ),
        format!(
            "die Bohrung {joint} verläuft genau im Schnitt, und keines der Stücke könnte seinen Teil davon behalten. Verschiebe den Schnitt oder die Bohrung, oder lösche sie vorher"
        ),
    )
}

pub(crate) fn cannot_share(joint: JointId) -> Message {
    Message::new(
        format!(
            "joint {joint} cannot be shared between the pieces. Delete it first and make it anew afterwards"
        ),
        format!(
            "Verbindung {joint} lässt sich nicht auf die Stücke verteilen. Lösche sie vorher und setze sie danach neu"
        ),
    )
}

/// A plane cut that is a side of the smaller blanks now, or that lay in what the saw takes.
fn needless_note(joint: JointId) -> Message {
    Message::new(
        format!(
            "Joint {joint} was removed: the pieces end there already, it has nothing to cut off any more"
        ),
        format!(
            "Verbindung {joint} ist entfallen: Die Stücke hören dort schon auf, sie hat nichts mehr abzuschneiden"
        ),
    )
}

/// A piece that has a joint like the one of the first piece.
fn second_note(joint: JointId, piece: &str, own: JointId) -> Message {
    Message::new(
        format!("{piece} has the same connection as a joint of its own: {own} beside {joint}"),
        format!("{piece} hat denselben Anschluss als eigene Verbindung: {own} neben {joint}"),
    )
}
