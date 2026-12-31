//! How much of a part there is, for everything that weighs: lists, assemblies, elements on slings, plans and files.
//! What no solid can be made of counts with what its closed surface encloses, or else with its raw timber, and who
//! asks names it: people lift by these weights.

use std::collections::BTreeSet;
use std::f64::consts::FRAC_PI_4;

use frato_command::Message;
use frato_geom::{Aabb, DVec3, Frame, Shape};
use frato_timber::{ElementId, Kind, Part, Section};

use crate::geometry::Evaluated;
use crate::lifting_points::both;
use crate::session::Session;
use crate::specs::t;

/// So many parts are named in one remark.
const MOST_NAMED: usize = 3;

/// The volume of a finished part, in mm3.
pub(crate) fn volume(part: &Part, done: &Evaluated) -> f64 {
    done.known_volume().unwrap_or_else(|| raw(part))
}

/// The volume of its raw timber, as the lists have it.
fn raw(part: &Part) -> f64 {
    let Kind::Body(body) = &part.kind else {
        return part.blank.volume();
    };
    let across = match body.section {
        Section::Rect { width, height } => width * height,
        Section::Round { diameter } => FRAC_PI_4 * diameter * diameter,
    };
    across * body.length
}

/// The box around a part without a solid as `place` sees it. `frame` is that of the element.
pub(crate) fn bounds(part: &Part, frame: &Frame, place: &Frame) -> Option<Aabb> {
    let Shape::Body { frame: own, brep } = &part.blank else {
        return None;
    };
    let place = frame.compose(own).ok()?.relative(place).ok()?;
    brep.seen_from(&place).ok()?.bounds()
}

/// The middle of a part without a solid, in the frame of the element.
pub(crate) fn middle(part: &Part, done: &Evaluated) -> Option<DVec3> {
    let of_box = || {
        let around = bounds(part, &Frame::WORLD, &Frame::WORLD)?;
        Some((around.min + around.max) / 2.0)
    };
    done.surface_middle().or_else(of_box)
}

impl Session {
    /// Those of these parts that no solid can be made of.
    pub(crate) fn without_solid(&self, parts: &BTreeSet<ElementId>) -> Vec<ElementId> {
        let found = self.with_engine(|engine| {
            let plan = engine.plan()?;
            let lacks = |id: &&ElementId| {
                let done = plan.part(**id).and_then(|own| engine.evaluated(&own.key));
                done.is_some_and(|done| !done.is_solid())
            };
            Some(parts.iter().filter(lacks).copied().collect())
        });
        found.flatten().unwrap_or_default()
    }

    /// That these parts have no solid, and what their weight comes from. `None` if there are none.
    pub(crate) fn weighed_without_solid(&self, parts: &[ElementId]) -> Option<Message> {
        let model = &self.history.state().model;
        let mut names: Vec<String> = Vec::new();
        names.extend(parts.iter().take(MOST_NAMED).map(|id| model.called(*id)));
        if names.is_empty() {
            return None;
        }
        if parts.len() > MOST_NAMED {
            names.push("…".to_owned());
        }
        let names = names.join(", ");
        let said = t(
            "no solid, weighed by surface or raw timber",
            "ohne Körper, Gewicht nach Oberfläche oder Rohling",
        );
        Some(both(|language| format!("{names}: {}", said.get(language))))
    }
}
