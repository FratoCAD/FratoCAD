//! What an energy adviser types where no layers say it: U-values, masses, neighbours and heated rooms. How they are kept
//! in the drawing and what of a file is taken. Specification: `docs/specs/building-envelope.md`, sections 3 to 5.

use std::ops::RangeInclusive;

use frato_command::{Message, plural};
use frato_timber::{ElementId, Kind};
use frato_wall::Neighbour;

use crate::doc::Doc;
use crate::recipe::Recipe;

/// W/(m²K).
pub(crate) const U_VALUES: RangeInclusive<f64> = 0.05..=10.0;
/// kg/m².
pub(crate) const MASSES: RangeInclusive<f64> = 0.0..=5000.0;

/// A place where a value may be kept, and the values that may stand there.
type Place<'a> = (&'a mut Option<f64>, &'static RangeInclusive<f64>);

/// Every place of a recipe for a number.
fn places(recipe: &mut Recipe) -> Vec<Place<'_>> {
    let mut all: Vec<Place<'_>> = Vec::new();
    match recipe {
        Recipe::Walls(plan) => {
            for wall in &mut plan.set.walls {
                all.extend([(&mut wall.u_value, &U_VALUES), (&mut wall.mass, &MASSES)]);
            }
            let openings = plan.set.openings.iter_mut();
            all.extend(openings.map(|own| (&mut own.u_value, &U_VALUES)));
        }
        Recipe::Roof(plan) => {
            all.extend([(&mut plan.u_value, &U_VALUES), (&mut plan.mass, &MASSES)]);
            let openings = plan.openings.iter_mut();
            all.extend(openings.map(|own| (&mut own.u_value, &U_VALUES)));
        }
        Recipe::Floor(plan) => {
            all.extend([(&mut plan.u_value, &U_VALUES), (&mut plan.mass, &MASSES)]);
        }
        _ => {}
    }
    all
}

/// Takes away what no value can be, and says how much.
fn clear<'a>(places: impl IntoIterator<Item = Place<'a>>) -> usize {
    let mut lost = 0;
    for (value, limits) in places {
        if value.is_some_and(|own| !limits.contains(&own)) {
            *value = None;
            lost += 1;
        }
    }
    lost
}

fn has_any(recipe: &Recipe) -> bool {
    match recipe {
        Recipe::Walls(plan) => {
            let mut walls = plan.set.walls.iter();
            walls.any(|own| own.u_value.or(own.mass).is_some() || own.neighbour.is_some())
                || plan.set.openings.iter().any(|own| own.u_value.is_some())
        }
        Recipe::Roof(plan) => {
            plan.u_value.or(plan.mass).is_some()
                || plan.openings.iter().any(|own| own.u_value.is_some())
        }
        Recipe::Floor(plan) => plan.u_value.or(plan.mass).is_some() || plan.neighbour.is_some(),
        _ => false,
    }
}

impl Doc {
    /// Whether anything of this is in the drawing.
    pub fn has_typed(&self) -> bool {
        self.rooms.iter().any(|own| own.heated.is_some())
            || self.constructions.count(has_any) > 0
            || self
                .model
                .elements()
                .any(|(_, own)| own.u_value.or(own.mass).is_some())
    }

    /// Leaves out what a file says and cannot be; `lost` values were left out before. The parts stay.
    pub fn check_typed(&mut self, mut lost: usize) -> Option<Message> {
        let has_chimney_value = self.constructions.iter().any(|own| {
            matches!(&own.recipe, Recipe::Roof(plan) if plan.openings.iter().any(|opening| {
                opening.kind == frato_roof::OpeningKind::Chimney && opening.u_value.is_some()
            }))
        });
        lost += self.constructions.clear_rules(|recipe| {
            let mut own = clear(places(recipe));
            if let Recipe::Roof(plan) = recipe {
                for opening in &mut plan.openings {
                    if opening.kind == frato_roof::OpeningKind::Chimney
                        && opening.u_value.take().is_some()
                    {
                        own += 1;
                    }
                }
            }
            if let Recipe::Floor(plan) = recipe
                && plan.neighbour.is_some_and(|own| own != Neighbour::Ground)
            {
                plan.neighbour = None;
                own += 1;
            }
            if let Recipe::Walls(plan) = recipe {
                for wall in &mut plan.set.walls {
                    if wall.neighbour == Some(Neighbour::Unknown) {
                        wall.neighbour = None;
                        own += 1;
                    }
                }
            }
            own
        });
        // A beam or a panel has none, whatever the file says.
        let typed = self.model.elements();
        let typed = typed.filter(|(_, own)| own.u_value.or(own.mass).is_some());
        let typed: Vec<ElementId> = typed.map(|(id, _)| id).collect();
        for id in typed {
            let Some(mut own) = self.model.element(id).cloned() else {
                continue;
            };
            let before = lost;
            if matches!(own.kind, Kind::Body(_)) {
                lost += clear([(&mut own.u_value, &U_VALUES), (&mut own.mass, &MASSES)]);
            } else {
                let both = [own.u_value.take(), own.mass.take()];
                lost += both.iter().flatten().count();
            }
            if lost > before {
                // Nothing of its shape changes, so nothing can refuse it.
                let _ = self.model.replace_element(id, own);
            }
        }
        (lost > 0).then(|| {
            let mut note = Message::new(
                format!(
                    "{lost} {} for energy advice in the file could not be used and {} left out.",
                    plural(lost, "value", "values"),
                    plural(lost, "was", "were")
                ),
                format!(
                    "{lost} {} für die Energieberatung in der Datei {} unbrauchbar und {} weggelassen.",
                    plural(lost, "Angabe", "Angaben"),
                    plural(lost, "war", "waren"),
                    plural(lost, "wurde", "wurden")
                ),
            );
            if has_chimney_value {
                note.en += " A chimney cannot carry a window U-value.";
                note.de += " Ein Schornstein kann keinen Fenster-U-Wert haben.";
            }
            note
        })
    }
}
