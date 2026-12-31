//! What fills the walls, floors and roofs of a drawing and what is spread over them: the room between their timbers and the
//! layers that make no parts, each with the element that it is in. For the list to order from, see `insulation_list.rs`.
//! For an element these are the rooms that its weight takes, from the same `Hang`. Specification: `docs/specs/lists.md`,
//! section 3.

use std::collections::{BTreeMap, BTreeSet};

use frato_command::{CommandError, Language};
use frato_floor::LayerRoom;
use frato_floor::laying::Field;
use frato_geom::{DVec2, Frame, Region};
use frato_materials::Filling;
use frato_roof::LaidOn;
use frato_timber::ElementId;
use frato_wall::{Layer, LayerRole, Panel, Wall, WallId};

use crate::commands::geometry_error;
use crate::constructions::Construction;
use crate::elements::{BuiltElement, PieceOf};
use crate::floor_plan::{FloorPlan, refusal};
use crate::hang::{DormerOn, Spread, Unmade, called, has_filled_battens, is_spread};
use crate::insulation::{Filled, field};
use crate::recipe::Recipe;
use crate::roof_plan::RoofPlan;
use crate::session::Session;
use crate::specs::t;
use crate::u_value::{is_air, said};
use crate::wall_plan::WallPlan;

/// Less of a layer beyond the elements of a floor is nothing, in square millimetres.
const LEAST_REST: f64 = 10_000.0;
/// An element, or a wall, a floor, a roof or a dormer that is none.
#[derive(Debug, Clone)]
pub(crate) struct Place {
    pub key: String,
    /// The number of the element. None if it is none.
    pub number: Option<u32>,
    pub name: String,
    pub parts: BTreeSet<ElementId>,
}

/// Something that fills room, and where.
#[derive(Debug, Clone)]
pub(crate) struct Room {
    pub filled: Filled,
    /// Its place in [`Rooms::places`].
    pub place: usize,
    /// A layer of its own over the timbers and not between them.
    pub is_layer: bool,
    /// Rooms with the same number are one face: a wall, a floor or a surface of a roof.
    pub face: usize,
    /// What somebody called the layer, whatever its material is: insulation or a membrane.
    pub called: Option<Filling>,
    /// False if it lies outside on an element and is put on when that stands: then the weight of the element is without it.
    pub is_weighed: bool,
    /// What may take some of it.
    pub near: BTreeSet<ElementId>,
}

impl Room {
    /// Between the timbers of an element.
    fn new(place: usize, face: usize, filled: Filled) -> Self {
        Self {
            filled,
            place,
            is_layer: false,
            face,
            called: None,
            is_weighed: true,
            near: BTreeSet::new(),
        }
    }

    /// All of a layer that makes no parts, or what is between the battens of another one.
    fn of_layer(layer: &Layer, place: usize, face: usize, filled: Filled) -> Self {
        let is_layer = is_spread(layer);
        Self {
            is_layer,
            called: called(layer).filter(|_| is_layer),
            ..Self::new(place, face, filled)
        }
    }
}

#[derive(Debug, Default)]
pub(crate) struct Rooms {
    carriers: crate::lifting_points::Carriers,
    pub places: Vec<Place>,
    pub rooms: Vec<Room>,
    /// The walls, floors and roofs of which nobody said what is between their timbers, English and German.
    pub unsaid: Vec<[String; 2]>,
}

/// What fills a layer that makes no parts or the room between the battens of another one; none for any other.
fn filling_of(layer: &Layer) -> Option<&str> {
    if has_filled_battens(layer) {
        Some(layer.fill.trim())
    } else {
        is_spread(layer).then(|| said(layer).trim())
    }
}

/// The outline of something that lies in one plane, as it is in the plan of another frame there.
fn seen_in(plan: &Frame, frame: &Frame, outline: &Region) -> Vec<Vec<DVec2>> {
    let rings = field(outline).rings().into_iter().map(|ring| {
        let ring = ring.iter().map(|corner| {
            let corner = frame.point_to_world(corner.extend(0.0));
            plan.point_to_local(corner).truncate()
        });
        ring.collect()
    });
    rings.collect()
}

fn regions(field: &Field) -> Result<Vec<Region>, CommandError> {
    let regions = field.regions();
    regions.map_err(|error| CommandError::Refused(refusal(&error)))
}

