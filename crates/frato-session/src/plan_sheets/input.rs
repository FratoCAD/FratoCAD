//! What a plan is drawn from: the parts of its scope, the grid and the marks.

use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;

use frato_command::{CommandError, Message, plural};
use frato_drawing::{
    Blank, Direction, DrawingError, Feature, GridLine, PartState, PlanInput, PlanPart, PlanView,
    Shows,
};
use frato_geom::{Aabb, DVec3, Frame, Mesh, Plane};
use frato_lists::Unweighed;
use frato_materials::Filling;
use frato_timber::{Element, ElementId, Part};

use super::boards::{FEWEST, Laid, said_left_out};
use super::coverage::{said_askew, without_storey};
use super::layout::{Layout, SetKind, analyse_as, section_view, single, view_error};
use super::stands::said_gone;
use super::{Layers, Request, Scope, SectionAsk, gives_dimensions};
use crate::building::{fastener_state, state_of};
use crate::commands::{busy, geometry_error, refused};
use crate::constructions::Side;
use crate::doc::{Doc, PRODUCTION};
use crate::drawings::fasteners::{planned, planned_hole};
use crate::element_numbers::legend;
use crate::engine::PlannedPart;
use crate::hardware::Hole;
use crate::lifting_points::{experimental, spots_by_hand};
use crate::lists::without_weight;
use crate::permit::Shared;
use crate::plan_marks::{Kind, Own, stands_askew};
use crate::recipe::Recipe;
use crate::session::Session;
use crate::sheets::{blank_of, drawing_message, maker_of, moved_mesh};
use crate::storey_names::Levels;
use crate::window_plan::{WindowPlan, density_in_window};
use crate::window_sheet::WindowSheet;
use crate::wood;

fn unreadable(error: DrawingError) -> CommandError {
    CommandError::Refused(drawing_message(&error))
}

impl Scope {
    /// Also used for the old storey of a plan, without opening the old document.
    pub(crate) fn parts_in(&self, doc: &Doc) -> BTreeSet<ElementId> {
        let bought = doc.bought();
        let ids: BTreeSet<ElementId> = match self {
            Scope::All => doc.model.elements().map(|(id, _)| id).collect(),
            Scope::Ids(ids) => ids.iter().map(|id| ElementId(*id)).collect(),
            Scope::Assembly(id) => doc.assemblies.leaves(*id),
            Scope::Element(key) => doc
                .pieces()
                .find(|(_, element)| &element.key == key)
                .map(|piece| doc.parts_of(piece))
                .unwrap_or_default(),
            Scope::Construction(id) => doc
                .constructions
                .iter()
                .filter(|c| c.id == *id)
                .flat_map(|c| c.parts().map(|(_, element)| element))
                .collect(),
            Scope::Group(name) => doc
                .model
                .elements()
                .filter(|(_, element)| &element.attributes.group == name)
                .map(|(id, _)| id)
                .collect(),
            Scope::Storey(name) => doc
                .model
                .elements()
                .filter(|(_, element)| &element.attributes.storey == name)
                .map(|(id, _)| id)
                .collect(),
            Scope::Level(wanted) => {
                let levels = Levels::of(doc);
                let elements = doc.model.elements();
                let own = elements.filter(|(id, element)| levels.is_in(*wanted, *id, element));
                own.map(|(id, _)| id).collect()
            }
            Scope::Part(id) => BTreeSet::from([ElementId(*id)]),
            Scope::NoStorey => {
                let apart = without_storey(doc);
                let apart: BTreeSet<ElementId> = doc
                    .constructions
                    .iter()
                    .filter(|c| apart.contains(&c.id))
                    .flat_map(|c| c.parts().map(|(_, element)| element))
                    .collect();
                doc.model
                    .elements()
                    .filter(|(id, element)| {
                        element.attributes.storey.is_empty() && !apart.contains(id)
                    })
                    .map(|(id, _)| id)
                    .collect()
            }
        };
        let built = ids.into_iter().filter(|id| doc.is_built(*id, &bought));
        built.collect()
    }
}

impl Request {
    /// Only views whose direction does not depend on laying out the parts.
    pub(crate) fn fixed_direction(&self, view: &str) -> Option<Direction> {
        let has_set = self.views.iter().any(|name| single(name).is_none());
        let key = if has_set {
            view.strip_prefix("single-")?
        } else {
            view
        };
        single(key).filter(|_| self.views.iter().any(|name| name == key))
    }

