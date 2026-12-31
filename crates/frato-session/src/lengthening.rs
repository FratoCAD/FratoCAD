//! `modify.stretch` by length, width, height or thickness: every part by itself, whatever it is joined to. Also
//! which end of a timber moves, for `modify.length` too. The rules are in `docs/specs/commands.md`, "Stretching".

use std::collections::BTreeSet;
use std::sync::Arc;

use frato_command::{
    CommandError, Fallback, Language, Message, Outcome, ParamKind, ParamSpec, number,
};
use frato_geom::{DVec2, DVec3, Frame, Region};
use frato_timber::{Element, ElementId, End as TimberEnd, Kind, Model, ModelError, Section};
use serde_json::json;

use crate::changing::{Keep, left_out, reach_in_plan};
use crate::commands::{
    busy, check_target, finished, geometry_error, lengthen, model_error, nothing_selected, refused,
    say_held,
};
use crate::doc::Doc;
use crate::engine::ROUNDING;
use crate::fit::{Fit, names, say_neighbours};
use crate::geometry::Geometry;
use crate::heads::follow_measures;
use crate::params::{Args, bad, need};
use crate::session::Session;
use crate::specs::p;

/// A smaller change is none.
const LEAST: f64 = 1e-9;
/// A measure that is this close to the one asked for is that one.
pub(crate) const REACHED: f64 = 1e-6;
/// A point this close to a part was clicked at it.
const NEAR: f64 = 5.0;

/// The measure that changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Measure {
    Length,
    Width,
    Height,
    Thickness,
}

#[derive(Debug, Clone, Copy)]
pub(crate) enum Change {
    By(f64),
    To(f64),
    /// The end or the side that is nearer to the point goes there, or to where it passes over a place in plan.
    UpTo(DVec3, Option<DVec2>),
}

pub(crate) const AT_END: ParamSpec = p(
    "near",
    "Near the end that moves",
    "Nahe am Ende, das sich bewegt",
    ParamKind::Point,
    Fallback::Optional,
);

/// Which end of the length moves.
#[derive(Debug, Clone, Copy)]
pub(crate) enum End {
    Start,
    Far,
    /// Of each part the one next to this point.
    Near(DVec3),
}

impl End {
    /// The end that is named, else the one at the point `near`. None if nobody says.
    pub fn told(args: &Args) -> Option<Self> {
        match (args.choice("end"), args.vector("near")) {
            (Some("start"), _) => Some(Self::Start),
            (Some(_), _) => Some(Self::Far),
            (None, near) => near.map(Self::Near),
        }
    }

    /// Refuses a point that lies at none of the parts: it says nothing about their ends.
    pub fn check(self, model: &Model, ids: &[ElementId]) -> Result<(), CommandError> {
        let Self::Near(point) = self else {
            return Ok(());
        };
        let mut parts = ids.iter().filter_map(|id| model.element(*id));
        if parts.any(|part| lies_at(part, point)) {
            return Ok(());
        }
        Err(bad(
            "near",
            "the point lies at none of these timbers; say `start` or `end`, or take a point at one of them",
            "Der Punkt liegt an keinem dieser Hölzer. „Anfang“ oder „Ende“ sagen oder eines davon nahe am Ende anklicken",
        ))
    }

    /// Only a panel still needs its outline here. Timber ends have already been resolved by travel.
    fn is_start(self, element: &Element) -> bool {
        match self {
            Self::Start => true,
            Self::Far => false,
            Self::Near(point) => {
                from_middle(element, Measure::Length, point).is_some_and(|along| along < 0.0)
            }
        }
    }
}

pub(crate) fn lies_at(element: &Element, point: DVec3) -> bool {
    beside(element, point).is_some_and(|far| far <= NEAR)
}

/// How far the point lies outside of the part, measured along its own length, width and height, whichever is most; 0
/// inside. Around a slanting rafter the box along the axes of the world holds all that stands below it.
pub(crate) fn beside(element: &Element, point: DVec3) -> Option<f64> {
    let at = element.frame.point_to_local(point);
    let measures = [Measure::Length, Measure::Width, Measure::Height];
    measures.into_iter().try_fold(0.0, |most: f64, measure| {
        let (low, high) = span(element, measure)?;
        let at = along(at, measure);
        Some(most.max(low - at).max(at - high))
    })
}

