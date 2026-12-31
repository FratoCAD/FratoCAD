//! Tells what the user changed of a part by hand from what the recipe of its construction made, and
//! lets the rest follow. See `constructions.rs`.

use frato_command::Message;
use frato_geom::{DVec2, DVec3, Frame, GeomError, Region};
use frato_timber::{Axes, Element, Fastener, JointParams, Kind, Section};
use serde_json::{Map, Value};

use crate::params::shorten;
use crate::recipe::BuiltPart;

/// Places and sizes closer than this are the same, in mm.
const SAME_LENGTH: f64 = 1e-6;
/// Directions closer than this are the same.
const SAME_DIRECTION: f64 = 1e-9;

/// What was changed, in English and German.
pub(crate) type What = (&'static str, &'static str);

pub(crate) const PLACE: What = ("place", "Lage");
const SIZE: What = ("size", "Maße");

/// True if the part is no longer as its recipe made it, or has another remark.
pub(crate) fn by_hand(was: &BuiltPart, is: &Element) -> bool {
    // The place is all that can fail.
    is.attributes.comment != was.element.attributes.comment
        || changed(was, is).map_or(true, |kept| !kept.is_empty())
}

/// What of a part is not as it was made. That is asked of the part as it lies, wherever it would lie on whole timbers.
fn changed(was: &BuiltPart, is: &Element) -> Result<Vec<What>, GeomError> {
    let was = BuiltPart {
        run: None,
        ..was.clone()
    };
    merged(&was, is, &was).map(|(_, kept)| kept)
}

/// What somebody wrote on a part or changed of it, for the note that it is gone. `title` gives the names of
/// fields of one's own.
pub(crate) fn on_it(
    was: &BuiltPart,
    is: &Element,
    title: impl Fn(&str) -> Message,
) -> Vec<Message> {
    let (old, now) = (&was.element.attributes, &is.attributes);
    let quoted = |(en, de): (&str, &str), text: &str| {
        let short = shorten(text);
        let is_whole = short.chars().count() == text.chars().count();
        let end = if is_whole { "" } else { "…" };
        Message::new(
            format!("{en} “{short}{end}”"),
            format!("{de} „{short}{end}“"),
        )
    };
    let mut all = Vec::new();
    if old.comment != now.comment && !now.comment.trim().is_empty() {
        all.push(quoted(("remark", "Bemerkung"), &now.comment));
    }
    // No recipe gives a part such values.
    let own = now
        .user
        .iter()
        .filter(|(_, value)| !value.trim().is_empty());
    all.extend(own.map(|(key, value)| {
        let title = title(key);
        quoted((&shorten(&title.en), &shorten(&title.de)), value)
    }));
    let kept = changed(was, is).unwrap_or_else(|_| vec![PLACE]);
    all.extend(kept.into_iter().map(|what| match what.0 {
        "material" => quoted(what, &now.material),
        "group" => quoted(what, &now.group),
        "subgroup" => quoted(what, &now.subgroup),
        _ => Message::new(what.0, what.1),
    }));
    all
}

/// The element as the recipe wants it. Remarks, values of the user's own and the priority of cuts stay.
pub(crate) fn as_wanted(is: &Element, wanted: &Element) -> Element {
    let mut next = wanted.clone();
    next.attributes.comment.clone_from(&is.attributes.comment);
    next.attributes.user.clone_from(&is.attributes.user);
    next.cut_priority = is.cut_priority;
    next.is_role_given = is.is_role_given;
    next
}

