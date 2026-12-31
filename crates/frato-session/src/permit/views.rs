//! The elevations and sections of a permit: which surfaces they show and what is written on them.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::Arc;

use frato_command::{CommandError, Message};
use frato_drawing::{
    Dimensions, Direction, DrawingError, Drawn, DrawnKind, Feature, InnerChain, Marks, Note,
    PermitSheet, Pitch, PlanInput, PlanPart, PlanView,
};
use frato_floor::OpeningKind;
use frato_geom::{Areas, DVec2, DVec3, Frame, Mesh, Plane};
use frato_timber::{Element, ElementId, Model};

use super::house::{House, Slope};
use super::timbers::box_along;
use super::{BEAM, CUT, PermitAsk, SAME, Shared, Show, Side, Surfaces, closed};
use crate::building::Stage;
use crate::closed::{Cut, Sloping, block, bodies, middle_of};
use crate::commands::{geometry_error, refused};
use crate::doc::Doc;
use crate::engine::Plan;
use crate::floor_openings::corners_of;
use crate::floor_plan::Surface;
use crate::geometry::Geometry;
use crate::ground_plan::{AT_FLOOR, figures, language_of, no_walls, say_unbuilt, say_units};
use crate::plan_sheets::{Request, Scope};
use crate::recipe::{Built, Recipe};
use crate::rooms::{Cover, all_covers};
use crate::session::Session;
use crate::sheets::{blank_of, drawing_message, moved_mesh, parallel};
use crate::window_plan::WindowPlan;
use crate::window_sheet::thin;

/// Between two places at which a section asks for the room it is in, in mm.
const STEP: f64 = 50.0;
/// A clear height stands so far from what is in the room and from the windows behind it, in mm of the paper.
const CLEAR: f64 = 4.0;

/// So nearly a window has to face the viewer, as the cosine of the angle, to show how it opens.
const FACING: f64 = 0.99;

/// The names of the sections.
pub(super) const LETTERS: [&str; 2] = ["A", "B"];