/// Where the point lies along the measure: 0 in the middle of the part, -1 at its low end and 1 at the high one.
pub(crate) fn from_middle(element: &Element, measure: Measure, point: DVec3) -> Option<f64> {
    let (low, high) = span(element, measure)?;
    let at = along(element.frame.point_to_local(point), measure);
    Some((at - (low + high) / 2.0) / ((high - low) / 2.0).max(LEAST))
}

fn along(local: DVec3, measure: Measure) -> f64 {
    match measure {
        Measure::Length => local.x,
        Measure::Width => local.y,
        Measure::Height | Measure::Thickness => local.z,
    }
}

/// A specified length fixes the span. A point fixes both ends in the world: changing the
/// start moves the origin of the timber as well.
#[derive(Clone, Copy)]
pub(crate) enum Target {
    Sawn(f64),
    Ends([DVec3; 2]),
}

#[derive(Default)]
pub(crate) struct LengthTargets(Vec<(ElementId, TimberEnd, f64, Target)>);

impl LengthTargets {
    /// How much longer the timber gets, and whether it is the start that moves.
    pub fn travel(
        &mut self,
        geometry: &dyn Geometry,
        model: &Model,
        id: ElementId,
        end: Option<End>,
        change: Change,
    ) -> Result<(f64, bool), CommandError> {
        // A relative change at a named end needs no solid.
        if let Change::By(by) = change
            && !matches!(end, Some(End::Near(_)))
        {
            return Ok((by, matches!(end, Some(End::Start))));
        }
        let own = model
            .element(id)
            .ok_or_else(|| model_error(ModelError::UnknownElement(id)))?;
        let frame = &own.frame;
        let (low, high) = finished(geometry, model, id)?;
        let nearer = |x| frato_command::nearer_start((low, high), x);
        let mut start = match end {
            Some(End::Start) => true,
            Some(End::Near(click)) => nearer(frame.point_to_local(click).x),
            _ => false,
        };
        let old = high - low;
        let (by, target) = match change {
            Change::By(by) => return Ok((by, start)),
            Change::To(wanted) => {
                // Tenons and slanting cuts follow: the blank changes by as much as the finished wood.
                let by = wanted - old;
                (
                    if by.abs() < ROUNDING { 0.0 } else { by },
                    Target::Sawn(wanted),
                )
            }
            Change::UpTo(point, in_plan) => {
                let at = met(frame, point, in_plan).ok_or_else(|| needs_height(model, id))?;
                if end.is_none() {
                    start = nearer(at);
                }
                let (by, ends) = if start {
                    (low - at, [at, high])
                } else {
                    (at - high, [low, at])
                };
                if by.abs() > LEAST && old + by < 1.0 {
                    return Err(nothing_left(model, id, old));
                }
                (
                    by,
                    Target::Ends(ends.map(|x| frame.origin() + x * frame.x())),
                )
            }
        };
        let moving = if start {
            TimberEnd::Start
        } else {
            TimberEnd::End
        };
        self.0.push((id, moving, old, target));
        Ok((by, start))
    }

    pub fn check(
        &self,
        geometry: &dyn Geometry,
        model: &Model,
        fits: &mut (Fit, Fit),
    ) -> Result<(), CommandError> {
        let mut blocked = Vec::new();
        for &(id, end, old, target) in &self.0 {
            match check_target(geometry, model, fits, (id, end), target) {
                Ok(length) => {
                    fits.0.measured_length(id, old);
                    fits.1.measured_length(id, length);
                }
                Err(CommandError::Refused(why)) => blocked.push(why),
                Err(other) => return Err(other),
            }
        }
        if blocked.is_empty() {
            return Ok(());
        }
        let others = blocked.len() < self.0.len();
        let mut en = blocked
            .iter()
            .map(|why| why.en.as_str())
            .collect::<Vec<_>>()
            .join(" ");
        let mut de = blocked
            .iter()
            .map(|why| why.de.as_str())
            .collect::<Vec<_>>()
            .join(" ");
        if others {
            en.push_str(" Select the other timbers on their own to change them.");
            de.push_str(" Zum Ändern die übrigen Hölzer ohne die genannten auswählen.");
        }
        Err(refused(en, de))
    }
}

/// Where along its length the timber meets the plane through this point that is square to it. A point without a height is met
/// where the timber passes over or under it, and never by one that stands plumb.
fn met(frame: &Frame, point: DVec3, in_plan: Option<DVec2>) -> Option<f64> {
    match in_plan {
        Some(place) => reach_in_plan(frame, place),
        None => Some(frame.point_to_local(point).x),
    }
}

