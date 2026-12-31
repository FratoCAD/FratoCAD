//! Views that somebody adds to a plan that is kept: the parts from another side, a section at a place, a view that was
//! saved in the model.

use std::collections::BTreeSet;

use frato_command::CommandError;
use frato_drawing::{Direction, PlanInput, PlanPart, PlanView};
use frato_geom::{DVec3, Plane};
use frato_timber::ElementId;
use serde_json::Value;

use super::layout::{Layout, SetKind, direction_of, single, view_error};
use super::look::LookAsk;
use super::{Layers, Request, Scope, SectionAsk};
use crate::doc::Doc;
use crate::plan_marks::Own;

/// What the keys in [`Request::views`] begin with that ask for a side of the parts as they lie, not of the world.
const OWN: &str = "own:";
/// The same for a side of the world.
const AXES: &str = "axes:";

/// The sides from which the parts can be seen.
pub(crate) const SIDES: [&str; 6] = ["front", "back", "left", "right", "top", "isometric"];

impl Request {
    /// The cut of an added section or saved view, without drawing its parts.
    pub(crate) fn added_plane(&self) -> Option<Plane> {
        let ask = self.section.as_ref()?;
        let view = match &self.look {
            Some(look) => look.view(Some(ask), &[]).ok()?,
            None => {
                let toward = DVec3::from_array(ask.toward?);
                super::layout::section_view(toward, DVec3::from_array(ask.at), ask.depth).ok()?
            }
        };
        Some(view.cut?.plane)
    }

    /// The same parts from this side, one of [`SIDES`]. Beside views along the axes of the drawing it is one of them,
    /// so that they stay in line when the parts are turned.
    pub fn seen_from_side(&self, side: &str) -> Self {
        let is_of_axes = |key: &String| key.starts_with(AXES) || single(key).is_some();
        let is_along_axes = !self.views.is_empty() && self.views.iter().all(is_of_axes);
        let from = if is_along_axes { AXES } else { OWN };
        Self {
            views: vec![format!("{from}{side}")],
            ..self.without_views()
        }
    }

    /// The same parts cut at this place. Without a direction to the viewer one looks along them.
    pub fn cut_open(&self, at: DVec3, toward: Option<DVec3>, depth: Option<f64>) -> Self {
        Self {
            section: Some(SectionAsk {
                at: at.to_array(),
                toward: toward.map(|toward| toward.to_array()),
                depth,
                across: None,
            }),
            ..self.without_views()
        }
    }

    /// What a view of the model shows that was saved with this scene. None if the scene does not say from where.
    pub fn as_saved(&self, scene: &Value, shown: Vec<u64>) -> Option<Self> {
        let own = scene.get("look")?.as_object()?;
        let look = LookAsk::of(own.get("look")?.as_object()).ok()?;
        let depth = own.get("depth").and_then(Value::as_f64);
        let section = own.get("section").and_then(Value::as_object);
        let section = section.map(|map| SectionAsk::of_view(map, depth));
        Some(Self {
            scope: Scope::Ids(shown),
            stands: None,
            layers: Layers::All,
            look: Some(look),
            section: section.transpose().ok()?,
            ..self.without_views()
        })
    }

    /// Only the view with this key of all that it comes to.
    pub fn only(&self, key: &str) -> Self {
        Self {
            only: Some(key.to_owned()),
            ..self.clone()
        }
    }

    /// The same for other parts.
    pub fn of_parts(&self, ids: Vec<u64>) -> Self {
        Self {
            scope: Scope::Ids(ids),
            stands: None,
            ..self.clone()
        }
    }

    /// The same with other layers of a wall, as the parameter `layers` calls them.
    pub fn with_layers(&self, layers: &str) -> Self {
        let layers = match layers {
            "outside" => Layers::Outside,
            "inside" => Layers::Inside,
            "all" => Layers::All,
            _ => Layers::Framing,
        };
        Self {
            layers,
            ..self.clone()
        }
    }

    /// Shows the walls of a ground plan as they are built, or else as one body. False if they are so already.
    pub fn show_built(&mut self, is_built: bool) -> bool {
        let Some(ground) = self.ground.as_mut().filter(|own| own.closed == is_built) else {
            return false;
        };
        ground.closed = !is_built;
        true
    }

    /// Which layers it has, as the parameter `layers` calls them.
    pub fn layers_key(&self) -> &'static str {
        match self.layers {
            Layers::Framing => "framing",
            Layers::Outside => "outside",
            Layers::Inside => "inside",
            Layers::Cladding | Layers::All => "all",
        }
    }

    /// Whether the framing and the layers are all in it.
    pub fn has_all_layers(&self) -> bool {
        self.layers == Layers::All
    }

    /// The parts and nothing else.
    fn without_views(&self) -> Self {
        Self {
            views: Vec::new(),
            look: None,
            section: None,
            only: None,
            ground: None,
            permit: None,
            load: None,
            ..self.clone()
        }
    }

    /// Puts its section to another place.
    pub fn cut_at(&mut self, at: DVec3, toward: DVec3) {
        if let Some(own) = &mut self.section {
            own.at = at.to_array();
            own.toward = Some(toward.to_array());
        }
    }

    /// Leaves out the views that are not wanted. The one that is keeps the key it has among the others.
    pub(super) fn keep_only(&self, input: &mut PlanInput) {
        let Some(only) = &self.only else { return };
        let keys = input.keys();
        for (view, key) in input.views.iter_mut().zip(keys) {
            view.id = key;
        }
        input.views.retain(|view| view.id == *only);
    }
}