    /// On which side of its wall each sheet, batten and the like lies, and the same of the boards laid one by one that
    /// go with them on this plan.
    fn sides(
        &self,
        doc: &Doc,
        ids: &BTreeSet<ElementId>,
        laid: &[Laid],
    ) -> (HashMap<ElementId, Side>, HashMap<ElementId, Side>) {
        let by_hand = as_layers(self, ids, laid);
        let all = doc.constructions.iter();
        let mut sides: HashMap<ElementId, Side> = all.flat_map(|c| c.cladding()).collect();
        sides.extend(&by_hand);
        (sides, by_hand)
    }

    /// What can hold a view during an edit. The document knows the built layers, but the
    /// arrangement of boards laid one by one is only known when the plan is drawn.
    pub(crate) fn parts_to_hold(&self, doc: &Doc) -> BTreeSet<ElementId> {
        let ids = self.scope.parts_in(doc);
        if self.layers == Layers::All || ids.is_empty() {
            return ids;
        }
        let (sides, _) = self.sides(doc, &ids, &[]);
        self.by_layer(doc, ids, &sides).0
    }

    fn by_layer(
        &self,
        doc: &Doc,
        ids: BTreeSet<ElementId>,
        sides: &HashMap<ElementId, Side>,
    ) -> (BTreeSet<ElementId>, BTreeSet<ElementId>) {
        let units = doc.constructions.units();
        let is_of_window = |id: &ElementId| units.get(id).is_some_and(|own| own.0 == "window");
        // The timbers of a house are drawn without the windows in it.
        let only_windows = ids.iter().all(is_of_window);
        let is_wanted = |id: &ElementId| match (self.layers, sides.get(id)) {
            (Layers::All, _) => true,
            (Layers::Framing, side) => side.is_none() && (only_windows || !is_of_window(id)),
            (Layers::Cladding, side) => side.is_some(),
            (Layers::Inside, side) => side.is_some_and(|side| side.inside),
            (Layers::Outside, side) => side.is_some_and(|side| !side.inside),
        };
        ids.into_iter().partition(is_wanted)
    }
}

impl Session {
    /// The parts a scope names that are there in the building.
    pub(crate) fn plan_scope(&self, scope: &Scope) -> BTreeSet<ElementId> {
        scope.parts_in(self.history.state())
    }

    /// The parts a plan draws, and those of the same scope that its choice of layers leaves out.
    pub(super) fn wanted_parts(
        &self,
        request: &Request,
        laid: &[Laid],
    ) -> (BTreeSet<ElementId>, BTreeSet<ElementId>) {
        let doc = self.history.state();
        let ids = self.plan_scope(&request.scope);
        let (sides, _) = request.sides(doc, &ids, laid);
        request.by_layer(doc, ids, &sides)
    }

    /// The building grid of the aids as upright planes.
    pub(crate) fn plan_grid(&self) -> Vec<GridLine> {
        let mut lines = Vec::new();
        let doc = self.history.state();
        for aid in doc.aids.views(&doc.model) {
            if aid.kind != "grid" {
                continue;
            }
            for (name, ends) in aid.labels.iter().zip(aid.points.chunks(2)) {
                let [from, to] = ends else { continue };
                let (from, to) = (DVec3::from_array(*from), DVec3::from_array(*to));
                let Some(normal) = (to - from).cross(DVec3::Z).try_normalize() else {
                    continue;
                };
                if let Ok(plane) = Plane::new(from, normal) {
                    lines.push(GridLine {
                        name: name.clone(),
                        plane,
                    });
                }
            }
        }
        lines
    }

    /// An element as a plan takes it, with its volume; none if it could not be built.
    pub(crate) fn plan_part(
        &self,
        planned: &PlannedPart,
        element: &Element,
        with_mesh: bool,
    ) -> Result<Option<(PlanPart, f64)>, CommandError> {
        let done = self.with_engine(|engine| {
            let done = engine.evaluated(&planned.key).cloned()?;
            Some((done, engine.finished_length(planned)))
        });
        let Some((done, length)) = done.flatten() else {
            return Ok(None);
        };
        let filling = self.materials.look(&element.attributes.material).filling;
        let (mut part, start) = feature_part(&planned.part, element, filling)?;
        part.length = length;
        let part_number = self.history.state().number(PRODUCTION, planned.id);
        part.part_number = part_number.map(|n| n.to_string()).unwrap_or_default();
        if with_mesh {
            part.mesh = if start == 0.0 {
                Arc::clone(&done.mesh)
            } else {
                Arc::new(moved_mesh(&done.mesh, start))
            };
        }
        Ok(Some((part, wood::volume(&planned.part, &done))))
    }