/// What becomes of a part: everything as the recipe wants it now, but for what the user changed since
/// the recipe made it as it `was`. Says what that is.
pub(crate) fn merged(
    was: &BuiltPart,
    is: &Element,
    wanted: &BuiltPart,
) -> Result<(Element, Vec<What>), GeomError> {
    let on_whole = on_whole_timbers(was, is, wanted)?;
    let (was, wanted) = on_whole.as_ref().map_or((was, wanted), |(a, b)| (a, b));
    let mut next = as_wanted(is, &wanted.element);
    let mut kept = Vec::new();
    // A remark that the recipe wrote goes with its reason.
    if is.attributes.comment == was.element.attributes.comment {
        let comment = &wanted.element.attributes.comment;
        next.attributes.comment.clone_from(comment);
    }

    let old = &was.element.frame;
    let inclined = inclined_run(old) || inclined_run(&next.frame);
    let foot = (inclined && same_directions(old, &is.frame))
        .then(|| old.point_to_local(is.frame.origin()).x);
    let size = merged_kind(&was.element.kind, &is.kind, &next.kind, foot);
    let (frame, is_elsewhere) = merged_frame(was, is, wanted, &size, inclined)?;
    if is_elsewhere {
        kept.push(PLACE);
    }
    next.frame = if same_frame(&frame, &is.frame) {
        is.frame
    } else {
        frame
    };

    if !same_kind(&size, &next.kind) {
        kept.push(SIZE);
    }
    next.kind = if same_kind(&size, &is.kind) {
        is.kind.clone()
    } else {
        size
    };

    let (old, now, new) = (
        &was.element.attributes,
        &is.attributes,
        &mut next.attributes,
    );
    let mut text = |old: &String, now: &String, new: &mut String, what: What| {
        if old != now && new != now {
            new.clone_from(now);
            kept.push(what);
        }
    };
    text(&old.name, &now.name, &mut new.name, ("name", "Name"));
    let material = ("material", "Material");
    text(&old.material, &now.material, &mut new.material, material);
    text(&old.group, &now.group, &mut new.group, ("group", "Gruppe"));
    let subgroup = ("subgroup", "Untergruppe");
    text(&old.subgroup, &now.subgroup, &mut new.subgroup, subgroup);
    if old.colour != now.colour && new.colour != now.colour {
        new.colour = now.colour;
        kept.push(("colour", "Farbe"));
    }

    if was.element.role != is.role && next.role != is.role {
        next.role = is.role;
        kept.push(("auxiliary", "Hilfsholz"));
    }
    if was.element.is_bought != is.is_bought && next.is_bought != is.is_bought {
        next.is_bought = is.is_bought;
        kept.push(("bought", "Kaufteil"));
    }
    Ok((next, kept))
}

/// A batten that somebody shortened on a rafter that somebody shortened: the layer now ends with the rafter, but that is
/// no change of the recipe which the batten has to follow once more. An end made by hand is measured against the batten on
/// whole rafters, the other end goes on with the layer.
fn on_whole_timbers(
    was: &BuiltPart,
    is: &Element,
    wanted: &BuiltPart,
) -> Result<Option<(BuiltPart, BuiltPart)>, GeomError> {
    let Some(section) = is.section().filter(|_| was.run.or(wanted.run).is_some()) else {
        return Ok(None);
    };
    let old = &was.element;
    if old.section().is_none()
        || wanted.element.section().is_none()
        || !same_directions(&old.frame, &is.frame)
    {
        return Ok(None);
    }
    let begin = old.frame.point_to_local(is.frame.origin()).x;
    let end = begin + is.length();
    let by_hand = [!same_length(begin, 0.0), !same_length(end, old.length())];
    if by_hand == [false; 2] {
        return Ok(None);
    }
    let run = |part: &BuiltPart, [begin, end]: [bool; 2]| {
        let length = part.element.length();
        let [first, last] = part.run.unwrap_or([0.0, length]);
        [
            if begin { first } else { 0.0 },
            if end { last } else { length },
        ]
    };
    let least = section.width().max(section.height()).min(is.length());
    for own in [by_hand, [true; 2]] {
        let (a, b) = (run(was, own), run(wanted, own));
        let [before, after] = [a, b].map(|[begin, end]| end - begin);
        let left = is.length() + after - before;
        if before > 0.0 && after > 0.0 && left >= least - SAME_LENGTH {
            return Ok(Some((on_run(was, a)?, on_run(wanted, b)?)));
        }
    }
    Ok(None)
}

fn on_run(part: &BuiltPart, [begin, end]: [f64; 2]) -> Result<BuiltPart, GeomError> {
    let mut part = part.clone();
    let element = &mut part.element;
    element.frame = element.frame.moved(element.frame.x() * begin)?;
    if let Kind::Beam { length, .. } = &mut element.kind {
        *length = end - begin;
    }
    Ok(part)
}

fn inclined_run(frame: &Frame) -> bool {
    frame.x().z.abs() > SAME_DIRECTION && frame.x().truncate().length() > SAME_DIRECTION
}

/// A batten can run level but lie flat on a slope. Only a frame with a plumb axis is upright or level.
fn sloping(frame: &Frame) -> bool {
    [frame.x(), frame.y(), frame.z()]
        .iter()
        .all(|axis| axis.truncate().length() > SAME_DIRECTION)
}

/// X along the level line, Y up the slope. A batten already has these axes.
/// For a hip use the level line across its own run, not the eaves of either side.
fn slope_axes(frame: &Frame, inclined: bool) -> Result<Frame, GeomError> {
    let across = frame.x().cross(DVec3::Z);
    if inclined && across.length() > SAME_DIRECTION {
        Frame::new(frame.origin(), across, frame.x())
    } else {
        Ok(*frame)
    }
}

