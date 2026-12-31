//! Length, width and height as attributes (`edit.attributes`): every part gets the same measure, of its own
//! kind, and stays where it is held. The rules are in `docs/specs/commands.md`, "Measures as attributes".

use std::collections::BTreeSet;

use frato_command::{CommandError, Message, Outcome};
use frato_geom::{DVec2, DVec3};
use frato_timber::{Element, ElementId, End, Kind, Model, ModelError, Section};

use crate::changing::{at_height_of, left_out};
use crate::commands::{check_sawn, finished, lengthen, model_error, say_held};
use crate::doc::Doc;
use crate::engine::ROUNDING;
use crate::fit::{Fit, say_neighbours};
use crate::geometry::Geometry;
use crate::heads::follow_measures;
use crate::lengthening::{Measure, beside, from_middle, span, widened};
use crate::params::{Args, bad};

/// A point this far from the middle, as a share of the way to the end, lies at that end.
const AT_END: f64 = 0.5;
/// A face that rises more than this looks up, and has a top and a bottom to the other parts.
const RISES: f64 = 0.1;
/// Faces look to the same side if the angle between them has at least this cosine.
const SAME_SIDE: f64 = 0.5;

/// The place that stays where it is.
#[derive(Debug, Clone, Copy)]
enum At {
    Point(DVec3),
    /// Without a height it says nothing about top and bottom.
    InPlan(DVec2),
}

impl At {
    fn point(self, element: &Element) -> DVec3 {
        match self {
            Self::Point(point) => point,
            Self::InPlan(place) => {
                let middle =
                    |measure| span(element, measure).map_or(0.0, |(low, high)| (low + high) / 2.0);
                let middle = DVec2::new(middle(Measure::Width), middle(Measure::Height));
                at_height_of(&element.frame, middle, place)
            }
        }
    }
}

/// Where the faces look that stay of the part that is held, across and in its height; zero is the middle.
#[derive(Debug, Clone, Copy)]
struct Faces {
    width: DVec3,
    height: DVec3,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct NewMeasures {
    /// Of the finished part, as it is sawn.
    length: Option<f64>,
    width: Option<f64>,
    /// Of a panel its thickness.
    height: Option<f64>,
    /// The place that stays. Without one a timber stays with its start and its axis, a panel
    /// with its start, its middle and the face it was drawn on.
    at: Option<At>,
}

impl NewMeasures {
    /// None if no measure is given.
    pub fn of(args: &Args) -> Result<Option<Self>, CommandError> {
        let new = Self {
            length: args.number("length"),
            width: args.number("width"),
            height: args.number("height"),
            at: match args.in_plan("at") {
                Some(place) => Some(At::InPlan(place)),
                None => args.vector("at").map(At::Point),
            },
        };
        let given = [
            ("length", new.length),
            ("width", new.width),
            ("height", new.height),
        ];
        for (name, value) in given {
            if value.is_some_and(|value| value <= 0.0) {
                return Err(bad(
                    name,
                    "the measure has to be above zero",
                    "Das Maß muss größer als null sein",
                ));
            }
        }
        let is_given = given.iter().any(|(_, value)| value.is_some());
        Ok(is_given.then_some(new))
    }

    /// The names of what is given.
    pub fn names(&self) -> impl Iterator<Item = &'static str> {
        let all = [
            ("length", self.length),
            ("width", self.width),
            ("height", self.height),
        ];
        all.into_iter()
            .filter_map(|(name, value)| value.map(|_| name))
    }

    /// The part with its new width and height, and a panel with its new length, too.
    fn resized(&self, element: &Element, faces: Option<Faces>) -> Result<Element, CommandError> {
        let (width, height) = (
            self.share(element, Measure::Width, faces).unwrap_or(0.5),
            self.share(element, Measure::Height, faces),
        );
        let kind = match &element.kind {
            Kind::Beam { section, length } => Kind::Beam {
                section: match *section {
                    Section::Rect { width, height } => Section::Rect {
                        width: self.width.unwrap_or(width),
                        height: self.height.unwrap_or(height),
                    },
                    Section::Round { diameter } => Section::Round {
                        diameter: self.diameter()?.unwrap_or(diameter),
                    },
                },
                length: *length,
            },
            Kind::Panel { outline, thickness } => {
                let mut outline = outline.clone();
                let length = self.share(element, Measure::Length, faces);
                for (measure, wanted, share) in [
                    (Measure::Length, self.length, length.unwrap_or(0.0)),
                    (Measure::Width, self.width, width),
                ] {
                    let reaches = span(element, measure);
                    let Some((wanted, (low, high))) = wanted.zip(reaches) else {
                        continue;
                    };
                    let by = wanted - (high - low);
                    outline = widened(&outline, measure, (low, high), (by, share))?;
                }
                Kind::Panel {
                    outline,
                    thickness: self.height.unwrap_or(*thickness),
                }
            }
            Kind::Body(_) => element.kind.clone(),
        };
        if kind == element.kind {
            return Ok(element.clone());
        }
        // A panel stays with the face it was drawn on.
        let usual = if matches!(kind, Kind::Panel { .. }) {
            0.0
        } else {
            0.5
        };
        element
            .resized(kind, (width, height.unwrap_or(usual)))
            .map_err(model_error)
    }

    /// Round timbers have one measure for both.
    fn diameter(&self) -> Result<Option<f64>, CommandError> {
        match (self.width, self.height) {
            (Some(width), Some(height)) if (width - height).abs() > ROUNDING => Err(bad(
                "height",
                "a round timber is as high as it is wide",
                "Ein Rundholz ist so hoch wie breit",
            )),
            (width, height) => Ok(width.or(height)),
        }
    }

