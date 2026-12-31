//! Where a plan goes that was just read: into the coordinates of its file if it fits the parts
//! there, otherwise beside them, or to the origin if the drawing is empty. The rule is in
//! `docs/specs/plans-underlay.md`.

use std::sync::Arc;

use frato_command::Message;
use frato_geom::Aabb;

use crate::plan_data::{Extent, Placement, PlanItem};
use crate::session::Session;

/// A plan no further from the parts than this (millimetres) is taken to belong where it is.
const NEAR: f64 = 10_000.0;
/// Between the parts and a plan that is laid beside them.
const GAP: f64 = 2_000.0;
/// A move by less than this is no news.
const FAR: f64 = 100_000.0;

/// What was decided for a plan.
pub(crate) struct Laid {
    pub placement: Placement,
    /// For the answer of the command: `file`, `plan`, `beside` or `origin`.
    pub place: &'static str,
    pub note: Option<Message>,
}

/// How far two boxes lie apart; 0 if they touch.
fn apart(a: Extent, b: Extent) -> f64 {
    let gap = |axis: fn([f64; 2]) -> f64| {
        let ahead = axis(b.0) - axis(a.1);
        let behind = axis(a.0) - axis(b.1);
        ahead.max(behind).max(0.0)
    };
    gap(|p| p[0]).hypot(gap(|p| p[1]))
}

/// 115 m or 285 km, in German and in English.
fn distance(mm: f64) -> [String; 2] {
    let metres = mm / 1000.0;
    if metres < 1000.0 {
        return [format!("{metres:.0} m"), format!("{metres:.0} m")];
    }
    let english = format!("{:.1} km", metres / 1000.0);
    [english.replace('.', ","), english]
}

/// What is in the drawing already.
#[derive(Default)]
pub(crate) struct Around<'a> {
    /// The parts, seen from above.
    pub parts: Option<Extent>,
    pub plans: &'a [Arc<PlanItem>],
}

impl Session {
    /// The box around the visible parts, seen from above; around all parts if none is visible.
    pub(crate) fn ground_of_parts(&self) -> Option<Extent> {
        let doc = self.history.state();
        let around = |hidden_too: bool| {
            let elements = doc.model.elements();
            let shown = elements.filter(|(id, _)| hidden_too || !self.visibility.is_hidden(*id));
            let boxes = shown.filter_map(|(_, element)| element.bounds());
            Aabb::around(boxes.flat_map(|b| [b.min, b.max]))
        };
        let parts = around(false).or_else(|| around(true))?;
        Some(([parts.min.x, parts.min.y], [parts.max.x, parts.max.y]))
    }
}

impl Around<'_> {
    /// The place on the ground for a plan that was just read and lies at `item.placement` with the
    /// coordinates the reader gave it. The views of a `sheet` have no place in the building.
    pub(crate) fn place(&self, item: &PlanItem, sheet: bool) -> Laid {
        let as_read = item.placement;
        let offset = item.offset();
        let in_file = Placement {
            shift: offset,
            ..as_read
        };
        let stay = |place| Laid {
            placement: as_read,
            place,
            note: None,
        };
        let Some(drawn) = item.shown_extent() else {
            return stay("file");
        };
        let far = in_file.around(drawn);
        let moved = offset != [0.0, 0.0];
        let parts = self.parts;
        if !sheet {
            let fits = parts.map_or(!moved, |parts| apart(far, parts) <= NEAR);
            if fits {
                return Laid {
                    placement: in_file,
                    ..stay("file")
                };
            }
            // Another plan from the same survey may have been moved before: they fit together.
            for other in self.plans.iter().rev() {
                let theirs = other.offset();
                if !moved || !other.placement.is_ground() || theirs == [0.0, 0.0] {
                    continue;
                }
                let mut placement = other.placement;
                placement.origin = as_read.origin;
                placement.shift =
                    placement.plane_of([offset[0] - theirs[0], offset[1] - theirs[1]]);
                let here = placement.around(drawn);
                let goal = parts.or_else(|| Some(other.placement.around(other.shown_extent()?)));
                if goal.is_some_and(|goal| apart(here, goal) <= NEAR) {
                    let name = &other.name;
                    return Laid {
                        placement,
                        place: "plan",
                        note: Some(Message::new(
                            format!(
                                "The plan was moved as far as the plan “{name}”, so that the two fit together."
                            ),
                            format!(
                                "Der Plan ist um dasselbe Stück verschoben wie der Plan „{name}“, damit beide zusammenpassen."
                            ),
                        )),
                    };
                }
            }
        }
        let Some(parts) = parts else {
            let away = apart(far, ([0.0, 0.0], [0.0, 0.0]));
            let [de, en] = distance(away);
            return Laid {
                note: (away > FAR).then(|| {
                    Message::new(
                        format!("The plan lay {en} away from the origin and now lies at the origin; its old place is kept with it."),
                        format!("Der Plan lag {de} vom Nullpunkt entfernt und liegt jetzt am Nullpunkt; seine alte Lage bleibt beim Plan gespeichert."),
                    )
                }),
                ..stay("origin")
            };
        };
        let here = as_read.around(drawn);
        let placement = Placement {
            shift: [
                (parts.1[0] + GAP - here.0[0]).ceil(),
                (parts.0[1] - here.0[1]).ceil(),
            ],
            ..as_read
        };
        let away = apart(far, parts);
        let [de, en] = distance(away);
        let (was_en, was_de) = if away > NEAR {
            (
                format!("lay {en} away from the parts and now lies to the right of them"),
                format!("lag {de} neben den Bauteilen und liegt jetzt rechts von ihnen"),
            )
        } else {
            (
                "lies to the right of the parts".to_owned(),
                "liegt rechts neben den Bauteilen".to_owned(),
            )
        };
        Laid {
            placement,
            place: "beside",
            note: Some(Message::new(
                format!(
                    "The plan {was_en}; “Move and turn plan” (planmove) brings it to its place, “Undo” takes it out again."
                ),
                format!(
                    "Der Plan {was_de}; mit „Plan verschieben und drehen“ (planschieben) kommt er an seinen Platz, mit „Rückgängig“ wieder heraus."
                ),
            )),
        }
    }
}
