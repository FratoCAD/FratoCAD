//! Rebates ("Stufenfalz") between panels that lie side by side in one plane: both grow over the seam by half of the
//! overlap, and each of them loses one half of its thickness there.

use std::collections::BTreeMap;

use frato_command::{
    CommandError, CommandGroup, CommandSpec, Fallback, Language, Message, Outcome, ParamKind,
    plural,
};
use frato_drawing::{MadeBy, OutlineEdge};
use frato_geom::{DVec2, DVec3, Frame, Region};
use frato_timber::{ElementId, Joint, JointParams, Kind, Model, Recess, RecessSide};
use serde_json::json;

use crate::braces::mm;
use crate::commands::{geometry_error, model_error, refused, verified};
use crate::modules::Module;
use crate::params::{Args, bad, need};
use crate::seams::{
    Blocker, Lane, Seam, TOLERANCE, WIDEST_GAP, blocked, first_of, in_the_way, left_alone,
    seams_among,
};
use crate::session::Session;
use crate::specs::{ELEMENTS, p, spec, t};

pub(crate) static MODULE: Module = Module {
    specs: SPECS,
    run: |session, id, args| match id {
        "joint.rebate" => session.joint_rebate(args),
        _ => Err(CommandError::Unknown(id.to_owned())),
    },
    available: |session, _, _| session.need_elements(),
};

/// So far beyond the other panel's rebate a cut goes on.
const BEYOND: f64 = 1.0;

static SPECS: &[CommandSpec] = &[spec(
    "joint.rebate",
    t("rebate", "stufenfalz"),
    t("Rebates between panels", "Stufenfalz zwischen Platten"),
    t(
        "Cuts rebates along the seams between panels that lie side by side in one plane. Both panels grow over the seam, so that they overlap there, each with a part of its thickness. The panel chosen first lies on top.",
        "Schneidet Stufenfalze an den Fugen zwischen Platten, die in einer Ebene nebeneinander liegen. Beide Platten wachsen über die Fuge, so dass sie sich dort überdecken, jede mit einem Teil ihrer Dicke. Die zuerst gewählte Platte liegt oben.",
    ),
    CommandGroup::Joint,
    None,
    &[
        ELEMENTS,
        p(
            "width",
            "Width of the overlap",
            "Breite der Überdeckung",
            ParamKind::Length,
            Fallback::Number(50.0),
        ),
        p(
            "depth",
            "Thickness of the upper part (default: half)",
            "Dicke des oberen Teils (Vorgabe: die Hälfte)",
            ParamKind::Length,
            Fallback::Optional,
        ),
        p(
            "clearance",
            "Gap in front of both edges",
            "Fuge vor beiden Kanten",
            ParamKind::Length,
            Fallback::Number(0.0),
        ),
        p(
            "base",
            "Gap between the upper and the lower part",
            "Fuge zwischen dem oberen und dem unteren Teil",
            ParamKind::Length,
            Fallback::Number(0.0),
        ),
        p(
            "shift",
            "Shift from the old seam, towards the lower panel",
            "Versatz gegen die alte Fuge, zur unteren Platte hin",
            ParamKind::Length,
            Fallback::Number(0.0),
        ),
        p(
            "swap",
            "The panel chosen first lies below",
            "Die zuerst gewählte Platte liegt unten",
            ParamKind::Flag,
            Fallback::Flag(false),
        ),
    ],
)];

#[derive(Clone, Copy)]
struct Options {
    width: f64,
    depth: Option<f64>,
    clearance: f64,
    base: f64,
    shift: f64,
    is_swapped: bool,
}

/// One rebate. The lane has the first panel at its low side across; its levels are those that both panels have in common.
#[derive(Clone, Copy)]
struct Rebate {
    panels: [ElementId; 2],
    lane: Lane,
    half_gap: f64,
    /// To which edge the panel at the low side grows, and to which the other one.
    reach: (f64, f64),
    /// The end of the upper part and that of the lower one, from the first panel's lower side in its own frame.
    steps: (f64, f64),
    /// Whether the panel at the low side has its rebate at the upper levels of the lane.
    is_high: bool,
}