    /// Draws up the plan: parts, views, grid and weight, with what is worth telling the user.
    pub(super) fn plan_input(
        &self,
        request: &Request,
        shared: &Shared,
    ) -> Result<(PlanInput, Vec<Message>, SetKind), CommandError> {
        let slab = request
            .look
            .as_ref()
            .zip(
                request
                    .section
                    .as_ref()
                    .filter(|section| section.depth.is_some()),
            )
            .map(|(look, section)| look.cut_only(section))
            .transpose()?;
        // The check of a saved slab needs the same membership as the drawing.
        let with_mesh = shared.with_mesh || slab.is_some();
        let plan = self
            .with_engine(|engine| {
                if request.ground.is_some()
                    && request.permit.is_none()
                    && request.load.is_none()
                    && !matches!(request.scope, Scope::Part(_))
                {
                    engine.wait_for_plan();
                    if !engine.plan_is_current() {
                        return None;
                    }
                } else if !engine.wait_for_parts_within(std::time::Duration::MAX) {
                    return None;
                }
                engine.plan().cloned()
            })
            .flatten()
            .ok_or_else(busy)?;
        if let Scope::Part(id) = request.scope {
            let input = self.part_input(id, shared)?;
            return Ok((input, Vec::new(), SetKind::House));
        }
        if let Some(ask) = request.load {
            let (input, notes) = self.load_input(request, ask, shared)?;
            return Ok((input, notes, SetKind::House));
        }
        let doc = self.history.state();
        let mut through_cut = BTreeSet::new();
        let staged = match (&request.permit, &request.ground) {
            (Some(ask), _) => Some((
                ask.stage,
                self.permit_input(&plan, request, ask, shared, &mut through_cut)?,
            )),
            (_, Some(ask)) => Some((
                ask.stage,
                self.ground_input(&plan, request, ask, with_mesh, &mut through_cut)?,
            )),
            _ => None,
        };
        if let Some((stage, (input, mut notes))) = staged {
            if !stage.is_change() && !doc.building.is_empty() {
                let mut scope = request.scope.parts_in(doc);
                scope.extend(through_cut);
                let which = if stage == crate::building::Stage::Before {
                    "plan_before"
                } else {
                    "plan_after"
                };
                notes.extend(doc.output(which, scope).1);
            }
            return Ok((input, notes, SetKind::House));
        }
        let laid = self.laid_boards(&plan);
        let ids = self.plan_scope(&request.scope);
        let (sides, by_hand) = request.sides(doc, &ids, &laid);
        let owners = doc.constructions.owners();
        let windows = doc.constructions.iter().filter_map(|c| match &c.recipe {
            Recipe::Window(window) => Some((c.id, window.as_ref())),
            _ => None,
        });
        let windows: HashMap<u64, &WindowPlan> = windows.collect();
        let is_of_window = |id: &ElementId| {
            let owner = owners.get(id);
            owner.is_some_and(|(construction, _)| windows.contains_key(construction))
        };
        let (ids, left_out) = request.by_layer(doc, ids, &sides);
        let whole = request.section.is_none().then(|| &ids | &left_out);
        let bought = doc.bought();
        // A kept plan is laid out for what it stands on as long as that is there.
        let units = doc.constructions.units();
        let ground = request.stands.as_ref().map(|own| own.among(&ids, &units));
        let is_gone = ground.as_ref().is_some_and(BTreeSet::is_empty);
        let stands = request.stands.as_ref().filter(|_| !is_gone);
        let settled = stands.map(|own| own.kind);
        let ground = ground.filter(|own| !own.is_empty() && own.len() < ids.len());
        let laid_by = ground.as_ref().unwrap_or(&ids);
        let own: BTreeSet<Option<u64>> = laid_by
            .iter()
            .map(|id| owners.get(id).map(|(construction, _)| *construction))
            .collect();
        let one = own.first().copied().flatten().filter(|_| own.len() == 1);
        let stair = doc.constructions.iter().find_map(|c| match &c.recipe {
            Recipe::Stair(stair) if Some(c.id) == one => stair.output().ok(),
            _ => None,
        });
        let railing = doc.constructions.iter().find_map(|c| match &c.recipe {
            Recipe::Railing(railing) if Some(c.id) == one => railing.edge.longest_side(),
            _ => None,
        });
        // What the element weighs whose sheet this is, whatever layers of it are drawn, and how it hangs if it is carried.
        let element = whole.and_then(|whole| self.element_of(&whole));
        let balance = element.and_then(|piece| self.weighed_or_why(piece).ok());
        let (mut balance, no_weight) = match balance {
            Some(Err(none)) => (None, Some(none)),
            balance => (balance.and_then(Result::ok), None),
        };
        // The printer limits each remark separately. Keep the extra parts off
        // the line with the load limit, even on a sheet with no lifting points.
        let loose = balance.as_mut().and_then(|own| own.loose.take());
        // The sheet of an assembly goes with it to the crane: it has the points that the list has.
        let is_own = matches!(request.scope, Scope::Element(_) | Scope::Assembly(_));
        let is_carried = element.is_some_and(|(_, element)| element.is_carried || is_own);
        let hung = balance.as_ref().filter(|_| is_carried);
        // Points that somebody put stay, without loads.
        let put =
            (no_weight.as_ref()).and(element.filter(|(_, own)| own.is_carried && !own.is_unsure));
        let put = put.map(|piece| self.put_by_hand(piece)).unwrap_or_default();
        let mut notes: Vec<Message> = is_gone.then(said_gone).into_iter().collect();
        let boards = left_out.iter().filter(|id| by_hand.contains_key(id));
        let boards = boards.count();
        if boards > 0 && request.layers == Layers::Framing {
            notes.push(said_left_out(boards));
        }
        let (mut parts, mut unbuilt, mut unnumbered) = (Vec::new(), 0usize, 0usize);
        let (mut weight, mut unweighed) = (0.0, Unweighed::default());
        let mut present = BTreeSet::new();
        let mut measured: Vec<usize> = Vec::new();
        let mut owns: Vec<Own> = Vec::new();
        let mut drawn: HashMap<ElementId, usize> = HashMap::new();
        let keys: HashMap<ElementId, &str> = doc
            .constructions
            .iter()
            .flat_map(|c| c.part_keys().map(|(key, element)| (element, key)))
            .collect();
        let marks = doc.part_marks();
        for id in &ids {
            let (Some(planned), Some(element)) = (plan.part(*id), doc.model.element(*id)) else {
                continue;
            };
            // House dimensions use the finished edges to find shoulders (Own::of).
            // Checking the print needs those edges just as much as drawing it.
            let Some((mut part, volume)) = self.plan_part(planned, element, true)? else {
                unbuilt += 1;
                continue;
            };
            if let Some(slab) = &slab
                && !slab.keeps_part(&part).map_err(unreadable)?
            {
                continue;
            }
            part.state = if bought.contains(id) {
                PartState::Bought
            } else {
                state_of(marks.get(id).copied())
            };
            // What the joiner brings has no number.
            unnumbered += usize::from(part.part_number.is_empty() && !bought.contains(id));
            let material = &element.attributes.material;
            // The same as at the crane.
            let density = match is_of_window(id) {
                true => density_in_window(&self.materials, material),
                false => self.materials.weigh(material),
            };
            match density {
                Some(density) => weight += density * volume * 1e-9,
                None => unweighed.look_at(&self.materials, id.0, material, 1),
            }
            present.insert(*id);
            if gives_dimensions(keys.get(id).copied()) {
                measured.push(parts.len());
            }
            drawn.insert(*id, parts.len());
            owns.push(Own::of(keys.get(id).copied(), &part));
            parts.push(part);
        }
        let layers = drawn_layers(&laid, &drawn, &mut owns);
        // What belongs to it and is not drawn. The window comes with its own weight from the joiner.
        let (mut undrawn, mut unweighed_undrawn) = (0.0, Unweighed::default());
        for id in left_out.iter().filter(|id| !bought.contains(id)) {
            let (Some(planned), Some(element)) = (plan.part(*id), doc.model.element(*id)) else {
                continue;
            };
            let volume = self.with_engine(|engine| {
                let done = engine.evaluated(&planned.key)?;
                Some(wood::volume(&planned.part, done))
            });
            let material = &element.attributes.material;
            let density = self.materials.weigh(material).unwrap_or(0.0);
            undrawn += density * volume.flatten().unwrap_or(0.0) * 1e-9;
            unweighed_undrawn.look_at(&self.materials, id.0, material, 1);
        }
        if parts.is_empty() {
            return Err(refused(
                "There is no production part to draw.",
                "Es gibt kein Teil zum Zeichnen.",
            ));
        }
        let slope = match (settled, &ground) {
            (Some(SetKind::Slope), Some(ground)) => self.slope_under(ground),
            _ => element.and_then(|(_, element)| element.slope),
        };
        // Only the sheet of one whole element is measured along that. `element` is there if all parts are of it.
        let own_frame = match &slope {
            Some(slope) => Some(slope.frame),
            None => element.and_then(|(_, element)| element.hang.frame().ok()),
        };
        let is_inside = request.layers == Layers::Inside;
        let of_ground = |own: &BTreeSet<ElementId>| -> Vec<PlanPart> {
            let own = parts
                .iter()
                .filter(|part| own.contains(&ElementId(part.id)));
            own.cloned().collect()
        };
        // None of them may be in the slab or be built.
        let of_ground = ground.as_ref().map(of_ground);
        let of_ground = of_ground.filter(|own| !own.is_empty());
        let lying = of_ground.as_deref().unwrap_or(&parts);
        let layout = match &slope {
            Some(slope) => Layout::on_slope(&slope.frame, lying, is_inside),
            None => analyse_as(settled, lying, one.is_some()),
        };
        let mut layout = layout.ok_or_else(|| view_error("set of parts"))?;
        // The layers of one side are seen from that side.
        let seen_from = match request.layers {
            Layers::Outside => Some(1.0),
            Layers::Inside => Some(-1.0),
            _ => None,
        };
        let cladding = ids.iter().find_map(|id| Some((id, sides.get(id)?)));
        let outward = cladding.map(|(_, side)| side.outward);
        // Boards laid by hand on a frame are no wall.
        let is_upright = layout.kind == SetKind::Wall
            || layout.kind == SetKind::Truss
                && cladding.is_some_and(|(id, _)| by_hand.contains_key(id));
        if let (Some(from), Some(outward), true) = (seen_from, outward, is_upright)
            && layout.normal.dot(outward) * from < 0.0
        {
            layout.normal = -layout.normal;
        }
        if let Some(stair) = &stair {
            layout = Layout::of_stair(&stair.flights, layout);
        }
        if let Some((along, away)) = railing {
            layout = Layout::of_railing(along, away, layout);
        }
        let is_auto = request.views.iter().any(|view| view == "auto");
        let window = one.and_then(|one| windows.get(&one)).filter(|_| is_auto);
        let window = window.map(|window| {
            layout.kind = SetKind::Window;
            let sheet = WindowSheet::of(window, request.german);
            Ok((sheet.map_err(CommandError::Refused)?, window.opening))
        });
        let window: Option<(WindowSheet, Option<u32>)> = window.transpose()?;
        let mut views: Vec<PlanView> = Vec::new();
        // What a view is called comes from its entry here alone, never from which others there are just now: changes by
        // hand hang on it.
        let has_set = request.views.iter().any(|view| single(view).is_none());
        let mut sets = 0;
        for key in &request.views {
            if let Some(direction) = single(key) {
                let beside = if has_set { "single-" } else { "" };
                views.push(PlanView::new(direction).called(&format!("{beside}{key}")));
                continue;
            }
            let of_set = match (key.as_str(), &window) {
                ("auto", Some((window, _))) => window.views()?,
                ("auto" | "truss" | "wall" | "floor" | "house", _) => {
                    layout.set(key, &measured, &parts, &owns)?
                }
                (other, _) => vec![layout.one(other, &measured, &parts, &owns, request.german)?],
            };
            sets += 1;
            views.extend(of_set.into_iter().map(|view| {
                let name = format!("set{sets}-{}", view.id);
                if sets == 1 { view } else { view.called(&name) }
            }));
        }
        if let Some(look) = &request.look {
            views.push(look.view(request.section.as_ref(), &parts)?);
        } else if let Some(ask) = &request.section {
            let toward = ask.toward.map_or(layout.along, DVec3::from_array);
            let own = section_view(toward, DVec3::from_array(ask.at), ask.depth)?;
            views.push(own.called("cut"));
        }
        if request.bores {
            let slotted = present.iter().filter(|id| {
                plan.part(**id).is_some_and(|part| {
                    part.part
                        .cuts
                        .iter()
                        .any(|cut| crate::exchange::slotted_hole(&doc.model, cut))
                })
            });
            let count = slotted.count();
            if count > 0 {
                notes.push(Message::new(
                    format!("Slotted holes are drawn without dimensions. Parts affected: {count}."),
                    format!("Langlöcher sind ohne Maße gezeichnet. Betroffene Teile: {count}."),
                ));
            }
        }
        // An isometric view has no dimensions, and the overview of a house with walls has places of its own.
        let walls = owns.iter().any(|own| own.kind == Kind::BottomPlate);
        let is_for_house = |view: &PlanView| walls && view.marks.is_some();
        let has_bores =
            |view: &PlanView| view.direction != Direction::Isometric && !is_for_house(view);
        let bores = parts.iter().flat_map(|part| {
            part.features.iter().filter_map(|feature| match feature {
                Feature::Bore {
                    direction, depth, ..
                } => Some((part.frame.vector_to_world(*direction), depth.is_some())),
                _ => None,
            })
        });
        let bores: Vec<(DVec3, bool)> = bores.collect();
        // Only a view along its axis dimensions a bore, a blind one from the side it was drilled from. A cut can open that.
        let shows_one = |view: &PlanView| {
            let is_opened = view.cut.is_some() || !view.bounds.is_empty();
            view.direction.toward().is_some_and(|toward| {
                bores.iter().any(|(axis, is_blind)| {
                    let into = axis.dot(toward);
                    let is_from_here = into < 0.0 || !is_blind || is_opened;
                    into.abs() > 1.0 - 1e-9 && is_from_here
                })
            })
        };
        let is_shown = views.iter().any(|view| has_bores(view) && shows_one(view));
        if request.bores && !bores.is_empty() && !is_shown {
            notes.push(if !shows_one(&PlanView::new(Direction::Front)) {
                Message::new(
                    "The bores have no dimensions: no view on the sheet looks straight into one.",
                    "Die Bohrungen sind nicht bemaßt: Keine Ansicht auf dem Blatt blickt gerade in eine hinein.",
                )
            } else if views.iter().any(is_for_house) {
                Message::new(
                    "The bores have no dimensions: the overview of a house with walls has those of the house only. A single view such as views=front has them, and so have the plans of the walls.",
                    "Die Bohrungen sind nicht bemaßt: Die Übersicht eines Hauses mit Wänden hat nur die Maße des Hauses. Eine einzelne Ansicht wie ansichten=front hat sie, ebenso die Pläne der Wände.",
                )
            } else if views.iter().any(has_bores) {
                Message::new(
                    "The bores have no dimensions: no view on the sheet looks straight into one. The view views=front has them.",
                    "Die Bohrungen sind nicht bemaßt: Keine Ansicht auf dem Blatt blickt gerade in eine hinein. Die Ansicht ansichten=front hat sie.",
                )
            } else {
                Message::new(
                    "The bores have no dimensions: an isometric view has none. A straight view such as views=front has them.",
                    "Die Bohrungen sind nicht bemaßt: Eine Isometrie hat keine Maße. Eine gerade Ansicht wie ansichten=front hat sie.",
                )
            });
        }
        // Bolts, screws and plates give no places to the dimensions; nobody measures their heads.
        let timbers: Vec<usize> = (0..parts.len()).collect();
        let is_chosen = views.iter().any(|view| view.marks.is_some());
        let shortened = is_chosen && stands_askew(&parts, &owns);
        if shortened {
            notes.push(said_askew());
        }
        for view in &mut views {
            view.hidden = request.hidden;
            view.layers.clone_from(&layers);
            view.bores = (request.bores && !is_for_house(view)).then(|| timbers.clone());
            if view.measured.is_none() {
                view.measured = Some(timbers.clone());
            }
        }
        if let Some((window, Some(opening))) = &window {
            let wall = doc.constructions.iter().find_map(|c| match &c.recipe {
                Recipe::Walls(walls) => {
                    let mut openings = walls.set.openings.iter();
                    let own = openings.find(|own| own.id.0 == *opening)?;
                    Some((c.id, own.wall.0))
                }
                _ => None,
            });
            let of_wall = plan.parts.iter().filter(|planned| {
                let owner = owners.get(&planned.id).copied();
                owner.is_some() && owner == wall
            });
            let of_wall: Vec<(Frame, Filling, Arc<Part>)> = of_wall
                .filter_map(|planned| {
                    let element = doc.model.element(planned.id)?;
                    let look = self.materials.look(&element.attributes.material);
                    Some((element.frame, look.filling, Arc::clone(&planned.part)))
                })
                .collect();
            let geometry = self.with_engine(|engine| Arc::clone(engine.geometry()));
            let geometry = geometry.as_deref().filter(|_| with_mesh);
            parts.extend(window.around(&of_wall, geometry)?);
        }
        // Bolts, screws, dowels and plates through the parts go in with their mesh, without number.
        let mut shared: HashMap<usize, (DVec3, Arc<Mesh>)> = HashMap::new();
        let says_fasteners = !request.fasteners.is_plain();
        let mut fasteners = Vec::new();
        for item in &plan.fasteners {
            if !item
                .elements
                .iter()
                .any(|id| present.contains(&ElementId(*id)))
            {
                continue;
            }
            let key = Arc::as_ptr(&item.mesh) as usize;
            let (low, mesh) = match shared.get(&key) {
                Some(found) => found.clone(),
                None => {
                    let Some(bounds) = Aabb::around(item.mesh.positions.iter().copied()) else {
                        continue;
                    };
                    let moved = Arc::new(Mesh {
                        positions: item
                            .mesh
                            .positions
                            .iter()
                            .map(|p| *p - bounds.min)
                            .collect(),
                        normals: item.mesh.normals.clone(),
                        triangles: item.mesh.triangles.clone(),
                        triangle_faces: item.mesh.triangle_faces.clone(),
                        edges: item
                            .mesh
                            .edges
                            .iter()
                            .map(|line| line.iter().map(|p| *p - bounds.min).collect())
                            .collect(),
                    });
                    shared.insert(key, (bounds.min, Arc::clone(&moved)));
                    (bounds.min, moved)
                }
            };
            let Some(bounds) = Aabb::around(mesh.positions.iter().copied()) else {
                continue;
            };
            let size = bounds.max - bounds.min;
            let Ok(frame) = item.frame.moved(item.frame.vector_to_world(low)) else {
                continue;
            };
            let Some(piece) = item.pieces.first() else {
                continue;
            };
            let language = request.language();
            let part = PlanPart {
                id: 0,
                part_number: String::new(),
                name: piece.article.title(language).to_owned(),
                size: piece.article.measures_on_paper(language),
                length: None,
                material: String::new(),
                filling: Filling::Metal,
                group: String::new(),
                remark: piece.article.note(language),
                frame,
                blank: Blank::Rect {
                    length: size.x,
                    width: size.y,
                    height: size.z,
                },
                mesh,
                features: Vec::new(),
                made_by: Vec::new(),
                around: false,
                state: fastener_state(&marks, &item.elements),
            };
            // A bolt can lie beside a box that its timber reaches into.
            if let Some(slab) = &slab
                && !slab.keeps_part(&part).map_err(unreadable)?
            {
                continue;
            }
            if says_fasteners {
                fasteners.extend(planned(item, parts.len(), language));
            }
            parts.push(part);
        }
        if says_fasteners {
            let is_there = |hole: &&Hole| {
                let mut ids = hole.elements.iter();
                ids.any(|id| present.contains(&ElementId(*id)))
            };
            let holes = plan.holes.iter().filter(is_there);
            fasteners.extend(holes.map(|hole| planned_hole(hole, request.language())));
        }
        if unbuilt > 0 {
            notes.push(Message::new(
                format!(
                    "{unbuilt} {} be built and {} missing from the plan.",
                    plural(unbuilt, "part could not", "parts could not"),
                    plural(unbuilt, "is", "are")
                ),
                format!(
                    "{unbuilt} {} nicht herstellen und {} im Plan.",
                    plural(unbuilt, "Holz ließ sich", "Hölzer ließen sich"),
                    plural(unbuilt, "fehlt", "fehlen")
                ),
            ));
        }
        if unnumbered > 0 {
            notes.push(Message::new(
                format!(
                    "{unnumbered} {} no number and {} no label. Number {} first (list.number).",
                    plural(unnumbered, "part has", "parts have"),
                    plural(unnumbered, "carries", "carry"),
                    plural(unnumbered, "it", "them")
                ),
                format!(
                    "{unnumbered} {} keine Nummer und {} keine Beschriftung. Erst nummerieren (nummern).",
                    plural(unnumbered, "Holz hat", "Hölzer haben"),
                    plural(unnumbered, "trägt", "tragen")
                ),
            ));
        }
        // What is not drawn is in the second weight of the title block.
        if element.is_none() {
            unweighed.add(unweighed_undrawn);
        }
        let lacks_weight = without_weight(&unweighed);
        notes.extend(match &no_weight {
            Some(none) => Some(none.whole()),
            None => lacks_weight.clone(),
        });
        // Whoever has the sheet in hand sees the points and has to know what they are.
        let unloaded = no_weight.iter().filter(|_| is_carried).flat_map(|_| {
            let by_hand = Message::new(
                "The lifting points were put by hand and are not checked without a weight.",
                "Die Anschlagpunkte sind von Hand gesetzt und ohne Gewicht nicht geprüft.",
            );
            let by_hand = (!put.is_empty()).then_some(by_hand);
            by_hand.into_iter().chain([experimental()])
        });
        let unloaded: Vec<Message> = unloaded.collect();
        let lacks = present.iter().copied().collect();
        let lacks = self.weighed_without_solid(&self.without_solid(&lacks));
        notes.extend(lacks.clone());
        let language = request.language();
        // Several elements are told apart by their numbers, if they are built and carried one by one.
        let is_of_several = element.is_none()
            && request.scope != Scope::All
            && matches!(request.layers, Layers::Framing | Layers::All);
        let on_it = is_of_several.then(|| match &slab {
            Some(_) => self.elements_on(&present),
            None => self.elements_on(&self.plan_scope(&request.scope)),
        });
        let on_it = on_it.filter(|all| all.iter().any(|(.., is_carried)| *is_carried));
        let on_it = on_it.map(|all| {
            let all = all.into_iter().map(|(number, name, _)| (number, name));
            legend(&all.collect::<Vec<_>>())
        });
        let is_box = request.section.as_ref().is_some_and(SectionAsk::is_box);
        let of_box = is_box.then(|| {
            Message::new(
                "Only what lies in the section box, cut off at its sides. The part list and the title block give whole timbers.",
                "Nur was im Schnittkasten liegt, an seinen Seiten abgeschnitten. Stückliste und Schriftfeld nennen ganze Hölzer.",
            )
        });
        // The windows are left out of a wall anyway, and nobody measures them there.
        let leaves_out = left_out.iter().any(|id| !is_of_window(id));
        let input = PlanInput {
            // Sheets that are out show another number when the elements were numbered anew.
            number: self.number_now(request),
            name: request.name.clone(),
            comment: String::new(),
            parts,
            views,
            grid: self.plan_grid(),
            zero: None,
            // Rather none than one that leaves something out without a word.
            weight: match (&balance, element) {
                // Whole kilograms, rounded up, as in the line over the list.
                (Some(balance), _) => Some(balance.weight(0)),
                (None, Some(_)) => None,
                (None, None) => (weight > 0.0).then_some(weight),
            },
            axes: own_frame.map(|own| [own.x(), own.y(), own.z()]),
            measured_anew: slope.is_none(),
            whole_weight: (element.is_none() && weight > 0.0 && undrawn > 0.05)
                .then_some(weight + undrawn),
            spots: match &hung {
                Some(own) => own.spots(language),
                None => spots_by_hand(&put),
            },
            remarks: balance
                .iter()
                .flat_map(|own| own.lines())
                .take(if is_carried { usize::MAX } else { 1 })
                .map(|line| line.get(language).to_owned())
                // The line of an element names them itself.
                .chain(
                    (lacks.iter().filter(|_| balance.is_none()))
                        .map(|own| own.get(language).to_owned()),
                )
                .chain(
                    (lacks_weight.iter())
                        .filter(|_| element.is_none())
                        .map(|own| own.get(language).to_owned()),
                )
                .chain(no_weight.map(|own| own.why.get(language).to_owned()))
                .chain(unloaded.iter().map(|own| own.get(language).to_owned()))
                .chain(on_it.map(|own| own.get(language).to_owned()))
                .chain(of_box.map(|own| own.get(language).to_owned()))
                .chain(loose.map(|own| own.get(language).to_owned()))
                .collect(),
            shortened,
            shows: match request.layers {
                _ if !leaves_out => Shows::All,
                Layers::Framing => Shows::Timbers,
                _ => Shows::Layers,
            },
            fasteners: request.fasteners.drawn(fasteners),
            fixings: self.plan_fixings(request, &present),
            ..PlanInput::default()
        };
        Ok((input, notes, layout.kind))
    }
}