fn rectangle([x0, x1]: [f64; 2], [y0, y1]: [f64; 2]) -> Vec<DVec2> {
    [[x0, y0], [x1, y0], [x1, y1], [x0, y1]]
        .map(DVec2::from_array)
        .to_vec()
}

/// The rooms of one construction while they are gathered.
struct Gathered<'a> {
    home: &'a Construction,
    all: &'a mut Rooms,
    /// The elements that it is in, by their keys.
    elements: BTreeMap<String, BuiltElement>,
}

impl Gathered<'_> {
    /// The place with this key: an element, or else everything whose key begins with it.
    fn place(&mut self, session: &Session, key: &str, name: impl FnOnce() -> String) -> usize {
        if let Some(at) = self.all.places.iter().position(|own| own.key == key) {
            return at;
        }
        let own = self.elements.get(key).map(|own| (self.home, own));
        // A dormer may be lifted with an element of something else.
        let own = own.or_else(|| {
            let mut others = session.pieces().filter(|(home, _)| home.id != self.home.id);
            others.find(|(_, own)| own.key == key)
        });
        let place = match own {
            Some((home, element)) => Place {
                key: key.to_owned(),
                number: session.history.state().element_numbers.get(key),
                name: element.name.clone(),
                parts: self.all.carriers.parts((home, element)),
            },
            None => Place {
                key: key.to_owned(),
                number: None,
                name: name(),
                parts: (self.home.part_keys())
                    .filter(|(own, _)| own.starts_with(key))
                    .map(|(_, id)| id)
                    .collect(),
            },
        };
        self.all.places.push(place);
        self.all.places.len() - 1
    }

    /// Puts the room of a layer into the place with this key. What an element has between its battens is known already.
    fn lay(
        &mut self,
        session: &Session,
        (key, name): (&str, impl FnOnce() -> String),
        layer: &Layer,
        (face, filled): (usize, Filled),
    ) {
        let hang = self.elements.get(key).map(|own| &own.hang);
        if hang.is_some() && has_filled_battens(layer) {
            return;
        }
        let is_weighed = hang.is_none_or(|hang| {
            let is_same = |own: &Spread| own.filled == filled;
            // An element of an earlier version only says that it has the layer.
            let is_built_in = |own: &Unmade| {
                own.material.trim() == layer.material.trim() && !own.beside.is_empty()
            };
            hang.spread.iter().any(is_same)
                || hang.spread.is_empty() && hang.unmade.iter().any(is_built_in)
        });
        let place = self.place(session, key, name);
        self.all.rooms.push(Room {
            is_weighed,
            ..Room::of_layer(layer, place, face, filled)
        });
    }

    /// What lies between the timbers of the elements, as their weight has it.
    fn between(&mut self, session: &Session) {
        let elements: Vec<(String, Vec<Filled>)> = (self.elements.iter())
            .map(|(key, own)| (key.clone(), own.hang.filled.clone()))
            .collect();
        for (key, filled) in elements {
            let place = self.place(session, &key, String::new);
            for own in filled {
                let face = self.all.rooms.len();
                self.all.rooms.push(Room::new(place, face, own));
            }
        }
    }
}

/// The elements as the drawing has them, or as they would be today if nobody knows for sure what is in one.
fn known(home: &Construction, today: Vec<BuiltElement>) -> BTreeMap<String, BuiltElement> {
    let is_sure = !home.elements.is_empty() && home.elements.iter().all(|own| !own.is_unsure);
    let elements = if is_sure {
        home.elements.clone()
    } else {
        today
    };
    let elements = elements.into_iter();
    elements.map(|own| (own.key.clone(), own)).collect()
}

impl Filled {
    pub(crate) fn in_roof<'a>(
        room: &'a frato_roof::Filling,
        material: &'a str,
    ) -> impl Iterator<Item = Self> + 'a {
        room.outlines.iter().map(move |outline| Self {
            material: material.trim().to_owned(),
            frame: room.frame,
            outline: outline.clone(),
            thickness: room.thickness,
            ends: room.cuts.clone(),
        })
    }

    pub(crate) fn in_wall(panel: &Panel, material: &str) -> Self {
        Self {
            material: material.trim().to_owned(),
            frame: panel.frame,
            outline: panel.outline.clone(),
            thickness: panel.thickness,
            ends: panel.bevels.iter().map(|bevel| bevel.plane).collect(),
        }
    }
}