/// Says what of the constructions is drawn as its values say, although somebody changed its parts by hand.
fn say_by_rule(otherwise: &BTreeMap<(&'static str, u32), usize>) -> Option<Message> {
    if otherwise.is_empty() {
        return None;
    }
    let list = |german: bool| {
        let own = otherwise.iter().map(|((kind, number), count)| {
            let kind = match (*kind, german) {
                ("walls", true) => "Wand",
                ("walls", false) => "wall",
                ("roof", true) => "Dach",
                ("floor", true) => "Decke",
                (kind, _) => kind,
            };
            format!("{kind} {number} ({count})")
        });
        own.collect::<Vec<_>>().join(", ")
    };
    Some(Message::new(
        format!(
            "Closed surfaces are drawn as the values of the construction say. Battens, boards and other parts that were lengthened or moved by hand are not shown as they are: {}. drawplan shows them.",
            list(false)
        ),
        format!(
            "Geschlossene Flächen sind so gezeichnet, wie es die Werte des Bauteils sagen. Latten, Platten und andere Teile, die von Hand verlängert oder verschoben sind, stehen dort nicht so, wie sie sind: {}. „planzeichnen“ zeigt sie.",
            list(true)
        ),
    ))
}

impl Session {
    /// The parts that the closed surfaces take the place of, and those that make them up. Without `geometry` they come
    /// without their shape, which is enough to compare two states of the drawing.
    fn surfaces(
        &self,
        doc: &Doc,
        geometry: Option<&dyn Geometry>,
        before: bool,
    ) -> Result<Surfaces, CommandError> {
        let (mut gone, mut all) = (HashSet::new(), Vec::new());
        let mut otherwise: BTreeMap<(&'static str, u32), usize> = BTreeMap::new();
        let model = &doc.model;
        let original = self.history.state();
        let mut notes = Vec::new();
        for own in doc.constructions.iter() {
            let mut fill = BTreeSet::new();
            let prior = notes.len();
            if before && let Recipe::Walls(plan) = &own.recipe {
                for (wall, opening) in original
                    .new_openings()
                    .filter(|(w, _)| plan.wall(*w).is_some())
                {
                    fill.insert(wall);
                    notes.push(Message::new(
                        format!("Wall {wall}: opening {opening} could not be closed in the old view."),
                        format!("Wand {wall}: Öffnung {opening} konnte im Bestand nicht geschlossen werden."),
                    ));
                }
            }
            let Some(closed) =
                closed(&own.recipe).or_else(|| (!fill.is_empty()).then(|| own.recipe.clone()))
            else {
                continue;
            };
            // Compare hand edits with today's recipe, not with the wall before its door.
            let current = || original.constructions.iter().find(|c| c.id == own.id);
            let mut recipe = &own.recipe;
            if !fill.is_empty()
                && let Some(today) = current()
            {
                recipe = &today.recipe;
            }
            let (Ok(was), Ok(mut is)) = (recipe.build(), closed.build()) else {
                continue;
            };
            let shape = |element: &Element| (element.frame, element.kind.clone());
            let old: HashMap<&str, _> = was
                .parts
                .iter()
                .map(|part| (part.key.as_str(), shape(&part.element)))
                .collect();
            let ends = |element: &Element| {
                let own = element.own_bounds()?;
                Some([own.min, own.max].map(|at| element.frame.point_to_world(at)))
            };
            let by_rule = was.parts.iter();
            let by_rule: HashMap<&str, _> = by_rule
                .filter_map(|part| Some((part.key.as_str(), ends(&part.element)?)))
                .collect();
            let is_new = |(key, element): &(&str, &Element)| {
                old.get(key) != Some(&shape(element))
                    || matches!(&own.recipe, Recipe::Walls(plan) if plan.wall_of(key).is_some_and(|w| fill.contains(&w)))
            };
            let parts = is.parts.iter();
            let parts = parts.map(|part| (part.key.as_str(), &part.element));
            let (new, kept): (Vec<_>, Vec<_>) = parts.partition(is_new);
            let new: HashSet<String> = new.into_iter().map(|(key, _)| key.to_owned()).collect();
            let kept: HashSet<String> = kept.into_iter().map(|(key, _)| key.to_owned()).collect();
            is.only(|key| new.contains(key), |_| true);
            // What cannot be drawn closed stays as it is built.
            let Some(parts) = self.closed_parts(is, geometry)? else {
                continue;
            };
            notes.truncate(prior);
            gone.extend(
                own.parts()
                    .filter(|(w, _)| fill.contains(w))
                    .map(|(_, id)| id),
            );
            let replaced = own.part_keys();
            let replaced =
                replaced.filter(|(key, _)| old.contains_key(key) && !kept.contains(*key));
            let units: HashMap<ElementId, u32> = own.parts().map(|(unit, id)| (id, unit)).collect();
            for (key, id) in replaced {
                gone.insert(id);
                // The surface comes from the values, so it does not know what was done to its parts.
                let is = model.element(id).and_then(ends);
                let is_other = match (by_rule.get(key), is) {
                    (Some(rule), Some(is)) => {
                        let mut both = rule.iter().zip(&is);
                        both.any(|(rule, is)| rule.distance(*is) > SAME)
                    }
                    _ => false,
                };
                if let Some(unit) = units.get(&id).filter(|_| is_other) {
                    *otherwise.entry((own.recipe.kind(), *unit)).or_default() += 1;
                }
            }
            all.extend(parts);
        }
        notes.extend(say_by_rule(&otherwise));
        Ok((gone, all, notes))
    }

    fn closed_parts(
        &self,
        built: Built,
        geometry: Option<&dyn Geometry>,
    ) -> Result<Option<Vec<PlanPart>>, CommandError> {
        let mut model = Model::new();
        let mut ids = Vec::with_capacity(built.parts.len());
        for part in built.parts {
            let Ok(id) = model.add_element(part.element) else {
                return Ok(None);
            };
            ids.push(id);
        }
        for joint in built.joints {
            let place = |id: ElementId| {
                let own = usize::try_from(id.0).ok().and_then(|at| ids.get(at));
                own.copied().unwrap_or(id)
            };
            if model.add_joint(joint.params.remapped(&place)).is_err() {
                return Ok(None);
            }
        }
        let parts = model.parts().into_iter();
        let parts = parts.map(|(id, part)| {
            let element = model.element(id)?;
            let look = self.materials.look(&element.attributes.material);
            Some((element, part.ok()?, look.filling))
        });
        let Some(parts): Option<Vec<_>> = parts.collect() else {
            return Ok(None);
        };
        let drawn = parallel(&parts, |(element, part, filling)| {
            let wrong = || DrawingError::BadPlan("part");
            let (blank, start) = blank_of(part);
            let mesh = match geometry {
                Some(geometry) => {
                    let done = geometry.evaluate(part).map_err(|_| wrong())?;
                    moved_mesh(&done.mesh, start)
                }
                None => Mesh::default(),
            };
            let cuts = part.cuts.iter().map(|own| &own.cut);
            let features = Feature::from_cuts(&blank, start, cuts).map_err(|_| wrong())?;
            let frame = element.frame.moved(-element.frame.x() * start);
            Ok(PlanPart {
                id: 0,
                part_number: String::new(),
                name: String::new(),
                size: String::new(),
                length: None,
                material: String::new(),
                filling: *filling,
                group: String::new(),
                remark: String::new(),
                frame: frame.map_err(|_| wrong())?,
                blank,
                mesh: Arc::new(mesh),
                features,
                made_by: Vec::new(),
                around: false,
                state: frato_drawing::PartState::New,
            })
        });
        Ok(drawn.into_iter().collect::<Result<Vec<_>, _>>().ok())
    }

    /// Draws up one of the plans.
    pub(crate) fn permit_input(
        &self,
        plan: &Plan,
        request: &Request,
        ask: &PermitAsk,
        shared: &Shared,
        through_cut: &mut BTreeSet<ElementId>,
    ) -> Result<(PlanInput, Vec<Message>), CommandError> {
        let with_mesh = shared.with_mesh;
        let original = self.history.state();
        let doc = original.at_stage(ask.stage);
        let change = !original.building.is_empty() && ask.stage == Stage::Change;
        let house = self.permit_house(&doc, change).ok_or_else(|| {
            refused(
                format!("{}: nothing is built.", request.name),
                format!("{}: Es ist nichts gebaut.", request.name),
            )
        })?;
        // One that is kept is called after the side as it lies now.
        let called;
        let request = match ask.show {
            Show::Elevation(side) if ask.is_kept() => {
                let mut own = request.clone();
                own.name = side.title(house.lie, self.north(), request.german);
                called = own;
                &called
            }
            _ => request,
        };
        let mut notes = Vec::new();
        let mut input = match (ask.show, &request.ground) {
            (Show::Ground { sections }, Some(ground)) => {
                // A house has storeys, and a building of single timbers has none.
                if house.loose.is_some() != (request.scope == Scope::All) {
                    return Err(no_walls());
                }
                let (mut input, said) = if house.loose.is_some() {
                    self.loose_ground(plan, request, shared, &house)?
                } else {
                    self.ground_input(plan, request, ground, with_mesh, through_cut)?
                };
                notes = said;
                for view in &mut input.views {
                    view.north = self.north().map(|north| {
                        let way = DVec2::from_angle(-north.to_radians()).rotate(DVec2::Y);
                        way.extend(0.0)
                    });
                    for (letter, across) in LETTERS.into_iter().zip([false, true]) {
                        let (at, toward) = house.section(across);
                        let plane = Plane::new(at.extend(house.zero), toward.extend(0.0));
                        let plane = plane.map_err(geometry_error)?;
                        let is_there = sections && Self::is_met(&doc, at, toward);
                        view.traces
                            .extend(is_there.then(|| (letter.to_owned(), plane)));
                    }
                }
                input.grid = Vec::new();
                input
            }
            (Show::Section { across }, _) => {
                let closed =
                    ask.closed || (!original.building.is_empty() && ask.stage == Stage::Before);
                let (parts, unbuilt) = self.whole_house(&doc, plan, shared, closed, ask.stage)?;
                notes.extend(unbuilt);
                let (view, said) = self.section_view(&house, plan, request, ask, across, closed)?;
                notes.extend(said);
                PlanInput {
                    parts,
                    views: vec![view],
                    ..PlanInput::default()
                }
            }
            (Show::Elevation(side), _) => {
                let (parts, unbuilt) = self.whole_house(&doc, plan, shared, true, ask.stage)?;
                notes.extend(unbuilt);
                PlanInput {
                    parts,
                    views: vec![self.elevation(&house, request, ask, side)],
                    ..PlanInput::default()
                }
            }
            (Show::Ground { .. }, None) => {
                return Err(CommandError::Unknown(request.name.clone()));
            }
        };
        if change {
            input.remarks.push(if request.german {
                "Ansichten und Schnitte zeigen den Zustand nach dem Umbau; Abbruch und Neubau stehen im Grundriss."
            } else {
                "Elevations and sections show the finished building; the ground plan shows demolition and new work."
            }.to_owned());
        }
        for part in &mut input.parts {
            // Nothing of this is on the plan, and a new number makes none out of date.
            part.part_number = String::new();
            part.name = String::new();
        }
        // All that only the plan knows for the foot of the sheet: what it shows, its number and its page.
        input.name = request.name.clone();
        input.number = request.number.clone();
        input.permit = Some(PermitSheet {
            content: match ask.show {
                Show::Elevation(side) => side.title(house.lie, self.north(), request.german),
                _ => request.name.clone(),
            },
            number: String::new(),
            page: Some(ask.page),
        });
        input.largest_scale = Some(ask.scale);
        input.text = Some(ask.text);
        input.without_list = true;
        input.figures = figures(ask.metres);
        let said = say_units(ask.metres, request.german);
        if ask.is_elevation() {
            // Elevations printed before they said it are still right.
            input.reading = said;
        } else {
            input.remarks.extend(said);
        }
        Ok((input, notes))
    }

    /// Everything that is built, for an elevation with closed surfaces, and what is missing.
    pub(super) fn whole_house(
        &self,
        doc: &Doc,
        plan: &Plan,
        shared: &Shared,
        is_closed: bool,
        stage: Stage,
    ) -> Result<(Vec<PlanPart>, Vec<Message>), CommandError> {
        let surfaces = if stage == Stage::Before {
            &shared.before
        } else {
            &shared.surfaces
        };
        let (gone, mut parts, by_rule) = if !is_closed {
            (HashSet::new(), Vec::new(), Vec::new())
        } else if let Some(made) = surfaces.get() {
            made.clone()
        } else {
            let geometry = self.with_engine(|engine| Arc::clone(engine.geometry()));
            let geometry = geometry.as_deref().filter(|_| shared.with_mesh);
            let made = self.surfaces(doc, geometry, stage == Stage::Before)?;
            surfaces.get_or_init(|| made).clone()
        };
        let ids: BTreeSet<ElementId> = self.plan_scope(&Scope::All);
        let mut unbuilt = 0usize;
        for id in ids.iter().filter(|id| !gone.contains(id)) {
            let (Some(planned), Some(element)) = (plan.part(*id), doc.model.element(*id)) else {
                continue;
            };
            match self.plan_part(planned, element, shared.with_mesh)? {
                Some((part, _)) => parts.push(part),
                None => unbuilt += 1,
            }
        }
        Ok((
            parts,
            say_unbuilt(unbuilt).into_iter().chain(by_rule).collect(),
        ))
    }

    /// The outside of the house from one side.
    fn elevation(
        &self,
        house: &House<'_>,
        request: &Request,
        ask: &PermitAsk,
        side: Side,
    ) -> PlanView {
        let toward = side.toward(house.lie);
        let direction = Direction::Free {
            toward: toward.extend(0.0),
            up: DVec3::Z,
        };
        let ground = house.zero + ask.ground.unwrap_or(0.0);
        PlanView {
            id: "side".to_owned(),
            name: side.title(house.lie, self.north(), request.german),
            numbers: false,
            dimensions: Dimensions::None,
            flush: true,
            faces: house.faces(toward),
            heights: house.heights(
                ground,
                (toward, None),
                figures(ask.metres),
                request.language(),
            ),
            ground: Some(ground),
            pitches: {
                let mut all = house.pitches(toward);
                all.extend(house.rising((toward, None)));
                all
            },
            notes: house.words_on_slopes(toward, request.german),
            drawn: Self::ways_to_open(house, toward),
            ..PlanView::new(direction)
        }
    }

    /// The signs how the windows open, of those whose front faces the viewer; `toward` points to them.
    fn ways_to_open(house: &House<'_>, toward: DVec2) -> Vec<Drawn> {
        let windows = house.doc.constructions.iter();
        let windows = windows.filter_map(|own| match &own.recipe {
            Recipe::Window(window) => Some(window),
            _ => None,
        });
        let is_there = |window: &WindowPlan| {
            let mut openings = house.windows.iter();
            let is_own = openings.any(|opening| Some(opening.id.0) == window.opening);
            is_own && window.spot.out.dot(toward) > FACING
        };
        let mut drawn = Vec::new();
        for window in windows.filter(|window| is_there(window)) {
            let layers = window.host.layers.iter().map(|layer| layer.thickness);
            // Seen from before the wall that it stands in.
            let before = window.spot.out.extend(0.0) * layers.sum::<f64>();
            for symbol in window.symbols().unwrap_or_default() {
                let ends = symbol.iter().zip(symbol.iter().skip(1));
                let mut lines = ends.map(|(from, to)| [*from + before, *to + before]);
                if lines.all(|line| house.is_all_seen(line, toward)) {
                    drawn.extend(thin(&[symbol]));
                }
            }
        }
        drawn
    }

    /// The walls, floors and roofs that a section goes through as one area, by its rings in the plane of the cut.
    fn closed_section(&self, house: &House<'_>, at: DVec2, toward: DVec2) -> Vec<Vec<DVec3>> {
        let recipes = || {
            let all = house.doc.constructions.iter();
            all.map(|own| &own.recipe)
        };
        let dormers = recipes().filter_map(|recipe| match recipe {
            Recipe::Roof(plan) => Some(plan.cladding()),
            _ => None,
        });
        let dormers: Vec<_> = dormers.flatten().map(|(_, plan)| plan).collect();
        let sets = recipes().filter_map(|recipe| match recipe {
            Recipe::Walls(plan) => Some(&plan.set),
            _ => None,
        });
        let sets = sets.chain(dormers.iter().map(|plan| &plan.set));
        let walls: Vec<_> = sets.flat_map(bodies).collect();
        let mut roofs = Vec::new();
        for (index, own) in house.roofs.iter().enumerate() {
            let whole = own.plan.whole().ok();
            let placed = whole.iter().flat_map(|whole| own.plan.placed(whole));
            let shapes: Vec<_> = placed
                .map(|dormer| {
                    (
                        dormer.plan.width,
                        dormer.plan.inner_wall_depth(),
                        dormer.shape,
                    )
                })
                .collect();
            // What stands in the roof takes its place: the rooms of the dormers and the windows.
            let mut holes: Vec<Vec<DVec2>> = shapes
                .iter()
                .filter_map(|(width, back, shape)| {
                    let half = width / 2.0 - back;
                    (half > 0.0 && *back < shape.depth).then(|| {
                        let ring = block((-half, half), (*back, shape.depth));
                        let foot = shape.foot.truncate();
                        let world = |at: DVec2| foot + shape.right * at.x + shape.uphill * at.y;
                        ring.map(world).to_vec()
                    })
                })
                .collect();
            let windows = own.plan.openings.iter();
            let windows = windows.filter_map(|own| own.corners(whole.as_ref()?));
            holes.extend(windows.map(|ring| ring.map(|at| at.truncate()).to_vec()));
            let holes = Areas::of(holes.iter().map(Vec::as_slice));
            let below = own.plan.layers.below.iter().map(|layer| layer.thickness);
            let below: f64 = below.sum();
            let between: f64 = own.plan.layers.between.iter().map(|l| l.thickness).sum();
            let ceiling = own.plan.ceiling_z().map(|c| (c, c + below + between));
            for slope in house.slopes.iter().filter(|slope| slope.of.0 == index) {
                let ring: Vec<DVec2> = slope.polygon.iter().map(|at| at.truncate()).collect();
                let area = Areas::of([ring.as_slice()]);
                let dormer = slope.of.1.map(|which| shapes.get(which));
                let rafter = match dormer {
                    Some(dormer) => dormer.map_or(0.0, |(.., shape)| shape.rafter.height),
                    None => own.plan.rules.rafter.height,
                };
                let rafter = if own.plan.timbers { rafter } else { 0.0 };
                let Some(place) = slope.polygon.first() else {
                    continue;
                };
                roofs.push(Sloping {
                    area: if dormer.is_some() {
                        area
                    } else {
                        area.without(&holes)
                    },
                    place: place.truncate(),
                    height: place.z,
                    rise: slope.uphill * slope.pitch.tan(),
                    up: house.raised(slope),
                    deep: rafter / slope.pitch.cos(),
                    lining: below / slope.pitch.cos(),
                    ceiling,
                });
            }
        }
        let way = toward.perp();
        let cut = Cut { at, way };
        let area = cut.through(&walls, &house.floors, &roofs, &house.buildings);
        let world = |place: DVec2| (at + way * place.x).extend(place.y);
        let rings = area.rings().into_iter();
        rings
            .map(|ring| ring.into_iter().map(world).collect())
            .collect()
    }

    /// The house cut plumb, along its ridge or across it.
    fn section_view(
        &self,
        house: &House<'_>,
        plan: &Plan,
        request: &Request,
        ask: &PermitAsk,
        across: bool,
        closed: bool,
    ) -> Result<(PlanView, Vec<Message>), CommandError> {
        let (at, toward) = house.section(across);
        let direction = Direction::Free {
            toward: toward.extend(0.0),
            up: DVec3::Z,
        };
        let right = toward.perp();
        let german = request.german;
        let figures = figures(ask.metres);
        let ground = house.zero + ask.ground.unwrap_or(0.0);
        let mut view = PlanView::section(direction, at.extend(house.zero), None)
            .map_err(|error| CommandError::Refused(drawing_message(&error)))?;
        view.id = "section".to_owned();
        view.name = request.name.clone();
        view.letter = LETTERS
            .get(usize::from(across))
            .map(|own| (*own).to_owned());
        view.numbers = false;
        view.dimensions = Dimensions::None;
        view.flush = true;
        view.faces = house.faces(toward);
        view.heights = house.heights(ground, (toward, Some(at)), figures, request.language());
        view.ground = Some(ground);
        view.dug = house.dug(ground, at, toward);
        view.pitches = house.rising((toward, Some(at)));
        if closed && house.loose.is_none() {
            view.closed = Some(self.closed_section(house, at, toward));
        }

        // The pitch where a slope is cut across, and once for each roof how thick it is.
        let mut thick: HashMap<usize, (usize, &Slope, DVec3)> = HashMap::new();
        let mut traced = BTreeSet::new();
        for slope in &house.slopes {
            let raised = |at| at + DVec3::Z * house.raised(slope);
            // A surface alone has no cut body. It also shows in a section along the ridge.
            if house
                .roofs
                .get(slope.of.0)
                .is_some_and(|own| !own.plan.timbers)
            {
                for trace in slope.traces(at, toward) {
                    traced.insert(slope.of.0);
                    view.drawn.push(Drawn {
                        kind: DrawnKind::Edge,
                        points: trace.map(raised).to_vec(),
                    });
                }
            }
            let line = slope
                .cut(at, toward)
                .filter(|_| slope.is_from_its_edge(toward));
            let Some(line) = line else { continue };
            view.pitches.push(Pitch {
                radians: slope.pitch,
                ends: line.map(raised),
                keys: slope.keys.clone(),
            });
            // Best a little over the middle, where no dormer and no other roof is over or under it.
            let places =
                [0.6, 0.5, 0.7, 0.4, 0.8, 0.3, 0.2].map(|share| line[0].lerp(line[1], share));
            let is_alone = |(_, at): &(usize, DVec3)| {
                let mut others = house.slopes.iter().filter(|own| !std::ptr::eq(*own, slope));
                !others.any(|own| own.is_under(at.truncate()))
            };
            let mut places = places.into_iter().enumerate();
            let place = places.find(is_alone).filter(|_| slope.of.1.is_none());
            let Some((rank, middle)) = place else {
                continue;
            };
            if thick.get(&slope.of.0).is_none_or(|own| rank < own.0) {
                thick.insert(slope.of.0, (rank, slope, middle));
            }
        }
        let mut notes = Vec::new();
        for (index, own) in house.roofs.iter().enumerate() {
            if !own.plan.timbers {
                let number = own.plan.number;
                notes.push(if traced.contains(&index) {
                    Message::new(
                        format!("Roof {number} has no timbers. A line shows the roof surface."),
                        format!("Dach {number} hat keine Hölzer. Eine Linie zeigt die Dachfläche."),
                    )
                } else {
                    Message::new(
                        format!("Roof {number} has no timbers. Its surface is not shown in this section."),
                        format!("Dach {number} hat keine Hölzer. Seine Fläche ist in diesem Schnitt nicht zu sehen."),
                    )
                });
                continue;
            }
            let Some(&(_, slope, middle)) = thick.get(&index) else {
                continue;
            };
            let below = own.plan.layers.below.iter().map(|layer| layer.thickness);
            let deep = own.plan.rules.rafter.height + below.sum::<f64>();
            let normal = slope.normal();
            let (out, inside) = (own.covering + 400.0, deep + 200.0);
            let ends = [middle - normal * inside, middle + normal * out];
            view.drawn.push(Drawn {
                kind: DrawnKind::Thin,
                points: ends.to_vec(),
            });
            let thick = figures.length(own.covering + deep, language_of(german));
            view.notes.push(Note {
                key: format!("thick-{}", own.plan.number),
                lines: vec![if german {
                    format!("Dach {thick}")
                } else {
                    format!("roof {thick}")
                }],
                places: vec![(ends[1], normal), (ends[1], DVec3::Z)],
                ..Note::default()
            });
        }

        let plans = house.doc.constructions.plans();
        let covers = all_covers(&plans);
        let holes = house.floors.iter().flat_map(|floor| {
            let all = floor.openings.iter();
            all.map(|own| {
                let area = Areas::of([corners_of(own).as_slice()]);
                (
                    floor.height_at(Surface::Top, own.middle),
                    own.kind == OpeningKind::Chimney,
                    area,
                )
            })
        });
        let holes: Vec<(f64, bool, Areas)> = holes.collect();
        let rooms = crate::rooms::rooms_of(house.doc, true);
        let measured = house.doc.measured(&rooms.rooms);
        let ends = [house.bounds.0, house.bounds.1];
        let reach = ends[0].distance(ends[1]) + ends[0].length() + ends[1].length();
        let steps = (reach / STEP).min(1.0e5) as i32;
        let from = at.dot(right);
        let places = (-steps..=steps).map(|step| f64::from(step) * STEP);
        let line: Vec<DVec2> = places.map(|along| at + right * (along - from)).collect();
        let model = &house.doc.model;
        // As the house lies: along the axes of the project a turned beam would be as wide as it is long.
        let lie = house.lie;
        let standing: Vec<_> = model
            .elements()
            .filter_map(|(id, own)| {
                let bounds = box_along(own, lie.right, lie.up)?;
                Some((id, bounds.min, bounds.max))
            })
            .collect();
        let mut chains = Vec::new();
        for storey in &house.storeys {
            // The longest piece in one room, without the stairs and what else stands there.
            let mut best: Vec<(DVec2, f64, f64)> = Vec::new();
            let own = rooms.rooms.iter().zip(&measured);
            let own = own.filter(|(room, _)| match rooms.scope_of(room) {
                Some(scope) => *scope == storey.scope,
                // An attic closed by its roof alone, with a wall of the storey in it.
                None => {
                    (room.foot - storey.foot).abs() < 1.0
                        && house
                            .doc
                            .walls_among(&storey.scope.parts_in(house.doc))
                            .iter()
                            .any(|wall| {
                                let (at, bounds) = (middle_of(wall), room.outline.bounds());
                                bounds.is_some_and(|(low, high)| {
                                    low.cmple(at).all() && at.cmple(high).all()
                                })
                            })
                }
            });
            for (room, measured) in own {
                // In an opening one stands on what lies below it, if the storey has something there. A chimney fills its own.
                let has_floor = |at: DVec2, (top, is_chimney): (f64, bool)| {
                    !is_chimney
                        && (top - storey.foot_at(at)).abs() < AT_FLOOR
                        && storey.top_at(at).is_some()
                };
                let is_free = |at: &&DVec2| {
                    let around = holes.iter().filter(|(.., area)| area.contains(**at));
                    let around: Vec<(f64, bool)> = around.map(|own| (own.0, own.1)).collect();
                    let floor = if around.is_empty() {
                        &measured.floor
                    } else {
                        &room.outline
                    };
                    floor.contains(**at) && around.into_iter().all(|own| has_floor(**at, own))
                };
                let inside = line.iter().filter(is_free);
                // Each with the floor that lies there and what is over it.
                let inside = inside.filter_map(|at| {
                    let floor = storey.floor_at(*at);
                    Some((*at, floor, Cover::over(&covers, *at, floor)?))
                });
                let inside: Vec<(DVec2, f64, f64)> = inside.collect();
                if inside.len() > best.len() {
                    best = inside;
                }
            }
            // Not beside a step in the floor, if the finished floor is there too.
            let is_finished =
                |(_, floor, _): &(DVec2, f64, f64)| (floor - storey.floor).abs() < 1.0;
            if best.iter().any(is_finished) {
                best.retain(is_finished);
            }
            // There where it is highest, and of equal places in the middle.
            let heights = best.iter().map(|(_, floor, top)| top - floor);
            let most = heights.fold(f64::MIN, f64::max);
            best.retain(|(_, floor, top)| most - (top - floor) < 1.0);
            let middle = best.get(best.len() / 2).map(|(at, ..)| *at);
            // Its value can be read where nothing stands in the room and no window is behind it.
            let beside = CLEAR * ask.scale;
            let is_clear = |at: DVec2, floor: f64| {
                let is_there = |(_, low, high): &(ElementId, DVec3, DVec3)| {
                    let stands = low.z < floor + 500.0 && high.z > floor + 500.0;
                    let (low, high) = (low.truncate() - beside, high.truncate() + beside);
                    let at = lie.flat(at);
                    stands && low.cmplt(at).all() && at.cmplt(high).all()
                };
                !standing.iter().any(is_there)
                    && !house.has_opening_behind(at, toward, storey.foot_at(at), beside)
            };
            let away = |at: DVec2| middle.map_or(0.0, |middle| at.distance(middle));
            let clear = best.iter().filter(|(at, floor, _)| is_clear(*at, *floor));
            let clear = clear.min_by(|a, b| away(a.0).total_cmp(&away(b.0)));
            let Some((at, floor, top)) = clear.or_else(|| best.get(best.len() / 2)) else {
                notes.push(Message::new(
                    format!(
                        "{}: no clear height, because the section runs through no room there with a floor or a roof over it.",
                        storey.name.en
                    ),
                    format!(
                        "{}: keine lichte Höhe, weil der Schnitt dort durch keinen Raum geht, über dem eine Decke oder ein Dach liegt.",
                        storey.name.de
                    ),
                ));
                continue;
            };
            // A purlin or a tie that lies over it takes from the height, as far as it lies level.
            let thin = |low: DVec3, high: DVec3| {
                let size = high - low;
                size.z < BEAM && size.truncate().min_element() < BEAM
            };
            let mut over = standing.iter().filter(|(_, low, high)| {
                let at = lie.flat(*at);
                let is_there = low.truncate().cmple(at).all() && at.cmple(high.truncate()).all();
                is_there && thin(*low, *high) && low.z > floor + CUT && low.z < top - SAME
            });
            // The box only finds candidates. A sawn end or notch can leave air above this mark.
            let lowest = over.try_fold(*top, |lowest, &(id, ..)| {
                let planned = plan.part(id).ok_or(id)?;
                let built = self.with_engine(|engine| {
                    engine
                        .evaluated(&planned.key)
                        .is_some_and(|body| body.is_solid())
                });
                if built != Some(true) {
                    return Err(id);
                }
                let element = model.element(id).ok_or(id)?;
                let frame = &element.frame;
                let along = frame.x().truncate().try_normalize();
                let underside = if let Some(axis) = along.filter(|_| element.section().is_some()) {
                    // Stand the beam on end. In the post section, Y is now height and
                    // Z runs along the beam. A hole in the middle leaves wood beside it.
                    let across = axis.perp();
                    // A bore at the edge can narrow the section. Test the original width.
                    let width = box_along(element, across, axis).ok_or(id)?;
                    let x = across.dot(*at);
                    if x < width.min.x - 1e-8 || x > width.max.x + 1e-8 {
                        return Ok(lowest);
                    }
                    let view =
                        Frame::new(DVec3::ZERO, across.extend(0.0), DVec3::Z).map_err(|_| id)?;
                    let mut beam = element.clone();
                    beam.frame = view.relative(frame).map_err(|_| id)?;
                    let cut = super::section_at(self, id, &beam, axis.dot(*at), DVec2::X, DVec2::Y)
                        .map_err(|_| id)?;
                    cut.map(|c| c.bottom)
                } else {
                    let from = frame.point_to_local(at.extend(0.0));
                    let up = frame.vector_to_local(DVec3::Z);
                    planned.part.first_on_line(from, up).map_err(|_| id)?
                };
                Ok(underside
                    .filter(|z| *z < top - SAME)
                    .map_or(lowest, |z| lowest.min(z)))
            });
            let mut places = match lowest {
                Ok(z) => vec![*floor, z],
                Err(id) => {
                    let name = model.called(id);
                    notes.push(Message::new(
                        format!(
                            "{}: clear height unknown. The underside of {name} could not be measured.",
                            storey.name.en
                        ),
                        format!(
                            "{}: lichte Höhe unbekannt. Die Unterkante von {name} konnte nicht gemessen werden.",
                            storey.name.de
                        ),
                    ));
                    vec![*top]
                }
            };
            // The floor over it, from the lowest to the uppermost layer.
            let lies_on = |height: f64| {
                house.floors.iter().find(|floor| {
                    (floor.height_at(Surface::Ceiling, *at) - height).abs() < 1.0
                        && Areas::of([floor.corners.as_slice()]).contains(*at)
                })
            };
            let over = lies_on(*top);
            // Those that lie on it belong to it, up to the finished surface.
            let mut finished = over.map(|floor| floor.height_at(Surface::Top, *at));
            for _ in &house.floors {
                let next = finished.and_then(lies_on);
                finished = next
                    .map(|floor| floor.height_at(Surface::Top, *at))
                    .or(finished);
            }
            let clear = (places.len() == 2).then(|| "clear".to_owned());
            places.extend(finished);
            if places.len() < 2 {
                continue;
            }
            // By what they are, not by where they end: the storey may be raised and the roof made steeper.
            let thick = over.map(|floor| format!("floor-{}", floor.number));
            let lengths = clear.into_iter().chain(thick).collect();
            // A tenth of a millimetre says nothing about a room.
            let places = places.into_iter().map(|at| floor + (at - floor).round());
            let places = places.collect();
            chains.push(InnerChain {
                key: storey.key.clone(),
                upright: true,
                at: at.dot(right),
                off: 0.0,
                places,
                lengths,
            });
        }
        view.marks = Some(Marks {
            inside: chains,
            ..Marks::default()
        });
        Ok((view, notes))
    }
}