/// Compares places along the wall, across it and in height one by one, so that a stud moved along its
/// wall still follows the height of the plates. `size` is what the part will be. Says as well whether it is elsewhere than the
/// recipe wants it.
fn merged_frame(
    was: &BuiltPart,
    is: &Element,
    wanted: &BuiltPart,
    size: &Kind,
    inclined: bool,
) -> Result<(Frame, bool), GeomError> {
    let own = &wanted.element;
    let at = held(&own.frame, &own.kind, wanted.hold)?;
    let there = held(&was.element.frame, &was.element.kind, was.hold)?;
    let here = held(&is.frame, &is.kind, was.hold)?;
    if same_frame(&there, &here) {
        return Ok((unheld(&at, size, wanted.hold)?, false));
    }
    if sloping(&there) || sloping(&at) {
        let place = if same_directions(&there, &here) {
            let before = slope_axes(&there, inclined)?;
            let after = slope_axes(&at, inclined)?;
            let mut by = before.point_to_local(here.origin());
            // A station set by hand belongs to the construction, not to the new division.
            // Only the two offsets in the sloping cross-section travel with the recipe.
            if !same_length(by.x, 0.0) {
                let station = (here.origin() - was.anchor.origin()).dot(before.x());
                by.x = station - (at.origin() - wanted.anchor.origin()).dot(after.x());
            }
            at.moved(after.vector_to_world(by))?
        } else {
            // A part turned by hand keeps its whole placement in the construction.
            wanted.anchor.compose(&was.anchor.relative(&here)?)?
        };
        return Ok((unheld(&place, size, wanted.hold)?, !same_frame(&place, &at)));
    }
    let old = was.anchor.relative(&there)?;
    let now = was.anchor.relative(&here)?;
    let new = wanted.anchor.relative(&at)?;
    let pick = |old: f64, now: f64, new: f64| if same_length(old, now) { new } else { now };
    let (o, n, w) = (old.origin(), now.origin(), new.origin());
    let origin = DVec3::new(
        pick(o.x, n.x, w.x),
        pick(o.y, n.y, w.y),
        pick(o.z, n.z, w.z),
    );
    let turned = if same_directions(&old, &now) {
        new
    } else {
        now
    };
    let turned = Frame::new(origin, turned.x(), turned.y())?;
    let place = wanted.anchor.compose(&turned)?;
    let is_elsewhere = !same_frame(&place, &at);
    Ok((unheld(&place, size, wanted.hold)?, is_elsewhere))
}

/// The frame of a part, but with its origin at the point of the section that `hold` names.
pub(crate) fn held(frame: &Frame, kind: &Kind, hold: DVec2) -> Result<Frame, GeomError> {
    shifted(frame, kind, hold)
}

fn unheld(frame: &Frame, kind: &Kind, hold: DVec2) -> Result<Frame, GeomError> {
    shifted(frame, kind, -hold)
}

fn shifted(frame: &Frame, kind: &Kind, by: DVec2) -> Result<Frame, GeomError> {
    match kind {
        Kind::Beam { section, .. } if by != DVec2::ZERO => {
            let by = DVec3::new(0.0, by.x * section.width(), by.y * section.height());
            frame.moved(frame.vector_to_world(by))
        }
        _ => Ok(*frame),
    }
}

fn with_difference(section: Section, old: f64, now: f64, new: f64) -> Option<f64> {
    let least = section.width().max(section.height()).min(new);
    let length = now + (new - old);
    (length >= least - SAME_LENGTH).then_some(length)
}

/// The length of a beam that was changed by hand changes by as much as that of the recipe. If hardly anything would be left of
/// the beam, the change does not go with the new values: the beam is as long as the recipe wants it. Says whether that is so.
pub(crate) fn keep_difference(
    was: &Element,
    is: &Element,
    wanted: &Element,
    (next, kept): (&mut Element, &mut Vec<What>),
) -> bool {
    let kinds = (&was.kind, &is.kind, &wanted.kind, &mut next.kind);
    let (
        Kind::Beam { length: old, .. },
        Kind::Beam { length: now, .. },
        Kind::Beam { length: new, .. },
        Kind::Beam { section, length },
    ) = kinds
    else {
        return false;
    };
    if same_length(*old, *now) || same_length(*old, *new) {
        return false;
    }
    if let Some(adjusted) = with_difference(*section, *old, *now, *new) {
        *length = adjusted;
        return false;
    }
    *length = *new;
    let along = wanted.frame.point_to_local(next.frame.origin()).x;
    if let Ok(frame) = next.frame.moved(wanted.frame.x() * -along) {
        next.frame = frame;
    }
    let (same_place, same_size) = (
        same_frame(&next.frame, &wanted.frame),
        same_kind(&next.kind, &wanted.kind),
    );
    kept.retain(|what| !(*what == PLACE && same_place || *what == SIZE && same_size));
    true
}