impl Layout {
    /// The view that a key asks for which begins with [`OWN`] or [`AXES`].
    pub(super) fn one(
        &self,
        key: &str,
        measured: &[usize],
        parts: &[PlanPart],
        owns: &[Own],
        german: bool,
    ) -> Result<PlanView, CommandError> {
        let wrong = || view_error("view");
        let along_axes = key.strip_prefix(AXES);
        let side = along_axes.or_else(|| key.strip_prefix(OWN));
        let side = side.ok_or_else(wrong)?;
        let world = single(side).filter(|_| SIDES.contains(&side));
        let world = world.ok_or_else(wrong)?;
        if world == Direction::Isometric {
            return Ok(PlanView::new(world).called(side));
        }
        // On the plan of a house each side has the dimensions that a house has there.
        if self.kind == SetKind::House {
            let all = self.set("house", measured, parts, owns)?;
            let own = all.into_iter().find(|view| view.direction == world);
            return Ok(own.unwrap_or_else(|| PlanView::new(world)).called(side));
        }
        if along_axes.is_some() {
            return Ok(PlanView::new(world).called(side));
        }
        let toward = self.toward(world.toward().ok_or_else(wrong)?, side);
        let view = PlanView::new(self.seen_from(toward, side)).called(side);
        // A direction of the world has its name from itself.
        let name = match (view.direction, side) {
            (Direction::Free { .. }, "front") => ("Front view", "Ansicht von vorn"),
            (Direction::Free { .. }, "back") => ("Rear view", "Ansicht von hinten"),
            (Direction::Free { .. }, "left") => ("View from the left", "Ansicht von links"),
            (Direction::Free { .. }, "right") => ("View from the right", "Ansicht von rechts"),
            (Direction::Free { .. }, _) => ("Top view", "Draufsicht"),
            _ => return Ok(view),
        };
        let name = if german { name.1 } else { name.0 };
        Ok(PlanView {
            name: name.to_owned(),
            ..view
        })
    }

    /// To the viewer who sees this side of the parts. `world` is that side of the world.
    fn toward(&self, world: DVec3, side: &str) -> DVec3 {
        // The sides of a floor are those that lie nearest to the ones of the world.
        if self.kind == SetKind::Floor {
            let across = DVec3::Z.cross(self.along);
            let ways = [self.along, across, -self.along, -across, DVec3::Z];
            let nearest = ways
                .into_iter()
                .max_by(|a, b| a.dot(world).total_cmp(&b.dot(world)));
            return nearest.unwrap_or(world);
        }
        match side {
            "front" => self.normal,
            "back" => -self.normal,
            "left" => -self.along,
            "right" => self.along,
            _ => DVec3::Z,
        }
    }

    /// The front and the back of an element of a roof stand as its slope goes up. From above a wall lies as its front
    /// shows it, whichever way it runs, so that both are in line.
    fn seen_from(&self, toward: DVec3, side: &str) -> Direction {
        if self.kind == SetKind::Slope && matches!(side, "front" | "back") {
            let up = self.up_the_slope();
            return Direction::Free { toward, up };
        }
        let up = DVec3::Z.cross(self.along);
        let is_of_wall = matches!(self.kind, SetKind::Wall | SetKind::Truss) && side == "top";
        if is_of_wall && up.dot(DVec3::Y) < 1.0 - 1e-9 {
            return Direction::Free { toward, up };
        }
        direction_of(toward)
    }
}

/// What of a wall is one of its layers, or not one of them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum OfWall {
    Framing,
    Outside,
    Inside,
}

impl Doc {
    /// The parts of walls, floors and roofs that belong to something else than this.
    pub(crate) fn other_layers(&self, wanted: OfWall) -> BTreeSet<u64> {
        let mut layers = BTreeSet::new();
        let mut others: BTreeSet<u64> = BTreeSet::new();
        for (id, side) in self.constructions.iter().flat_map(|c| c.cladding()) {
            layers.insert(id.0);
            let own = if side.inside {
                OfWall::Inside
            } else {
                OfWall::Outside
            };
            if own != wanted {
                others.insert(id.0);
            }
        }
        if wanted != OfWall::Framing {
            let all = self.model.elements().map(|(ElementId(id), _)| id);
            others.extend(all.filter(|id| !layers.contains(id)));
        }
        others
    }
}