impl Session {
    /// Everything of the drawing that fills room or is spread over it. What is meant are the walls, floors and roofs with
    /// one of these parts, or all of them.
    pub(crate) fn rooms_to_fill(
        &self,
        meant: Option<&BTreeSet<ElementId>>,
        language: Language,
    ) -> Result<Rooms, CommandError> {
        let mut all = Rooms {
            carriers: self.history.state().carriers(),
            ..Rooms::default()
        };
        for home in self.history.state().constructions.iter() {
            let from = all.rooms.len();
            match &home.recipe {
                Recipe::Walls(plan) => self.in_walls(home, plan, language, &mut all)?,
                Recipe::Floor(plan) => self.in_floor(home, plan, language, &mut all)?,
                Recipe::Roof(plan) => self.in_roof(home, plan, language, &mut all)?,
                _ => {}
            }
            self.find_near(home, &mut all, from)?;
        }
        if let Some(meant) = meant {
            let is_meant = |place: usize| {
                let own = all.places.get(place);
                own.is_some_and(|own| !own.parts.is_disjoint(meant))
            };
            let mut rooms = std::mem::take(&mut all.rooms);
            rooms.retain(|room| is_meant(room.place));
            all.rooms = rooms;
        }
        all.unsaid = self.without_filling(meant, language);
        let names = self.element_names();
        for place in &mut all.places {
            if let Some(name) = names.get(&place.key) {
                place.name.clone_from(name);
            }
        }
        Ok(all)
    }

    /// What may be in the way in the rooms of a construction from this one on. For what is between the timbers of an
    /// element it is the same as in its weight.
    fn find_near(
        &self,
        home: &Construction,
        all: &mut Rooms,
        from: usize,
    ) -> Result<(), CommandError> {
        let plan = self.with_engine(|engine| engine.plan().cloned()).flatten();
        let plan = plan.ok_or_else(crate::commands::busy)?;
        let mut groups: BTreeMap<(usize, bool, bool), Vec<usize>> = BTreeMap::new();
        for (at, room) in all.rooms.iter().enumerate().skip(from) {
            let kind = (room.place, room.is_layer, room.is_weighed);
            groups.entry(kind).or_default().push(at);
        }
        for ((place, ..), rooms) in groups {
            let filled = rooms.iter().filter_map(|at| all.rooms.get(*at));
            let filled: Vec<Filled> = filled.map(|room| room.filled.clone()).collect();
            let mut near = Self::near_rooms(&plan, home, &filled);
            near.extend(all.places.get(place).iter().flat_map(|own| &own.parts));
            for at in rooms {
                if let Some(room) = all.rooms.get_mut(at) {
                    room.near.clone_from(&near);
                }
            }
        }
        Ok(())
    }

    /// Those with timbers and no word about what is between them.
    fn without_filling(
        &self,
        meant: Option<&BTreeSet<ElementId>>,
        language: Language,
    ) -> Vec<[String; 2]> {
        // Keep the names that the wall and floor entries of this list use.
        let both = |name: String| [name.clone(), name];
        let languages = [Language::English, Language::German];
        let mut unsaid = Vec::new();
        for home in self.history.state().constructions.iter() {
            let is_there = |key: &str| {
                let mut parts = home.part_keys().filter(|(own, _)| own.starts_with(key));
                parts.any(|(_, id)| meant.is_none_or(|meant| meant.contains(&id)))
            };
            let has_open = |wall: &Wall| {
                let is_open =
                    |own: &Layer| own.role == LayerRole::Framing && own.fill.trim().is_empty();
                wall.layers.iter().any(is_open)
            };
            match &home.recipe {
                Recipe::Walls(plan) => {
                    let walls = plan.set.walls.iter();
                    let walls = walls
                        .filter(|wall| has_open(wall) && is_there(&format!("w{}/", wall.id.0)));
                    unsaid.extend(walls.map(|wall| both(plan.wall_name(wall.id.0, language))));
                }
                Recipe::Floor(plan)
                    if plan.between.is_empty() && is_there(&format!("f{}/", plan.number)) =>
                {
                    unsaid.push(both(plan.title(language)));
                }
                Recipe::Roof(plan) if plan.timbers => {
                    let roof = |language| {
                        if plan.name.is_empty() {
                            let label = t("roof", "Dach").get(language);
                            format!("{label} {}", plan.number)
                        } else {
                            plan.title(language)
                        }
                    };
                    let is_open = plan.layers.between.is_empty();
                    if is_open && is_there(&format!("r{}/", plan.number)) {
                        unsaid.push(languages.map(roof));
                    }
                    for (prefix, walls) in plan.cladding() {
                        if walls.set.walls.iter().any(has_open) && is_there(&prefix) {
                            let id = dormer_of(&prefix);
                            unsaid.push(languages.map(|language| {
                                let label = t("dormer", "Gaube").get(language);
                                let on = t("on", "auf").get(language);
                                format!("{label} {id} {on} {}", roof(language))
                            }));
                        }
                    }
                }
                _ => {}
            }
        }
        unsaid
    }