    /// The faces that stay of the part at which the place lies, or which is nearest to it.
    fn faces(&self, model: &Model, ids: &[ElementId]) -> Option<Faces> {
        let at = self.at?;
        let parts = ids.iter().filter_map(|id| model.element(*id));
        let parts = parts.filter_map(|part| Some((beside(part, at.point(part))?, part)));
        let (_, held) = parts.min_by(|a, b| a.0.total_cmp(&b.0))?;
        let looks = |measure, out: DVec3| {
            let share = own_share(held, measure, at.point(held))?;
            Some(out * (2.0 * share - 1.0))
        };
        Some(Faces {
            width: looks(Measure::Width, held.frame.y())?,
            height: looks(Measure::Height, held.frame.z())?,
        })
    }

    /// What stays of this measure: 0 the low end, 1 the high one, 0.5 the middle. None if nobody holds it.
    fn share(&self, element: &Element, measure: Measure, faces: Option<Faces>) -> Option<f64> {
        let own = || own_share(element, measure, self.at?.point(element));
        let (looks, out) = match measure {
            Measure::Length => return own(),
            Measure::Width => (faces?.width, element.frame.y()),
            Measure::Height | Measure::Thickness => (faces?.height, element.frame.z()),
        };
        if looks == DVec3::ZERO {
            return Some(0.5);
        }
        // Of each part the face on the same side stays: rafters across from each other both keep their tops.
        let both_rise = looks.z.abs() > RISES && out.z.abs() > RISES;
        let same = if both_rise {
            looks.z * out.z
        } else {
            looks.dot(out)
        };
        if both_rise || same.abs() >= SAME_SIDE {
            Some(f64::from(same > 0.0))
        } else {
            own()
        }
    }
}

/// The end or face of this part at which the point lies: 0 the low one, 1 the high one, 0.5 the middle.
fn own_share(element: &Element, measure: Measure, point: DVec3) -> Option<f64> {
    let out = from_middle(element, measure, point)?;
    Some(if out.abs() < AT_END {
        0.5
    } else {
        f64::from(out > 0.0)
    })
}

/// Gives the elements these measures and lets everything follow that depends on them.
pub(crate) fn give(
    doc: &mut Doc,
    geometry: &dyn Geometry,
    ids: &[ElementId],
    new: &NewMeasures,
    outcome: &mut Outcome,
) -> Result<(), CommandError> {
    let before = doc.model.clone();
    let faces = new.faces(&before, ids);
    let mut bodies = Vec::new();
    let mut is_changed = false;
    for id in ids {
        let element = before.element(*id);
        let element = element.ok_or_else(|| model_error(ModelError::UnknownElement(*id)))?;
        if matches!(element.kind, Kind::Body(_)) {
            if !element.has_free_length() || new.width.or(new.height).is_some() {
                bodies.push(*id);
            }
            continue;
        }
        let next = new.resized(element, faces)?;
        if next != *element {
            doc.model.replace_element(*id, next).map_err(model_error)?;
            is_changed = true;
        }
    }
    let left = left_out(&before, &bodies, &[]);
    let gets_length = |id: &ElementId| {
        let element = before.element(*id);
        new.length.is_some() && element.is_some_and(Element::has_free_length)
    };
    if bodies.len() == ids.len()
        && !ids.iter().any(gets_length)
        && let Some(why) = left.first()
    {
        return Err(CommandError::Refused(why.clone()));
    }
    outcome.notes.extend(left);
    // What is told about a longer timber holds for the section it has then.
    if is_changed {
        doc.model.settle(&before).map_err(model_error)?;
    }
    let mut ends = Vec::new();
    for id in ids {
        let element = doc.model.element(*id);
        let is_timber = |element: &&Element| element.has_free_length();
        let Some((wanted, element)) = new.length.zip(element.filter(is_timber)) else {
            continue;
        };
        // Tenons and slanting ends stay as they are, so the drawn length changes by as much as the sawn one.
        let (from, to) = finished(geometry, &doc.model, *id)?;
        let by = wanted - (to - from);
        if by.abs() < ROUNDING {
            continue;
        }
        let share = new.share(element, Measure::Length, faces).unwrap_or(0.0);
        for (end, by) in [(End::Start, by * share), (End::End, by * (1.0 - share))] {
            if by != 0.0 {
                lengthen(&mut doc.model, *id, by, end == End::Start)?;
                ends.push((*id, end));
            }
        }
    }
    if !is_changed && ends.is_empty() {
        outcome.notes.push(Message::new(
            "Nothing changed: these are their measures already.",
            "Nichts geändert: Das sind schon ihre Maße.",
        ));
        return Ok(());
    }
    doc.model.hold_wood(&before).map_err(model_error)?;
    follow_measures(&mut doc.model, &before)?;
    let fits = (Fit::of(&before), Fit::of_doc(doc));
    if let Some(wanted) = new.length {
        for end in &ends {
            check_sawn(geometry, &doc.model, &fits, *end, wanted)?;
        }
    }
    let (was, is) = &fits;
    say_held((&before, was), (&doc.model, is), &ends, &mut outcome.notes);
    is.say_issues(was, &doc.model, &mut outcome.notes);
    if is_changed {
        say_neighbours(&before, &doc.model, &mut outcome.notes);
    }
    let own: BTreeSet<ElementId> = ends.iter().map(|(id, _)| *id).collect();
    is.say_measures(was, &doc.model, &own, &mut outcome.notes);
    Ok(())
}