/// The same for the width, the height and the thickness. Without a height only what is measured level is known.
fn met_across(
    frame: &Frame,
    measure: Measure,
    (point, in_plan): (DVec3, Option<DVec2>),
) -> Option<f64> {
    let way = match measure {
        Measure::Length => return met(frame, point, in_plan),
        Measure::Width => frame.y(),
        Measure::Height | Measure::Thickness => frame.z(),
    };
    let is_known = in_plan.is_none() || way.z.abs() < 1e-6;
    is_known.then(|| along(frame.point_to_local(point), measure))
}

/// From where to where the part reaches along the measure, in its own frame. None if it has no such measure.
pub(crate) fn span(element: &Element, measure: Measure) -> Option<(f64, f64)> {
    let from_zero = |size: f64| (0.0, size);
    match (&element.kind, measure) {
        // Of steel only the length can change by itself.
        (Kind::Body(body), Measure::Length) if element.has_free_length() => {
            Some(from_zero(body.length))
        }
        (Kind::Body(_), _) | (Kind::Beam { .. }, Measure::Thickness) => None,
        (Kind::Beam { length, .. }, Measure::Length) => Some(from_zero(*length)),
        (Kind::Beam { section, .. }, Measure::Width) => Some(from_zero(section.width())),
        (Kind::Beam { section, .. }, Measure::Height) => Some(from_zero(section.height())),
        (Kind::Panel { thickness, .. }, Measure::Height | Measure::Thickness) => {
            Some(from_zero(*thickness))
        }
        (Kind::Panel { outline, .. }, _) => {
            let along = |corner: &DVec2| match measure {
                Measure::Width => corner.y,
                _ => corner.x,
            };
            let corners = outline.outer().iter().map(along);
            Some(corners.fold((f64::MAX, f64::MIN), |(low, high), at| {
                (low.min(at), high.max(at))
            }))
        }
    }
}

/// The outline with this much more length or width. What lies beyond the middle goes with that side, holes as
/// a whole. `share` says what stays: 0 the low side, 1 the high one, 0.5 the middle.
pub(crate) fn widened(
    outline: &Region,
    measure: Measure,
    (low, high): (f64, f64),
    (by, share): (f64, f64),
) -> Result<Region, CommandError> {
    let middle = (low + high) / 2.0;
    let shift = |at: f64| {
        let side = if (at - middle).abs() < LEAST {
            0.5
        } else {
            f64::from(at > middle)
        };
        (side - share) * by
    };
    let moved = |corner: DVec2, by: f64| match measure {
        Measure::Width => corner + DVec2::Y * by,
        _ => corner + DVec2::X * by,
    };
    let along = |corner: &DVec2| match measure {
        Measure::Width => corner.y,
        _ => corner.x,
    };
    let outer = outline.outer().iter();
    let outer = outer.map(|corner| moved(*corner, shift(along(corner))));
    let holes = outline.holes().iter().map(|hole| {
        let centre = hole.iter().map(along).sum::<f64>() / hole.len().max(1) as f64;
        let by = shift(centre);
        hole.iter().map(|corner| moved(*corner, by)).collect()
    });
    Region::new(outer.collect(), holes.collect()).map_err(geometry_error)
}

/// The part with another measure, or `None` if it is a timber that gets another length: that one takes its
/// cuts and fasteners along.
fn resized(
    element: &Element,
    measure: Measure,
    (low, high): (f64, f64),
    by: f64,
    (keep, end): (Keep, End),
) -> Result<Option<Element>, CommandError> {
    let size = high - low + by;
    let shares = keep.shares(element);
    let kind = match (&element.kind, measure) {
        (Kind::Beam { .. }, Measure::Length) | (Kind::Body(_), _) => return Ok(None),
        (Kind::Beam { section, length }, _) => Kind::Beam {
            section: match (*section, measure) {
                (Section::Round { .. }, _) => Section::Round { diameter: size },
                (Section::Rect { height, .. }, Measure::Width) => Section::Rect {
                    width: size,
                    height,
                },
                (Section::Rect { width, .. }, _) => Section::Rect {
                    width,
                    height: size,
                },
            },
            length: *length,
        },
        (Kind::Panel { outline, .. }, Measure::Height | Measure::Thickness) => Kind::Panel {
            outline: outline.clone(),
            thickness: size,
        },
        (Kind::Panel { outline, thickness }, _) => {
            let share = match measure {
                Measure::Width => shares.0,
                _ => f64::from(end.is_start(element)),
            };
            Kind::Panel {
                outline: widened(outline, measure, (low, high), (by, share))?,
                thickness: *thickness,
            }
        }
    };
    element.resized(kind, shares).map(Some).map_err(model_error)
}