    fn in_walls(
        &self,
        home: &Construction,
        plan: &WallPlan,
        language: Language,
        all: &mut Rooms,
    ) -> Result<(), CommandError> {
        let output = plan.worked_out().map_err(CommandError::Refused)?;
        let mut own = Gathered {
            home,
            all,
            elements: known(home, plan.elements(&output)),
        };
        own.between(self);
        let key_of = |panel: &Panel| {
            let segment = output.segments.iter().find(|own| {
                own.wall == panel.wall
                    && own.in_gable == panel.in_gable
                    && Some(own.index) == panel.segment
            });
            let joint = segment.map_or("", |own| own.joint.as_str());
            let above = if panel.in_gable { "/g" } else { "" };
            format!("w{}/{joint}{above}", panel.wall.0)
        };
        let name = |wall: WallId| plan.wall_name(wall.0, language);
        // A wall without studs is no element, and what is in it counts all the same.
        for panel in output.fillings.iter().filter(|own| !is_air(&own.material)) {
            let key = key_of(panel);
            if own.elements.contains_key(&key) {
                continue;
            }
            let place = own.place(self, &format!("w{}/", panel.wall.0), || name(panel.wall));
            let face = own.all.rooms.len();
            let filled = Filled::in_wall(panel, &panel.material);
            own.all.rooms.push(Room::new(place, face, filled));
        }
        let mut faces: BTreeMap<(u32, bool, usize), usize> = BTreeMap::new();
        for panel in &output.spread {
            let layer = plan.wall(panel.wall.0);
            let layer = layer.and_then(|wall| wall.layers.get(panel.layer));
            let Some(layer) = layer.filter(|layer| is_spread(layer)) else {
                continue;
            };
            let key = key_of(panel);
            let key = if own.elements.contains_key(&key) {
                key
            } else {
                format!("w{}/", panel.wall.0)
            };
            let next = own.all.rooms.len();
            let face = faces.entry((panel.wall.0, panel.in_gable, panel.layer));
            let face = *face.or_insert(next);
            let filled = Filled::in_wall(panel, said(layer));
            own.lay(self, (&key, || name(panel.wall)), layer, (face, filled));
        }
        Ok(())
    }