/// Section and length of a beam count by themselves, and so do outline and thickness of a panel.
fn merged_kind(was: &Kind, is: &Kind, wanted: &Kind, foot: Option<f64>) -> Kind {
    match (was, is, wanted) {
        (
            Kind::Beam {
                section: old_section,
                length: old_length,
            },
            Kind::Beam {
                section: now_section,
                length: now_length,
            },
            Kind::Beam {
                section: new_section,
                length: new_length,
            },
        ) => {
            let section = if same_section(old_section, now_section) {
                *new_section
            } else {
                *now_section
            };
            let length = if same_length(*old_length, *now_length) {
                *new_length
            } else if foot.is_some_and(|by| {
                !same_length(by, 0.0) || *now_length >= old_length.min(*new_length) / 2.0
            }) {
                // Follow both ends, except for a short piece cut off at the head alone.
                // Never turn it into scrap or block the whole roof for lack of length.
                with_difference(section, *old_length, *now_length, *new_length)
                    .unwrap_or(*now_length)
            } else {
                *now_length
            };
            Kind::Beam { section, length }
        }
        (
            Kind::Panel {
                outline: old_outline,
                thickness: old_thickness,
            },
            Kind::Panel {
                outline: now_outline,
                thickness: now_thickness,
            },
            Kind::Panel {
                outline: new_outline,
                thickness: new_thickness,
            },
        ) => Kind::Panel {
            outline: if same_outline(old_outline, now_outline) {
                new_outline.clone()
            } else {
                now_outline.clone()
            },
            thickness: if same_length(*old_thickness, *now_thickness) {
                *new_thickness
            } else {
                *now_thickness
            },
        },
        _ if same_kind(was, is) => wanted.clone(),
        _ => is.clone(),
    }
}

pub(crate) fn same_length(a: f64, b: f64) -> bool {
    (a - b).abs() <= SAME_LENGTH
}

fn same_directions(a: &Frame, b: &Frame) -> bool {
    a.x().distance(b.x()) <= SAME_DIRECTION && a.y().distance(b.y()) <= SAME_DIRECTION
}

pub(crate) fn same_frame(a: &Frame, b: &Frame) -> bool {
    a.origin().distance(b.origin()) <= SAME_LENGTH && same_directions(a, b)
}

fn same_section(a: &Section, b: &Section) -> bool {
    let alike = matches!(
        (a, b),
        (Section::Rect { .. }, Section::Rect { .. })
            | (Section::Round { .. }, Section::Round { .. })
    );
    alike && same_length(a.width(), b.width()) && same_length(a.height(), b.height())
}

fn same_outline(a: &Region, b: &Region) -> bool {
    fn same(a: &[DVec2], b: &[DVec2]) -> bool {
        a.len() == b.len() && a.iter().zip(b).all(|(a, b)| a.distance(*b) <= SAME_LENGTH)
    }
    same(a.outer(), b.outer())
        && a.holes().len() == b.holes().len()
        && a.holes().iter().zip(b.holes()).all(|(a, b)| same(a, b))
}

fn same_kind(a: &Kind, b: &Kind) -> bool {
    match (a, b) {
        (
            Kind::Beam { section, length },
            Kind::Beam {
                section: other_section,
                length: other_length,
            },
        ) => same_section(section, other_section) && same_length(*length, *other_length),
        (
            Kind::Panel { outline, thickness },
            Kind::Panel {
                outline: other_outline,
                thickness: other_thickness,
            },
        ) => same_outline(outline, other_outline) && same_length(*thickness, *other_thickness),
        _ => false,
    }
}

/// Whether another version put this part somewhere else or gave it another shape.
pub(crate) fn is_another(a: &Element, b: &Element) -> bool {
    !same_frame(&a.frame, &b.frame) || !same_kind(&a.kind, &b.kind)
}

/// The same data, but for the rounding of numbers.
pub(crate) fn near(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => match (x.as_f64(), y.as_f64()) {
            (Some(x), Some(y)) => same_length(x, y),
            _ => x == y,
        },
        (Value::Array(x), Value::Array(y)) => {
            x.len() == y.len() && x.iter().zip(y).all(|(x, y)| near(x, y))
        }
        (Value::Object(x), Value::Object(y)) => {
            let same = |(key, x): (&String, &Value)| y.get(key).is_some_and(|y| near(x, y));
            x.len() == y.len() && x.iter().all(same)
        }
        _ => a == b,
    }
}