/// A piece of the edge of a panel that moves outwards.
#[derive(Clone, Copy)]
struct Growth {
    /// In the plane of the panel: the piece of the edge and the way out.
    from: DVec2,
    to: DVec2,
    out: DVec2,
    by: f64,
}

impl Options {
    fn of(args: &Args) -> Result<Self, CommandError> {
        let options = Self {
            width: need(args.number("width"), "width")?,
            depth: args.number("depth"),
            clearance: need(args.number("clearance"), "clearance")?,
            base: need(args.number("base"), "base")?,
            shift: need(args.number("shift"), "shift")?,
            is_swapped: args.flag("swap").unwrap_or(false),
        };
        if options.shift.abs() > options.width / 2.0 {
            return Err(bad(
                "shift",
                "must be at most half of the width, so that the old seam stays within the overlap",
                "Der Versatz darf höchstens die halbe Breite sein, damit die alte Fuge in der Überdeckung bleibt",
            ));
        }
        Ok(options)
    }

    fn rebate(&self, model: &Model, seam: &Seam) -> Result<Rebate, Message> {
        let thickness = seam.high - seam.low;
        let depth = self.depth.unwrap_or((thickness - self.base) / 2.0);
        if depth < TOLERANCE || depth + self.base > thickness - TOLERANCE {
            return Err(Message::new(
                format!(
                    "of the {thickness:.1} mm of thickness in common nothing would be left for one of them"
                ),
                format!(
                    "von den {thickness:.1} mm gemeinsamer Dicke bliebe für eine von beiden nichts übrig"
                ),
            ));
        }
        if self.width / 2.0 + self.shift.abs() + self.clearance > seam.room - TOLERANCE {
            return Err(Message::new(
                "the rebate would go right through one of the panels",
                "der Falz ginge ganz durch eine der Platten",
            ));
        }
        let gone = || Message::new("the panel is not there", "die Platte gibt es nicht");
        let [first, _] = seam.panels;
        let plane = model.element(first).ok_or_else(gone)?.frame;
        let along = plane.vector_to_world(seam.along.extend(0.0));
        // Across the lane is from the first panel to the second one, as its outline goes counter-clockwise.
        let across = plane.vector_to_world((-seam.along.perp()).extend(0.0));
        let origin = plane.point_to_world(seam.from.extend(0.0));
        let frame = Frame::new(origin, along, across).map_err(|_| gone())?;
        // The lane has its levels the other way round, as its axes are those of the panel mirrored.
        let is_turned = plane.z().z < -TOLERANCE;
        let is_first_above = !self.is_swapped;
        // The panel on top grows further with the shift.
        let shift = if is_first_above {
            self.shift
        } else {
            -self.shift
        };
        let reach = (self.width / 2.0 + shift, shift - self.width / 2.0);
        let step = if is_turned {
            (seam.low + depth, seam.low + depth + self.base)
        } else {
            (seam.high - depth, seam.high - depth - self.base)
        };
        Ok(Rebate {
            panels: seam.panels,
            lane: Lane {
                frame,
                from: 0.0,
                to: seam.length,
                across: (reach.1, reach.0),
                levels: (-seam.high, -seam.low),
            },
            half_gap: seam.half_gap,
            reach,
            // The one on top ends at the first step, the lower one at the second.
            steps: if is_first_above {
                step
            } else {
                (step.1, step.0)
            },
            is_high: is_first_above != is_turned,
        })
    }
}

impl Rebate {
    /// For both panels: whether it is the first one, its edge now, and to where it grows.
    fn sides(&self) -> [(ElementId, bool, f64, f64); 2] {
        let [first, second] = self.panels;
        [
            (first, true, -self.half_gap, self.reach.0),
            (second, false, self.half_gap, self.reach.1),
        ]
    }

    /// By how much the edge of a panel moves outwards, in the plane of that panel.
    fn growth(&self, panel: &Frame, is_first: bool, edge: f64, reach: f64) -> Growth {
        let frame = &self.lane.frame;
        let place = |x: f64| {
            let at = frame.point_to_world(DVec3::new(x, edge, 0.0));
            panel.point_to_local(at).truncate()
        };
        let out = if is_first { DVec3::Y } else { DVec3::NEG_Y };
        Growth {
            from: place(self.lane.from),
            to: place(self.lane.to),
            out: panel.vector_to_local(frame.vector_to_world(out)).truncate(),
            by: (reach - edge).abs(),
        }
    }