/// Gives each part another measure and lets everything follow that depends on it.
fn change_each(
    geometry: &dyn Geometry,
    doc: &mut Doc,
    ids: &[ElementId],
    (measure, change): (Measure, Change),
    (keep, end): (Keep, Option<End>),
    outcome: &mut Outcome,
) -> Result<(), CommandError> {
    let before = doc.model.clone();
    let (mut bodies, mut without) = (Vec::new(), Vec::new());
    let mut changed = Vec::new();
    let mut longer = Vec::new();
    let mut targets = LengthTargets::default();
    for id in ids {
        let element = before.element(*id);
        let element = element.ok_or_else(|| model_error(ModelError::UnknownElement(*id)))?;
        let Some(span) = span(element, measure) else {
            let is_body = matches!(element.kind, Kind::Body(_));
            if is_body { &mut bodies } else { &mut without }.push(*id);
            continue;
        };
        let size = span.1 - span.0;
        let mut how = (keep, end.unwrap_or(End::Far));
        let by = match change {
            _ if measure == Measure::Length && element.has_free_length() => {
                let (by, start) = targets.travel(geometry, &before, *id, end, change)?;
                how.1 = if start { End::Start } else { End::Far };
                by
            }
            Change::By(by) => by,
            Change::To(measure) => measure - size,
            Change::UpTo(point, in_plan) => {
                let at = met_across(&element.frame, measure, (point, in_plan));
                let at = at.ok_or_else(|| needs_height(&before, *id))?;
                let is_low = match end {
                    Some(end) if measure == Measure::Length => end.is_start(element),
                    _ => at < (span.0 + span.1) / 2.0,
                };
                // The other side stays, and in the other direction the middle.
                let share = f64::from(is_low);
                let keep = match measure {
                    Measure::Length => keep,
                    Measure::Width => Keep::Shares(share, 0.5),
                    Measure::Height | Measure::Thickness => Keep::Shares(0.5, share),
                };
                how = (keep, if is_low { End::Start } else { End::Far });
                if is_low { span.0 - at } else { at - span.1 }
            }
        };
        if by.abs() <= LEAST {
            continue;
        }
        if size + by < 1.0 {
            return Err(nothing_left(&before, *id, size));
        }
        changed.push(*id);
        match resized(element, measure, span, by, how)? {
            Some(next) => {
                let reached = self::span(&next, measure).map_or(0.0, |(low, high)| high - low);
                if (reached - size - by).abs() > REACHED {
                    return Err(out_of_reach(&before, *id, (size + by, reached)));
                }
                doc.model.replace_element(*id, next).map_err(model_error)?;
            }
            None => longer.push((*id, by, how.1.is_start(element))),
        }
    }
    let mut left = left_out(&before, &bodies, &[]);
    if !without.is_empty() {
        let names = names(&before, &without);
        left.push(Message::new(
            format!("Only panels have a thickness. These have a width and a height: {names}."),
            format!("Eine Dicke haben nur Platten. Diese haben Breite und Höhe: {names}."),
        ));
    }
    if changed.is_empty() {
        if let Some(why) = left.into_iter().next() {
            return Err(CommandError::Refused(why));
        }
        outcome.notes.push(Message::new(
            "Nothing changed: these are their measures already.",
            "Nichts geändert: Das sind schon ihre Maße.",
        ));
        return Ok(());
    }
    outcome.notes.extend(left);
    // Panels and sections first: what is told about a longer timber holds for the sections it has then.
    doc.model.settle(&before).map_err(model_error)?;
    let mut ends = Vec::new();
    for (id, by, at_start) in longer {
        lengthen(&mut doc.model, id, by, at_start)?;
        ends.push((
            id,
            if at_start {
                frato_timber::End::Start
            } else {
                frato_timber::End::End
            },
        ));
    }
    doc.model.hold_wood(&before).map_err(model_error)?;
    follow_measures(&mut doc.model, &before)?;
    let mut fits = (Fit::of(&before), Fit::of_doc(doc));
    targets.check(geometry, &doc.model, &mut fits)?;
    let (was, is) = fits;
    say_held(
        (&before, &was),
        (&doc.model, &is),
        &ends,
        &mut outcome.notes,
    );
    is.say_issues(&was, &doc.model, &mut outcome.notes);
    say_neighbours(&before, &doc.model, &mut outcome.notes);
    is.say_measures(&was, &doc.model, &BTreeSet::new(), &mut outcome.notes);
    outcome.value = json!({ "changed": changed.iter().map(|id| id.0).collect::<Vec<_>>() });
    Ok(())
}