/// What becomes of a joint of a recipe that somebody changed: every value as the recipe wants it now, but for those that were
/// changed since it made the joint as it `was`. Says as well whether the place of a fastener is one of its own.
///
/// A cut or a notch at an end, and a bore, is a place itself: it stays as it is, and `turn_ends` lets it follow.
pub(crate) fn merged_joint(
    was: &JointParams,
    is: &JointParams,
    wanted: &JointParams,
) -> (JointParams, bool) {
    let stays = (is.clone(), false);
    if matches!(
        is,
        JointParams::EndCut(_)
            | JointParams::PlaneCut(_)
            | JointParams::Recess(_)
            | JointParams::Drilling(_)
    ) {
        return stays;
    }
    let value = |params: &JointParams| serde_json::to_value(params).ok();
    let next = merged_value(
        value(was).as_ref(),
        value(is).as_ref(),
        value(wanted).as_ref(),
    );
    let next = next.and_then(|next| serde_json::from_value::<JointParams>(next).ok());
    match (next, was, is, wanted) {
        (
            Some(JointParams::Fastener(mut next)),
            JointParams::Fastener(was),
            JointParams::Fastener(is),
            JointParams::Fastener(wanted),
        ) => {
            let axes = merged_axes(was, is, wanted);
            next.axes = axes.unwrap_or(is.axes);
            if axes.is_none() {
                next.elements.clone_from(&is.elements);
            }
            (JointParams::Fastener(next), axes.is_none())
        }
        (Some(next), ..) => (next, false),
        (None, ..) => stays,
    }
}

/// Where the fasteners go that were changed but not moved; `None` if they were moved.
fn merged_axes(was: &Fastener, is: &Fastener, wanted: &Fastener) -> Option<Axes> {
    let (old, now, new) = (&was.axes, &is.axes, &wanted.axes);
    let same = |a: DVec3, b: DVec3| a.distance(b) <= SAME_LENGTH;
    let has_start = same(old.start, now.start);
    let stands = has_start || same(old.middle(), now.middle());
    let has_way = old.direction.distance(now.direction) <= SAME_DIRECTION;
    if !(stands && has_way && was.elements == is.elements) {
        return None;
    }
    let reach = match (old.reach, now.reach) {
        (Some(a), Some(b)) if same_length(a, b) => new.reach,
        (None, None) => new.reach,
        _ => now.reach,
    };
    let is_same_slot = match (old.slot, now.slot) {
        (Some(a), Some(b)) => a.distance(b) <= SAME_DIRECTION,
        (a, b) => a == b,
    };
    let slot = if is_same_slot { new.slot } else { now.slot };
    let is_field = (old.count, old.rows) == (now.count, now.rows)
        && same(old.step, now.step)
        && same(old.row_step, now.row_step);
    if is_field {
        return Some(Axes {
            reach,
            slot,
            ..*new
        });
    }
    // More of them, or others apart: square to the fasteners as they go now.
    let square = |step: DVec3| {
        let level = step.reject_from(new.direction);
        level.normalize_or_zero() * step.length()
    };
    let mut axes = Axes {
        reach,
        step: square(now.step),
        row_step: square(now.row_step),
        count: now.count,
        rows: now.rows,
        slot,
        ..*new
    };
    if !has_start {
        axes.start += new.middle() - axes.middle();
    }
    Some(axes)
}

/// The value that was wanted, but whatever of it was changed.
fn merged_value(was: Option<&Value>, is: Option<&Value>, wanted: Option<&Value>) -> Option<Value> {
    let is_same = match (was, is) {
        (Some(was), Some(is)) => near(was, is),
        (None, None) => true,
        _ => false,
    };
    if is_same {
        return wanted.cloned();
    }
    let (Some(Value::Object(was)), Some(Value::Object(is)), Some(Value::Object(wanted))) =
        (was, is, wanted)
    else {
        return is.cloned();
    };
    let mut next = Map::new();
    for key in is.keys().chain(wanted.keys()) {
        if let Some(value) = merged_value(was.get(key), is.get(key), wanted.get(key)) {
            next.insert(key.clone(), value);
        }
    }
    Some(Value::Object(next))
}

/// The same joint, but for rounding.
pub(crate) fn alike(a: &JointParams, b: &JointParams) -> bool {
    a == b
        || match (serde_json::to_value(a), serde_json::to_value(b)) {
            (Ok(a), Ok(b)) => near(&a, &b),
            _ => false,
        }
}