    /// What helps against the tongues that lie where it is to go: those of the same seam have to go, and those of the seams
    /// that end at it have to end before its overlap.
    fn way_out(&self, there: &[Blocker], clearance: f64) -> Message {
        if there.iter().any(|own| own.is_along) {
            return Message::new(
                "Delete the tongue in this seam first",
                "Lösche vorher die Feder in dieser Fuge",
            );
        }
        let wide = self.reach.0.abs().max(self.reach.1.abs());
        let inset = wide + clearance - self.half_gap;
        Message::new(
            format!(
                "Delete these tongues and make them again with an `inset` of at least {} mm",
                mm(inset, Language::English)
            ),
            format!(
                "Lösche diese Federn und lege sie mit einem „inset“ von mindestens {} mm neu ein",
                mm(inset, Language::German)
            ),
        )
    }

    /// What a panel loses: the levels of the other one, as far as that reaches.
    fn cut(&self, id: ElementId, panel: &Frame, is_first: bool, clearance: f64) -> Recess {
        let frame = &self.lane.frame;
        let (out, ground, own, others) = if is_first {
            (1.0, self.steps.0, self.reach.0, self.reach.1)
        } else {
            (-1.0, self.steps.1, self.reach.1, self.reach.0)
        };
        // A panel that keeps the high levels loses the low ones.
        let down = if self.is_high == is_first { -1.0 } else { 1.0 };
        let across = DVec3::Y * out;
        let sides = [
            // The levels of the lane count the other way round.
            (DVec3::new(0.0, 0.0, -ground), DVec3::Z * -down),
            (DVec3::Y * (others - out * clearance), across),
            (DVec3::Y * (own + out * BEYOND), -across),
            (DVec3::X * (self.lane.from - clearance), DVec3::X),
            (DVec3::X * (self.lane.to + clearance), DVec3::NEG_X),
        ];
        let sides = sides.map(|(point, away)| RecessSide {
            point: panel.point_to_local(frame.point_to_world(point)),
            away: panel.vector_to_local(frame.vector_to_world(away)),
        });
        Recess {
            element: id,
            sides: sides.to_vec(),
            counted: None,
        }
    }
}