fn needs_height(model: &Model, id: ElementId) -> CommandError {
    let name = model.called(id);
    bad(
        "to",
        format!("{name} needs a point with a height for that: x;y;z"),
        format!("{name} braucht dafür einen Punkt mit Höhe: x;y;z"),
    )
}

fn nothing_left(model: &Model, id: ElementId, size: f64) -> CommandError {
    let name = model.called(id);
    let size = |language| number(size, 1, language);
    let (en, de) = (size(Language::English), size(Language::German));
    refused(
        format!("Nothing would be left of {name}: the measure is only {en}."),
        format!("Von {name} bliebe nichts übrig: Das Maß ist nur {de}."),
    )
}

/// Of an outline only the corners beyond the middle move. If others reach further then, the part does not get
/// its measure.
fn out_of_reach(model: &Model, id: ElementId, (asked, reached): (f64, f64)) -> CommandError {
    let name = model.called(id);
    let both = |language| (number(asked, 1, language), number(reached, 1, language));
    let ((en, en_is), (de, de_is)) = (both(Language::English), both(Language::German));
    refused(
        format!(
            "{name} cannot get {en}: a corner of its outline that stays reaches further, so it would be {en_is}. Change it in smaller steps or draw the outline anew."
        ),
        format!(
            "{name} kann nicht {de} bekommen: Eine Ecke des Umrisses, die stehen bleibt, reicht weiter, es wären {de_is}. Den Umriss neu zeichnen oder weniger ändern."
        ),
    )
}

impl Session {
    pub(crate) fn stretch_each(
        &mut self,
        args: &Args,
        measure: Measure,
    ) -> Result<Outcome, CommandError> {
        let ids = args.elements("elements").ok_or_else(nothing_selected)?;
        let ids = ids.to_vec();
        let goal = args.vector("to");
        if goal.is_some() {
            let others = ["change", "measure"].into_iter();
            // Along the length nothing but an end can stay.
            let others = others.chain((measure != Measure::Length).then_some("stays"));
            if let Some(other) = others.into_iter().find(|name| args.given(name)) {
                return Err(bad(
                    other,
                    "does not go with the point `to`, up to which the nearer side goes while the other one stays",
                    "Das passt nicht zum Punkt: Die nähere Seite geht bis dorthin, die andere bleibt",
                ));
            }
        }
        let change = match (args.number("change"), args.number("measure")) {
            (None, None) if let Some(point) = goal => Change::UpTo(point, args.in_plan("to")),
            (Some(by), None) => Change::By(by),
            (None, Some(to)) if to > 0.0 => Change::To(to),
            (None, None) => {
                return Err(bad(
                    "change",
                    "give the change, the new measure as `measure`, or a point `to` which it goes",
                    "Es fehlt die Änderung (500), das neue Maß (=2400) oder ein Punkt, bis zu dem es geht",
                ));
            }
            (None, Some(_)) => {
                return Err(bad(
                    "measure",
                    "the new measure has to be above zero",
                    "Das neue Maß muss größer als null sein",
                ));
            }
            (Some(_), Some(_)) => {
                return Err(bad(
                    "measure",
                    "give either the change or the new measure, not both",
                    "Entweder die Änderung oder das neue Maß, nicht beides",
                ));
            }
        };
        let end = End::told(args);
        if let Some(end) = end
            && measure == Measure::Length
        {
            end.check(&self.history.state().model, &ids)?;
        }
        let keep = Keep::Named(need(args.choice("stays"), "stays")?);
        let chosen: BTreeSet<ElementId> = ids.iter().copied().collect();
        let whole = self.history.state().constructions.whole_among(&chosen);
        if let Some(name) = whole {
            return Err(refused(
                format!(
                    "{} was chosen as a whole. Stretch it with `side`, or change its own values.",
                    name.en
                ),
                format!(
                    "{} ist ganz gewählt. Zum Strecken „Seite“ nehmen oder die eigenen Werte ändern.",
                    name.de
                ),
            ));
        }
        let geometry = self
            .with_engine(|engine| Arc::clone(engine.geometry()))
            .ok_or_else(busy)?;
        self.edit(
            Message::new("Stretch", "Strecken"),
            None,
            move |doc, outcome| {
                change_each(
                    geometry.as_ref(),
                    doc,
                    &ids,
                    (measure, change),
                    (keep, end),
                    outcome,
                )
            },
        )
    }
}
