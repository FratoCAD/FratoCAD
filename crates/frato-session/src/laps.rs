//! Whether a drawing says that layers inside of the framing lap over the joints of elements or of storeys, which older
//! programs would lose. Specification: `docs/specs/details.md`, section 2a, and `docs/specs/floor.md`, section 7.

use frato_wall::{Details, StoreyLap};

use crate::detail_groups::Group;
use crate::doc::Doc;
use crate::recipe::Recipe;

fn says(details: &Details) -> bool {
    let joint = details.joint.as_ref();
    joint.is_some_and(|joint| joint.sheet_lap_inside != 0.0)
}

/// Whether a detail of the group says so.
pub(crate) fn laps_inside(group: &Group) -> bool {
    group.details.iter().any(|own| says(&own.details))
}

impl Doc {
    pub fn has_inner_laps(&self) -> bool {
        let walls = self
            .constructions
            .iter()
            .filter_map(|own| match &own.recipe {
                Recipe::Walls(plan) => Some(&plan.set.walls),
                _ => None,
            });
        let mut walls = walls.flatten();
        walls.any(|wall| {
            let chosen = wall.joint_detail.as_ref();
            wall.storey_lap != StoreyLap::default()
                || says(&wall.details)
                || chosen.is_some_and(|own| says(&own.details))
        }) || self.details.groups.iter().any(laps_inside)
    }
}