/// An outline, counter-clockwise, after pieces of its edges moved outwards.
fn grown(outline: &[DVec2], growths: &[Growth]) -> Result<Vec<DVec2>, CommandError> {
    let mut corners = Vec::new();
    for (from, to) in outline.iter().zip(outline.iter().cycle().skip(1)) {
        corners.push(*from);
        let length = from.distance(*to);
        let Some(along) = (*to - *from).try_normalize() else {
            continue;
        };
        let out = -along.perp();
        let mut pieces: Vec<(f64, f64, f64)> = growths
            .iter()
            .filter(|growth| {
                let middle = (growth.from + growth.to) / 2.0 - *from;
                let is_on = out.dot(middle).abs() < TOLERANCE;
                is_on && (0.0..=length).contains(&along.dot(middle)) && out.dot(growth.out) > 0.5
            })
            .map(|growth| {
                let (a, b) = (along.dot(growth.from - *from), along.dot(growth.to - *from));
                (a.min(b).max(0.0), a.max(b).min(length), growth.by)
            })
            .collect();
        pieces.sort_by(|a, b| a.0.total_cmp(&b.0));
        // One piece over the seam between two panels on the other side.
        let mut joined: Vec<(f64, f64, f64)> = Vec::new();
        for piece in pieces {
            match joined.last_mut() {
                Some(last)
                    if piece.0 - last.1 <= WIDEST_GAP && (piece.2 - last.2).abs() < TOLERANCE =>
                {
                    last.1 = last.1.max(piece.1);
                }
                // Returning to the old edge between two different reaches doubles back
                // along the same line. Roundoff can hide this crossing from the profile check.
                Some(last) if piece.0 - last.1 < TOLERANCE => {
                    return Err(refused(
                        "The rebates meeting on one edge have different shifts. Use the same panel first for both seams or leave out the shift.",
                        "Die Falze an einer Kante sind unterschiedlich versetzt. Bei beiden Fugen dieselbe Platte zuerst wählen oder den Versatz weglassen.",
                    ));
                }
                _ => joined.push(piece),
            }
        }
        for (a, b, by) in joined {
            let places = [(a, 0.0), (a, by), (b, by), (b, 0.0)];
            corners.extend(places.map(|(x, y)| *from + along * x + out * y));
        }
    }
    // The outline is cyclic: a growth on the last edge can end at the very first corner,
    // a few ulps away after projection through the world frame.
    let same = |a: &DVec2, b: &DVec2| a.distance(*b) < TOLERANCE / 10.0;
    corners.dedup_by(|a, b| same(a, b));
    if let (Some(first), Some(last)) = (corners.first(), corners.last())
        && same(first, last)
    {
        corners.pop();
    }
    // Corners on a straight line are none.
    let before = corners.iter().cycle().skip(corners.len().saturating_sub(1));
    let after = corners.iter().cycle().skip(1);
    let is_corner = |((before, at), after): &((&DVec2, &DVec2), &DVec2)| {
        let (come, go) = (
            (**at - **before).normalize_or_zero(),
            (**after - **at).normalize_or_zero(),
        );
        come.perp_dot(go).abs() > 1e-9 || come.dot(go) < 0.0
    };
    let kept = before.zip(&corners).zip(after).filter(is_corner);
    let mut kept: Vec<DVec2> = kept.map(|((_, at), _)| *at).collect();
    // The first edge stays the first one, also when the growth of the last one has taken its corner away: it begins at the
    // end of that growth now.
    if let ([from, to, ..], Some(old), Some(new)) = (outline, corners.first(), kept.first())
        && old != new
        && (*to - *from)
            .normalize_or_zero()
            .dot((*new - *old).normalize_or_zero())
            > 0.5
    {
        kept.rotate_right(1);
    }
    Ok(kept)
}

/// The cut of a recess in a panel, seen square on it.
struct Pocket {
    joint: u64,
    /// A point on each side that stands square on the panel, and the way into the cut.
    sides: Vec<(DVec2, DVec2)>,
}

impl Pocket {
    /// Those of a panel.
    fn all(model: &Model, id: ElementId) -> Vec<Self> {
        let of = |joint: &Joint| match &joint.params {
            JointParams::Recess(recess) if recess.element == id => {
                let sides = recess.sides.iter().filter(|side| side.away.z.abs() < 0.5);
                let sides = sides.map(|side| (side.point.truncate(), side.away.truncate()));
                Some(Self {
                    joint: joint.id.0,
                    sides: sides.collect(),
                })
            }
            _ => None,
        };
        model.joints().filter_map(of).collect()
    }

    /// Whether a line lies in it. If only `partly`, no side has all of it outside.
    fn holds(&self, from: DVec2, to: DVec2, partly: bool) -> bool {
        self.sides.iter().all(|(point, away)| {
            let [a, b] = [from, to].map(|at| away.dot(at - *point) > -TOLERANCE);
            (a && b) || (partly && (a || b))
        })
    }

    /// Whether it goes on by [`BEYOND`] in front of an edge, as a rebate does before the edge that it moved.
    fn is_beyond(&self, from: DVec2, to: DVec2) -> bool {
        let out = -(to - from).normalize_or_zero().perp();
        let is_end = |(point, away): &(DVec2, DVec2)| {
            away.dot(out) < -1.0 + 1e-9 && (out.dot(*point - from) - BEYOND).abs() < TOLERANCE
        };
        self.sides.iter().any(is_end) && self.holds(from, to, true)
    }
}