/// The boards laid one by one that go where layers go on this plan. Whoever chose the parts wants to see them, and so
/// does somebody who has nothing else.
fn as_layers(
    request: &Request,
    ids: &BTreeSet<ElementId>,
    laid: &[Laid],
) -> HashMap<ElementId, Side> {
    let all = laid.iter().flat_map(|layer| {
        let boards = layer.boards.iter().filter(|id| ids.contains(id));
        boards.map(|id| (*id, layer.side))
    });
    let all: HashMap<ElementId, Side> = all.collect();
    let is_chosen = matches!(request.scope, Scope::Ids(_)) || all.len() == ids.len();
    if is_chosen && request.layers == Layers::Framing {
        HashMap::new()
    } else {
        all
    }
}

/// The layers of boards of which enough is on the plan, by the places of the boards among its parts.
fn drawn_layers(
    laid: &[Laid],
    drawn: &HashMap<ElementId, usize>,
    owns: &mut [Own],
) -> Vec<Vec<usize>> {
    let all = laid.iter().map(|layer| -> Vec<usize> {
        let boards = layer.boards.iter();
        boards.filter_map(|id| drawn.get(id).copied()).collect()
    });
    let all: Vec<Vec<usize>> = all.filter(|boards| boards.len() >= FEWEST).collect();
    for (number, layer) in all.iter().enumerate() {
        for index in layer {
            if let Some(own) = owns.get_mut(*index) {
                own.layer = Some(number);
            }
        }
    }
    all
}

/// Exact features for both the picture and checking a named point at the end of
/// a command. The latter needs neither a mesh nor a fresh evaluation of the house.
pub(crate) fn feature_part(
    part: &Part,
    element: &Element,
    filling: Filling,
) -> Result<(PlanPart, f64), CommandError> {
    let (blank, start) = blank_of(part);
    let cuts = part.cuts.iter().map(|c| &c.cut);
    let features = Feature::from_cuts(&blank, start, cuts).map_err(geometry_error)?;
    let frame = element
        .frame
        .moved(-element.frame.x() * start)
        .map_err(geometry_error)?;
    let a = &element.attributes;
    let part = PlanPart {
        id: part.element.0,
        part_number: String::new(),
        name: a.name.clone(),
        size: String::new(),
        length: None,
        material: a.material.clone(),
        filling,
        group: a.group.clone(),
        remark: a.comment.clone(),
        frame,
        blank,
        mesh: Arc::default(),
        features,
        made_by: part.cuts.iter().map(|own| Some(maker_of(own))).collect(),
        around: false,
        state: PartState::New,
    };
    Ok((part, start))
}