    fn in_floor(
        &self,
        home: &Construction,
        plan: &FloorPlan,
        language: Language,
        all: &mut Rooms,
    ) -> Result<(), CommandError> {
        let output = plan.worked_out().map_err(CommandError::Refused)?;
        let today = plan.elements(&output);
        let keys: Vec<String> = today.iter().map(|own| own.key.clone()).collect();
        let reach = |own: &BuiltElement| {
            let reach = ([own.from, own.to], own.along);
            (!own.is_whole).then(|| (own.key.clone(), reach))
        };
        let reaches: BTreeMap<_, _> = today.iter().filter_map(reach).collect();
        let mut own = Gathered {
            home,
            all,
            elements: known(home, today),
        };
        own.between(self);
        let divided: BTreeMap<_, _> = own.elements.values().filter_map(reach).collect();
        let whole = format!("f{}/", plan.number);
        let mut layers: BTreeMap<(bool, usize), Vec<&LayerRoom>> = BTreeMap::new();
        for room in &output.rooms {
            let place = room.layer;
            let own = layers.entry((place.is_below, place.index)).or_default();
            own.push(room);
        }
        for ((is_below, index), rooms) in layers {
            let layers = if is_below { &plan.below } else { &plan.above };
            let (Some(layer), Some(first)) = (layers.get(index), rooms.first()) else {
                continue;
            };
            let Some(material) = filling_of(layer) else {
                continue;
            };
            let frame = output.frame.moved(output.frame.z() * first.up);
            let frame = frame.map_err(geometry_error)?;
            let mut pieces: Vec<(&str, Vec<Region>)> = Vec::new();
            if divided == reaches {
                for room in &rooms {
                    let key = room.element.and_then(|at| keys.get(at));
                    pieces.push((key.unwrap_or(&whole), room.outlines.clone()));
                }
            } else {
                // Elements of an earlier version: what of the layer lies in each of them.
                let outlines = rooms.iter().flat_map(|own| &own.outlines);
                let rings = outlines.flat_map(|own| seen_in(&frame, &frame, own));
                let mut rest = Field::new(&rings.collect::<Vec<_>>());
                for (key, (across, along)) in &divided {
                    let Some(along) = along else { continue };
                    let around = [rectangle(*across, *along)];
                    pieces.push((key, regions(&rest.within(&around))?));
                    rest = rest.without(&around);
                }
                if rest.area() > LEAST_REST || pieces.is_empty() {
                    pieces.push((&whole, regions(&rest)?));
                }
            }
            let face = own.all.rooms.len();
            for (key, outlines) in pieces {
                for outline in outlines {
                    let filled = Filled {
                        material: material.to_owned(),
                        frame,
                        outline,
                        thickness: layer.thickness,
                        ends: Vec::new(),
                    };
                    let name = || plan.title(language);
                    own.lay(self, (key, name), layer, (face, filled));
                }
            }
        }
        Ok(())
    }