/// Where the edges of a panel come from, if a rebate has changed its outline. The model has only the outline as it is now.
/// An edge that a rebate moved outwards lies [`BEYOND`] within the end of its cut, and those that lead out to it lie within the cut.
/// What is left of the drawn edge beside it keeps the number of that.
pub(crate) fn outline_edges(model: &Model, id: ElementId) -> Vec<OutlineEdge> {
    let Some(Kind::Panel { outline, .. }) = model.element(id).map(|panel| &panel.kind) else {
        return Vec::new();
    };
    let pockets = Pocket::all(model, id);
    if pockets.is_empty() {
        return Vec::new();
    }
    let made = |joint: u64, role: u32| {
        OutlineEdge::Made(MadeBy {
            joint,
            partner: None,
            role,
        })
    };
    let corners = outline.outer();
    let edges = corners.iter().zip(corners.iter().cycle().skip(1));
    let moved = |(from, to): (&DVec2, &DVec2)| pockets.iter().find(|own| own.is_beyond(*from, *to));
    let moved: Vec<Option<&Pocket>> = edges.clone().map(moved).collect();
    let before = moved.iter().cycle().skip(moved.len().saturating_sub(1));
    let after = moved.iter().cycle().skip(1);
    let mut found = Vec::new();
    let mut count = 0_u32;
    // The direction of the last edge that was drawn, and whether a rebate moved it.
    let mut last: Option<(DVec2, bool)> = None;
    for (((from, to), own), (before, after)) in edges.zip(&moved).zip(before.zip(after)) {
        let leads = |next: &Option<&Pocket>, role: u32| {
            let next = next.filter(|next| next.holds(*from, *to, false));
            next.map(|next| made(next.joint, role))
        };
        if own.is_none()
            && let Some(way) = leads(after, 2).or_else(|| leads(before, 3))
        {
            found.push(way);
            continue;
        }
        let along = (*to - *from).normalize_or_zero();
        let is_led_to = matches!(found.last(), Some(OutlineEdge::Made(by)) if by.role > 1);
        let is_same = last.is_some_and(|(before, was_moved)| {
            is_led_to && (was_moved || own.is_some()) && along.dot(before) > 1.0 - 1e-9
        });
        if !is_same {
            count = count.saturating_add(1);
        }
        found.push(match own {
            Some(own) => made(own.joint, 1),
            None => OutlineEdge::Drawn(count.saturating_sub(1)),
        });
        last = Some((along, own.is_some()));
    }
    let in_holes: usize = outline.holes().iter().map(Vec::len).sum();
    let in_holes = u32::try_from(in_holes).unwrap_or(u32::MAX);
    found.extend((count..count.saturating_add(in_holes)).map(OutlineEdge::Drawn));
    found
}

