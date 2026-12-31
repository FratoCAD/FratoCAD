//! Named points, checked on their own parts. A cut needs the incident edges
//! of the finished part. A hole needs just the joint, not even a mesh.

use super::{Anchor, On};
use crate::doc::Doc;
use crate::engine::{Engine, key_of};
use crate::plan_sheets::feature_part;
use crate::sheets::moved_mesh;
use crate::tied::Measured;
use frato_drawing::{Direction, PlanPart};
use frato_geom::DVec3;
use frato_materials::Filling;
use frato_timber::ElementId;
use std::collections::BTreeMap;

pub(super) struct Features<'a> {
    pub measured: Measured<'a>,
    doc: &'a Doc,
    engine: &'a Engine,
    parts: BTreeMap<ElementId, PlanPart>,
}

impl<'a> Features<'a> {
    pub fn new(doc: &'a Doc, engine: &'a Engine) -> Self {
        Self {
            doc,
            engine,
            measured: Measured::new(&doc.model),
            parts: BTreeMap::new(),
        }
    }

    fn part(&mut self, id: ElementId, edges: bool) -> Option<&PlanPart> {
        let part = self.measured.part(id)?;
        let plan = match self.parts.entry(id) {
            std::collections::btree_map::Entry::Occupied(own) => own.into_mut(),
            std::collections::btree_map::Entry::Vacant(slot) => {
                let element = self.doc.model.element(id)?;
                let (plan, _) = feature_part(part, element, Filling::Timber).ok()?;
                slot.insert(plan)
            }
        };
        if edges && plan.mesh.edges.is_empty() {
            let mesh = match self.engine.evaluated(&key_of(part)) {
                Some(done) => done.mesh.clone(),
                None => self.engine.geometry().evaluate(part).ok()?.mesh,
            };
            let start = part.extension.0;
            plan.mesh = if start == 0.0 {
                mesh
            } else {
                moved_mesh(&mesh, start).into()
            };
        }
        Some(plan)
    }

    /// The position and, for a circle, its diameter. Without a fixed direction
    /// the caller only checks presence; no number is printed from that position.
    pub fn at(
        &mut self,
        point: &Anchor,
        direction: Option<Direction>,
    ) -> Option<(DVec3, Option<f64>)> {
        let model = &self.doc.model;
        if let On::Crossing { crossing } = &**point {
            let [[a, b], [c, d]] = crossing.as_ref();
            let lines = [
                [a.now(model)?, b.now(model)?],
                [c.now(model)?, d.now(model)?],
            ];
            let Some(direction) = direction else {
                return Some((a.now(model)?, None));
            };
            let at = direction.crossing(lines)?;
            for (end, line) in [a, c].into_iter().zip(lines) {
                if !self.part(end.part()?, true)?.has_edge(direction, line) {
                    return None;
                }
            }
            return Some((at, None));
        }
        let id = point.parts().into_iter().next()?;
        match &**point {
            On::Cut { cut } => {
                let part = self.measured.part(id)?;
                let start = -part.extension.0;
                let ends = [start, start + part.gross_length()];
                Some((cut.on_part(model, self.part(id, true)?, ends)?, None))
            }
            On::Hole { hole } => {
                let circle =
                    hole.circle(self.part(id, false)?, direction.and_then(Direction::toward))?;
                Some((hole.point(circle, model).ok()?, Some(circle.diameter)))
            }
            _ => None,
        }
    }
}