    fn in_roof(
        &self,
        home: &Construction,
        plan: &RoofPlan,
        language: Language,
        all: &mut Rooms,
    ) -> Result<(), CommandError> {
        if !plan.timbers {
            return Ok(());
        }
        let whole = plan.whole().map_err(CommandError::Refused)?;
        let output = plan
            .list_output(&whole, Some((home, self.history.state())))
            .map_err(CommandError::Refused)?;
        let today = plan.built_elements(&whole, &output);
        let keys: Vec<String> = today.iter().map(|own| own.key.clone()).collect();
        let mut own = Gathered {
            home,
            all,
            elements: known(home, today),
        };
        own.between(self);
        let title = plan.title(language);
        let whole_key = format!("r{}/", plan.number);
        let dormer = |id: u32| {
            let key = format!("{whole_key}d{id}/");
            (key, plan.dormer_title(id, language))
        };
        // What was put into the assembly of an element with all its parts belongs to it.
        let dormers = own.elements.values().flat_map(|own| &own.hang.dormers);
        let dormers: Vec<DormerOn> = dormers.cloned().collect();
        let held = dormers.iter().filter_map(|dormer| {
            let key = self.holder_of(home, dormer, &own.all.carriers)?;
            Some((dormer.id, key.to_owned()))
        });
        let held: BTreeMap<u32, String> = held.collect();
        // The layers outside on a dormer are not in its weight either.
        let is_built_in = |id: u32, filled: &Filled| {
            let known = dormers.iter().find(|own| own.id == id);
            known.is_none_or(|own| own.rooms.iter().any(|room| room.filled == *filled))
        };
        let dormer = |id: u32| {
            let (key, name) = dormer(id);
            (held.get(&id).cloned().unwrap_or(key), name)
        };
        let key_of = |on: LaidOn, element: Option<usize>| match on {
            LaidOn::Dormer(id, _) => dormer(id),
            LaidOn::Ceiling => (
                format!("{whole_key}ceiling/"),
                format!(
                    "{title}, {}",
                    match language {
                        Language::English => "Ceiling",
                        Language::German => "Kehldecke",
                    }
                ),
            ),
            LaidOn::Side(_) => {
                let key = element.and_then(|at| keys.get(at));
                (key.unwrap_or(&whole_key).clone(), title.clone())
            }
        };
        // An element has its own already.
        for room in &output.covering.fillings {
            let frato_roof::LayerPlace::Between(index) = room.layer else {
                continue;
            };
            let is_known = room.element.is_some() && room.on.slope().is_some();
            let layer = plan.layers.between.get(index);
            let Some(layer) = layer.filter(|layer| !is_known && !is_air(said(layer))) else {
                continue;
            };
            let (key, name) = key_of(room.on, None);
            let place = own.place(self, &key, || name);
            for filled in Filled::in_roof(room, said(layer)) {
                let face = own.all.rooms.len();
                own.all.rooms.push(Room::new(place, face, filled));
            }
        }
        let mut faces = BTreeMap::new();
        for room in &output.covering.spread {
            let layer = plan.layer_at(room.layer);
            let Some((layer, material)) = layer.and_then(|own| Some((own, filling_of(own)?)))
            else {
                continue;
            };
            let (key, name) = key_of(room.on, room.element);
            for filled in Filled::in_roof(room, material) {
                let next = own.all.rooms.len();
                let face = *faces.entry((room.on, room.layer)).or_insert(next);
                match room.on {
                    LaidOn::Side(_) | LaidOn::Ceiling => {
                        own.lay(self, (&key, || name.clone()), layer, (face, filled));
                    }
                    LaidOn::Dormer(id, _) => {
                        let place = own.place(self, &key, || name.clone());
                        own.all.rooms.push(Room {
                            is_weighed: is_built_in(id, &filled),
                            ..Room::of_layer(layer, place, face, filled)
                        });
                    }
                }
            }
        }
        for (prefix, walls) in plan.cladding() {
            let output = walls.worked_out().map_err(CommandError::Refused)?;
            let id = dormer_of(&prefix);
            let (key, name) = dormer(id);
            let place = own.place(self, &key, || name);
            let between = output.fillings.iter();
            for panel in between.filter(|own| !is_air(&own.material)) {
                let face = own.all.rooms.len();
                let filled = Filled::in_wall(panel, &panel.material);
                own.all.rooms.push(Room::new(place, face, filled));
            }
            for panel in &output.spread {
                let layer = walls.wall(panel.wall.0);
                let layer = layer.and_then(|wall| wall.layers.get(panel.layer));
                if let Some(layer) = layer.filter(|layer| is_spread(layer)) {
                    let face = own.all.rooms.len();
                    let filled = Filled::in_wall(panel, said(layer));
                    own.all.rooms.push(Room {
                        is_weighed: is_built_in(id, &filled),
                        ..Room::of_layer(layer, place, face, filled)
                    });
                }
            }
        }
        Ok(())
    }
}

/// The number of the dormer whose parts have keys that begin with this.
pub(crate) fn dormer_of(prefix: &str) -> u32 {
    let id = prefix.trim_end_matches('/').rsplit_once('d');
    let id = id.and_then(|(_, id)| id.parse().ok());
    id.unwrap_or_default()
}

impl RoofPlan {
    pub(crate) fn dormer_title(&self, id: u32, language: Language) -> String {
        let name = t("dormer", "Gaube").get(language);
        format!("{}, {name} {id}", self.title(language))
    }
}

/// What lies in one plane with others as one outline, in the frame of the first.
pub(crate) fn united<'a>(rooms: impl Iterator<Item = &'a Filled>) -> Option<Field> {
    let mut frame: Option<Frame> = None;
    let mut outlines = Vec::new();
    for room in rooms {
        let plan = *frame.get_or_insert(room.frame);
        outlines.extend(seen_in(&plan, &room.frame, &room.outline));
    }
    frame.map(|_| Field::new(&outlines))
}

/// Whether an element is of a floor: there a layer is laid along its longer side.
pub(crate) fn is_floor(place: &Place) -> bool {
    place.key.starts_with('f')
}

/// In the order in which the elements are put up.
pub(crate) fn order_of(place: &Place) -> (bool, u32, PieceOf) {
    let mut key = place.key.chars();
    let kind = key.next();
    let number: String = key.take_while(char::is_ascii_digit).collect();
    let number = number.parse().unwrap_or_default();
    let of = match kind {
        Some('w') => PieceOf::Wall(number),
        Some('f') => PieceOf::Floor(number),
        _ => PieceOf::Roof(number),
    };
    (place.number.is_none(), place.number.unwrap_or_default(), of)
}