impl Session {
    fn joint_rebate(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let mut ids: Vec<ElementId> = Vec::new();
        for id in need(args.elements("elements"), "elements")? {
            if !ids.contains(id) {
                ids.push(*id);
            }
        }
        let options = Options::of(args)?;
        self.edit(
            Message::new("Rebates between panels", "Stufenfalz schneiden"),
            None,
            move |doc, outcome| {
                let model = &mut doc.model;
                let before = model.clone();
                let what = Message::new("No rebate", "Kein Falz");
                let (seams, mut left) = seams_among(model, &ids, &what)?;
                let mut rebates: Vec<Rebate> = Vec::new();
                for seam in seams {
                    let mut rebate = match options.rebate(model, &seam) {
                        Ok(rebate) => rebate,
                        Err(why) => {
                            left.push(left_alone(model, seam.panels, &what, &why));
                            continue;
                        }
                    };
                    for other in &rebates {
                        rebate.lane.end_before(&other.lane, options.clearance);
                    }
                    if rebate.lane.to - rebate.lane.from < options.width {
                        let why = Message::new(
                            "the seam is shorter than the overlap is wide",
                            "die Fuge ist kürzer, als die Überdeckung breit ist",
                        );
                        left.push(left_alone(model, seam.panels, &what, &why));
                        continue;
                    }
                    let body = rebate.lane.body()?;
                    let mut there = in_the_way(model, seam.panels, &body, options.clearance);
                    // A joist that is let into the lower side lies outside of the panels for the most part.
                    there.retain(|own| own.share >= 0.5);
                    if !there.is_empty() {
                        let help = rebate.way_out(&there, options.clearance);
                        left.push(left_alone(
                            model,
                            seam.panels,
                            &what,
                            &blocked(&there, &help),
                        ));
                        continue;
                    }
                    rebates.push(rebate);
                }
                if rebates.is_empty() {
                    let why = first_of(&left);
                    return Err(why.map_or_else(
                        || {
                            refused(
                                "There is no room for a rebate.",
                                "Für einen Falz ist kein Platz.",
                            )
                        },
                        CommandError::Refused,
                    ));
                }
                let mut growths: BTreeMap<ElementId, Vec<Growth>> = BTreeMap::new();
                for rebate in &rebates {
                    for (id, is_first, edge, reach) in rebate.sides() {
                        if let Some(panel) = before.element(id) {
                            let growth = rebate.growth(&panel.frame, is_first, edge, reach);
                            growths.entry(id).or_default().push(growth);
                        }
                    }
                }
                for (id, growths) in &growths {
                    let Some(mut panel) = before.element(*id).cloned() else {
                        continue;
                    };
                    if let Kind::Panel { outline, .. } = &mut panel.kind {
                        let corners = grown(outline.outer(), growths)?;
                        *outline = Region::new(corners, outline.holes().to_vec())
                            .map_err(geometry_error)?;
                    }
                    model.replace_element(*id, panel).map_err(model_error)?;
                }
                model.settle(&before).map_err(model_error)?;
                let mut joints = Vec::new();
                for rebate in &rebates {
                    for (id, is_first, _, _) in rebate.sides() {
                        let Some(frame) = before.element(id).map(|panel| panel.frame) else {
                            continue;
                        };
                        let cut = rebate.cut(id, &frame, is_first, options.clearance);
                        let cut = verified(model, JointParams::Recess(cut))?;
                        joints.push(model.add_joint(cut).map_err(model_error)?.0);
                    }
                }
                let count = rebates.len();
                outcome.notes.push(Message::new(
                    format!(
                        "{count} {} cut. The panels are larger now by what they overlap.",
                        plural(count, "rebate", "rebates")
                    ),
                    format!(
                        "{count} {} geschnitten. Die Platten sind jetzt um die Überdeckung größer.",
                        plural(count, "Stufenfalz", "Stufenfalze")
                    ),
                ));
                outcome.notes.extend(left);
                outcome.value = json!({ "joints": joints });
                Ok(())
            },
        )
    }
}

#[cfg(all(test, feature = "kernel"))]
#[allow(clippy::unwrap_used)]
mod tests {
    use std::sync::Arc;

    use frato_command::CommandHost;

    use super::*;
    use crate::KernelGeometry;

    /// A panel of 2000 x 1000 with one of 1000 in front of the middle of its first edge and one of its own width at its start,
    /// before its last edge. The first edge falls into five. The last one is moved as a whole, and the outline begins at its end now.
    #[test]
    fn the_drawn_edges_of_a_panel_keep_their_numbers_beside_a_rebate() {
        let mut session = Session::new(Arc::new(KernelGeometry));
        let panels = [
            (0, 0, 2000, 1000),
            (500, -400, 1000, 400),
            (-600, 0, 600, 1000),
        ];
        for (x, y, length, width) in panels {
            let panel =
                json!({"origin": [x, y, 0], "length": length, "width": width, "thickness": 60});
            session.execute("panel.create", &panel).unwrap();
        }
        let edges = |session: &Session| outline_edges(&session.history.state().model, ElementId(1));
        assert_eq!(edges(&session), []);
        for other in [2, 3] {
            let both = json!({"elements": [1, other]});
            session.execute("joint.rebate", &both).unwrap();
        }
        let first = session.history.state().model.joints().next().unwrap().id.0;
        let made = |joint: u64, role: u32| {
            OutlineEdge::Made(MadeBy {
                joint,
                role,
                partner: None,
            })
        };
        let drawn = OutlineEdge::Drawn;
        let expected = [
            drawn(0),
            made(first, 2),
            made(first, 1),
            made(first, 3),
            drawn(0),
            drawn(1),
            drawn(2),
            // Each rebate is a joint for both of its panels.
            made(first + 2, 1),
        ];
        assert_eq!(edges(&session), expected);
    }
}
