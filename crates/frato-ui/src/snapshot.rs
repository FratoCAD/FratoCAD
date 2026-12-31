use std::{
    collections::{BTreeSet, HashMap, HashSet},
    path::PathBuf,
    rc::Rc,
    sync::Arc,
};

use frato_command::{
    AidView, Among, AssemblyView, BalanceView, CatalogPartView, CatalogView, CommandError,
    CommandHost, CommandSpec, CuttingChoice, DetailGroupView, DetailPicture, DocumentState,
    DrawingView, ElementView, FieldView, InsulationChoice, JointView, Language, LayoutField,
    LayoutView, ListKind, ListView, Message, NameView, ParamKind, ParamSpec, PartFilter,
    PlanSetView, PlanView, PresetView, SavedViewView,
};
use frato_geom::DVec3;
use serde_json::Value;

use crate::{
    folding::Entry,
    format, input,
    keys::{KeyChoice, KeyMap},
    texts,
    walls::{self, Floor, OpeningTarget, Other, Piece, Roof, TimberOpening, Wall},
    window,
};

/// A timber that is drawn longer than it can be seen to be by less than this shows the same length.
const SEEN: f64 = 0.05;

#[derive(Debug)]
struct OpeningAim {
    /// An actual click may intentionally have missed every visible opening.
    opening: Option<(u64, u64)>,
    selection: Vec<u64>,
}

/// What the session told us last. Asking it for every frame would copy the whole model each time,
/// so this is renewed only when the document's revision changes or a command ran, and after a mere
/// choice only what depends on the selection.
#[derive(Debug, Default)]
pub(crate) struct Snapshot {
    pub document: DocumentState,
    /// The file the drawing was made from. The window notes it, and it counts as long as the drawing
    /// has no file of its own.
    pub origin: Option<PathBuf>,
    /// The normal of the work plane. The caller says it, not the session.
    pub square: Option<DVec3>,
    /// The command whose button is marked, because a lesson asks for it. The window says it.
    pub pointed: Option<&'static str>,
    pub elements: Vec<ElementView>,
    pub joints: Vec<JointView>,
    pub presets: Vec<PresetView>,
    pub aids: Vec<AidView>,
    pub assemblies: Vec<AssemblyView>,
    pub views: Vec<SavedViewView>,
    /// The name of the saved view that was shown or saved last.
    pub view_here: String,
    /// An undone deletion makes the view current again, unless another one was chosen.
    deleted_here: Option<Arc<()>>,
    /// The list follows its own view even while another tab is open.
    list_view: Option<Arc<()>>,
    /// The plans that are kept in the drawing, in the order of their tabs.
    pub drawings: Vec<DrawingView>,
    pub plan_sets: Vec<PlanSetView>,
    pub walls: Vec<Wall>,
    /// The names of the storeys, from the lowest one up.
    pub storeys: Vec<String>,
    /// The names of the symbols for plans.
    pub symbols: Vec<String>,
    pub roofs: Vec<Roof>,
    pub floors: Vec<Floor>,
    /// The parts of elements of older versions of which it is not certain what is in them.
    pub unsure: BTreeSet<u64>,
    /// The parts of each wall, roof and so on.
    units: Vec<Vec<u64>>,
    /// By the names that can be typed for them, the walls first, then roofs, floors and the others.
    pub named_units: Vec<input::Unit>,
    /// Constructions of further kinds.
    pub others: Vec<Other>,
    /// The editable values and model-derived pick targets, by timber-framed wall.
    pub timber_openings: Vec<(u64, Vec<TimberOpening>, Vec<OpeningTarget>)>,
    timber_opening: Option<OpeningAim>,
    pub construction_link: Option<(crate::lists::ConstructionKey, frato_command::Text, u64)>,
    /// The plans that lie under the model.
    pub plans: Vec<PlanView>,
    /// The table of names.
    pub names: Vec<NameView>,
    /// The list of materials.
    pub materials: Vec<frato_command::MaterialView>,
    /// The own fields of the drawing.
    pub fields: Vec<FieldView>,
    /// The groups of construction details.
    pub groups: Vec<DetailGroupView>,
    /// The pictures of the group that is on the screen, by its id.
    pictures: Option<(String, Rc<Vec<DetailPicture>>)>,
    /// The parts of the catalogue, once somebody has looked at them.
    catalog: Option<Rc<CatalogView>>,
    /// How the element of a wall or floor hangs whose parts are selected.
    pub balance: Option<BalanceView>,
    /// Whether joined elements move and are selected together.
    pub joins: bool,
    /// In rising order.
    pub selection: Vec<u64>,
    /// The same as they were chosen. A line that names the selection means them in this order.
    chosen: Vec<u64>,
    /// The session's commands and the window's own.
    pub specs: Vec<CommandSpec>,
    /// The names of the steel profiles that go by their size.
    pub steel_profiles: Vec<String>,
    /// The keys of all of them.
    pub keys: KeyMap,
    element_ids: Vec<u64>,
    /// With the command each was made with.
    joint_ids: Vec<(u64, &'static str)>,
    places: HashMap<u64, usize>,
    /// The lengths of the finished parts, not rounded. Those still being worked out are missing.
    lengths: HashMap<u64, f64>,
    /// Timbers that are drawn beyond where they can be seen to end.
    drawn_longer: HashSet<u64>,
    /// The ends whose place a joint decides: the timber, whether it is its start, and the joint.
    held_ends: Vec<(u64, bool, u64)>,
    unavailable: HashMap<&'static str, Message>,
    /// The commands of the model that have a counterpart on the plan, and what that is called. Only while something is
    /// chosen on a plan, as that is what they would be meant for.
    pub on_plan: HashMap<&'static str, Message>,
    /// Something is chosen on the plan that is open.
    pub has_things: bool,
    /// A plan is open, so some words mean what is done on it.
    pub has_plan: bool,
    /// The attribute preview is shown instead of the current selection.
    pub previewing: bool,
    /// The lists of the parts that can be made.
    pub lists: Vec<ListKind>,
    /// How those are made up that have columns to choose.
    pub layouts: Vec<LayoutView>,
    pub layout_fields: Vec<LayoutField>,
    list: Option<ShownList>,
    plan: Option<ShownPlan>,
    fresh: bool,
    /// Counts how often something here was renewed.
    pub generation: u64,
}

/// The list that is on the screen, and what it was asked for.
#[derive(Debug)]
struct ShownList {
    id: String,
    group: Option<String>,
    storey: Option<String>,
    view: Option<String>,
    among: Among,
    by_element: bool,
    by_assembly: bool,
    list: Rc<Result<ListView, Message>>,
}

#[derive(Debug, Clone, PartialEq)]
enum PlanChoice {
    Cutting(CuttingChoice),
    Insulation(InsulationChoice),
}

/// The cutting plan on the screen, or the insulation, and what it was asked for.
#[derive(Debug)]
struct ShownPlan {
    choice: PlanChoice,
    group: Option<String>,
    storey: Option<String>,
    view: Option<String>,
    among: Among,
    list: Rc<Result<ListView, Message>>,
}

/// The sentence for the user in an error of the session, which came from this command.
pub(crate) fn reason(
    error: CommandError,
    command: Option<&CommandSpec>,
    specs: &[CommandSpec],
) -> Message {
    texts::quoted(&said(error, command, specs))
}

fn said(error: CommandError, command: Option<&CommandSpec>, specs: &[CommandSpec]) -> Message {
    match error {
        CommandError::Unknown(id) => texts::unknown_command(&id),
        CommandError::BadParameter { name, message } => {
            // The values of a joint come as `params.width`.
            let name = name.strip_prefix("params.").unwrap_or(&name);
            let params = command.into_iter().chain(specs);
            let params: Vec<&ParamSpec> = params
                .flat_map(|spec| spec.params)
                .filter(|param| param.name == name)
                .collect();
            // Some messages begin with the label already.
            let mut said = params.iter();
            let said = said.find(|param| message.de.starts_with(param.label.de));
            let Some(param) = said.or(params.first()) else {
                return message;
            };
            let named = |label: &str, message: String| {
                let (short, _) = texts::split_label(label);
                match message.strip_prefix(label) {
                    Some(rest) => format!("{short}{rest}"),
                    None => format!("{short}: {message}"),
                }
            };
            Message::new(
                named(param.label.en, message.en),
                named(param.label.de, message.de),
            )
        }
        CommandError::NotAvailable(message) | CommandError::Refused(message) => message,
    }
}

/// The ends of timbers that go to where the joint puts them, however long the timber is drawn. The session does
/// not say which end that is: it is the one nearer to the other timber.
fn held_ends(host: &dyn CommandHost, joint: &JointView) -> Vec<(u64, bool, u64)> {
    let of = |name: &str| joint.params.get(name).and_then(Value::as_u64);
    let (guest, host_of_it, are_both) = match joint.edit_command {
        "joint.trim" | "joint.tenon" | "joint.step" | "joint.dovetail" => {
            (of("guest"), of("host"), false)
        }
        "joint.ridge" | "joint.splice" | "joint.bridle" => (of("first"), of("second"), true),
        _ => (None, None, false),
    };
    let works = joint.enabled && joint.issue.is_none();
    let Some((guest, other)) = guest.zip(host_of_it).filter(|_| works) else {
        return Vec::new();
    };
    let line = |id: u64| {
        let place = host.place(id)?;
        Some((DVec3::from(place.start), DVec3::from(place.end)))
    };
    let Some((one, two)) = line(guest).zip(line(other)) else {
        return Vec::new();
    };
    let distance = |point: DVec3, (start, end): (DVec3, DVec3)| {
        let way = end - start;
        let along = (point - start).dot(way) / way.length_squared().max(1e-9);
        point.distance(start + way * along.clamp(0.0, 1.0))
    };
    let is_start = |own: (DVec3, DVec3), other| distance(own.0, other) < distance(own.1, other);
    let mut ends = vec![(guest, is_start(one, two), joint.id)];
    if are_both {
        ends.push((other, is_start(two, one), joint.id));
    }
    ends
}

impl Snapshot {
    pub fn plan_numbered(&self, id: u64) -> Option<&DrawingView> {
        self.drawings.iter().find(|plan| plan.id == id)
    }

    pub fn plan_set(&self, id: u64) -> Option<&PlanSetView> {
        self.plan_sets.iter().find(|set| set.id == id)
    }

    /// The plans as they stand in lists: a set is one entry, at the place of the first of its plans.
    pub fn plan_entries(&self) -> Vec<Entry> {
        let sets = self.plan_sets.iter().enumerate();
        let sets = sets.flat_map(|(at, set)| set.plans.iter().map(move |plan| (*plan, at)));
        let sets: HashMap<u64, usize> = sets.collect();
        let mut is_there = BTreeSet::new();
        let entries = self.drawings.iter().filter_map(|plan| {
            let at = sets.get(&plan.id);
            let Some((at, set)) = at.and_then(|at| Some((at, self.plan_sets.get(*at)?))) else {
                return Some(Entry::Single(plan.id));
            };
            is_there.insert(at).then(|| Entry::Group {
                id: set.id,
                items: set.plans.clone(),
            })
        });
        entries.collect()
    }

    /// Everything is asked for again.
    pub fn expire(&mut self) {
        self.fresh = false;
    }

    /// After a command, the revision alone does not tell whether a file was saved. If the command only
    /// selected something, it tells all there is to know.
    pub fn expire_after_command(&mut self, host: &dyn CommandHost) {
        if !self.differs_by_choice(&host.document()) {
            self.expire();
        }
    }

    /// Whether the drawing differs from what is known here by nothing but the selection.
    fn differs_by_choice(&self, now: &DocumentState) -> bool {
        now.revision != self.document.revision && now.content == self.document.content
    }

    pub fn set_keys(&mut self, choice: KeyChoice) {
        self.keys = KeyMap::new(choice, &self.specs);
    }

    /// The keys of a command as printed on the keyboard.
    pub fn shortcut(&self, spec: &CommandSpec, language: Language) -> Option<String> {
        self.keys.shown(spec, language)
    }

    /// Whether there is nothing in the drawing yet, neither parts nor plans.
    /// Whether there is nothing at all to see in the drawing.
    pub fn is_blank(&self) -> bool {
        self.is_empty()
            && self.aids.is_empty()
            && self.walls.is_empty()
            && self.roofs.is_empty()
            && self.floors.is_empty()
            && self.others.is_empty()
    }

    pub fn is_empty(&self) -> bool {
        self.elements.is_empty() && self.plans.is_empty()
    }

    /// The parts that are visible now.
    pub fn visible_parts(&self) -> Vec<u64> {
        let visible = self.elements.iter().filter(|element| element.visible);
        visible.map(|element| element.id).collect()
    }

    /// Resolve the name only when the list needs it. A deleted view can still come back through Undo.
    pub fn list_view(&self) -> Option<&str> {
        let identity = self.list_view.as_ref()?;
        self.views
            .iter()
            .find(|view| Arc::ptr_eq(&view.identity, identity))
            .map(|view| view.name.as_str())
    }

    pub fn choose_list_view(&mut self, name: Option<&str>) {
        self.list_view = name
            .and_then(|name| self.views.iter().find(|view| view.name == name))
            .map(|view| view.identity.clone());
    }

    fn update_views(&mut self, views: Vec<SavedViewView>, is_other_drawing: bool) {
        if is_other_drawing {
            // Opening a file gives all views fresh identities. Keep the old choice by name as before.
            let name = self.list_view().map(str::to_owned);
            self.views = views;
            self.choose_list_view(name.as_deref());
            self.deleted_here = None;
            return;
        }
        let current = if self.view_here.is_empty() {
            self.deleted_here.take()
        } else {
            self.deleted_here = None;
            self.views
                .iter()
                .find(|view| view.name == self.view_here)
                .map(|view| view.identity.clone())
        };
        if let Some(identity) = current {
            match views
                .iter()
                .find(|view| Arc::ptr_eq(&view.identity, &identity))
            {
                Some(view) => self.view_here.clone_from(&view.name),
                None => {
                    self.view_here.clear();
                    self.deleted_here = Some(identity);
                }
            }
        }
        self.views = views;
    }

    /// The names of all parts, and those that the drawing has a row for.
    pub fn used_names(&self) -> impl Iterator<Item = &str> {
        let rows = self.names.iter().filter(|row| !row.built_in);
        let rows = rows.map(|row| row.pattern.as_str());
        let elements = self.elements.iter().map(|element| element.name.as_str());
        elements.chain(rows.filter(|pattern| !pattern.contains('*')))
    }

    /// Returns true if the content changed.
    pub fn refresh(&mut self, host: &dyn CommandHost, window: &[CommandSpec]) -> bool {
        let document = host.document();
        let only_choice = self.fresh && self.differs_by_choice(&document);
        let is_known = document.revision == self.document.revision
            && document.content == self.document.content;
        let changed = !self.fresh || !is_known;
        let is_other_drawing = document.drawing != self.document.drawing;
        self.document = document;
        // This switch belongs to the session and not to the document.
        self.joins = host.joins();
        // It comes later than the selection if the solids are not built yet.
        if changed || self.balance.is_none() {
            self.balance = host.balance();
        }
        if !changed {
            return false;
        }
        self.fresh = true;
        self.generation += 1;
        if only_choice {
            self.choose(host);
            return true;
        }
        self.elements = host.elements();
        self.joints = host.joints();
        self.presets = host.presets();
        self.aids = host.aids();
        self.assemblies = host.assemblies();
        self.update_views(host.saved_views(), is_other_drawing);
        self.drawings = host.drawings();
        self.plan_sets = host.plan_sets();
        let constructions = host.constructions();
        self.walls = walls::read(&constructions);
        self.roofs = walls::roofs(&constructions);
        self.floors = walls::floors(&constructions);
        self.others = walls::others(&constructions);
        self.timber_opening = None;
        self.timber_openings = self
            .others
            .iter()
            .filter(|wall| wall.kind == "timberwall")
            .map(|wall| {
                let openings = wall.params.get("openings");
                let targets = wall.params.get("opening_targets");
                let openings = openings
                    .and_then(|own| serde_json::from_value(own.clone()).ok())
                    .unwrap_or_default();
                let targets = targets
                    .and_then(|own| serde_json::from_value(own.clone()).ok())
                    .unwrap_or_default();
                (wall.number, openings, targets)
            })
            .collect();
        self.unsure = walls::unsure(&constructions);
        self.named_units = self.names_of_units();
        let others = constructions.iter().filter(|own| own.kind != "walls");
        let others = others.map(|own| own.elements.clone());
        let walls = self.walls.iter().map(|wall| wall.elements().to_vec());
        self.units = walls.chain(others).collect();
        self.plans = host.plans();
        self.names = host.names();
        self.materials = host.materials();
        self.fields = host.fields();
        self.groups = host.detail_groups();
        self.pictures = None;
        self.catalog = None;
        self.lists = host.lists();
        self.layouts = host.layouts();
        self.layout_fields = host.layout_fields();
        self.storeys = host.storeys();
        self.symbols = host.symbols();
        self.list = None;
        self.plan = None;
        let own = window
            .iter()
            .filter(|spec| window::is_possible(spec, host.specs()));
        self.steel_profiles = host.steel_profiles();
        self.specs = host.specs().iter().chain(own).copied().collect();
        for spec in &mut self.specs {
            spec.shortcut = spec.shortcut.or_else(|| window::shortcut(spec.id));
        }
        self.set_keys(self.keys.choice.clone());

        self.element_ids = self.elements.iter().map(|element| element.id).collect();
        self.element_ids.sort_unstable();
        let joints = self.joints.iter();
        self.joint_ids = joints.map(|joint| (joint.id, joint.edit_command)).collect();
        self.joint_ids.sort_unstable();
        let places = self.elements.iter().enumerate();
        self.places = places.map(|(place, element)| (element.id, place)).collect();
        let elements = self.elements.iter();
        self.lengths = elements
            .filter_map(|element| Some((element.id, host.finished_length(element.id)?)))
            .collect();
        let bars = self.elements.iter().filter(|element| element.kind.is_bar());
        let is_longer = |element: &&ElementView| {
            let reaches = host.reaches(element.id);
            reaches.is_some_and(|(from, to)| from > SEEN || to < element.length - SEEN)
        };
        self.drawn_longer = bars.filter(is_longer).map(|element| element.id).collect();
        self.held_ends = self
            .joints
            .iter()
            .flat_map(|joint| held_ends(host, joint))
            .collect();
        self.choose(host);
        true
    }

    /// Asks for all that depends on the selection, besides [`Self::balance`].
    fn choose(&mut self, host: &dyn CommandHost) {
        self.chosen = host.chosen();
        self.selection.clone_from(&self.chosen);
        self.selection.sort_unstable();
        self.construction_link = crate::lists::construction_of(self);
        self.timber_opening
            .take_if(|aim| aim.selection != self.selection);
        for element in &mut self.elements {
            element.selected = self.selection.binary_search(&element.id).is_ok();
        }
        self.unavailable = host
            .specs()
            .iter()
            .filter_map(|spec| {
                let error = host.available(spec.id).err()?;
                Some((spec.id, reason(error, Some(spec), host.specs())))
            })
            .collect();
    }

    /// Asks for a list when it is shown, not with every change of the model.
    pub fn list(
        &mut self,
        host: &dyn CommandHost,
        id: &str,
        only: PartFilter<'_>,
    ) -> Rc<Result<ListView, Message>> {
        let shown = self.list.as_ref().filter(|shown| {
            let of = PartFilter {
                group: shown.group.as_deref(),
                storey: shown.storey.as_deref(),
                view: shown.view.as_deref(),
                among: shown.among,
                by_element: shown.by_element,
                by_assembly: shown.by_assembly,
            };
            shown.id == id && of == only
        });
        if let Some(shown) = shown {
            return Rc::clone(&shown.list);
        }
        let list = host.list_of(id, only);
        let list = Rc::new(list.map_err(|error| reason(error, None, &self.specs)));
        self.list = Some(ShownList {
            id: id.to_owned(),
            group: only.group.map(str::to_owned),
            storey: only.storey.map(str::to_owned),
            view: only.view.map(str::to_owned),
            among: only.among,
            by_element: only.by_element,
            by_assembly: only.by_assembly,
            list: Rc::clone(&list),
        });
        list
    }

    /// The cutting plan, asked for when it is shown like [`Self::list`].
    pub fn cutting(
        &mut self,
        host: &dyn CommandHost,
        choice: &CuttingChoice,
        only: PartFilter<'_>,
    ) -> Rc<Result<ListView, Message>> {
        self.plan(PlanChoice::Cutting(choice.clone()), only, || {
            host.cutting_plan(choice, only)
        })
    }

    /// The insulation and the membranes, asked for in the same way.
    pub fn insulation(
        &mut self,
        host: &dyn CommandHost,
        choice: &InsulationChoice,
        only: PartFilter<'_>,
    ) -> Rc<Result<ListView, Message>> {
        self.plan(PlanChoice::Insulation(*choice), only, || {
            host.insulation_list(choice, only)
        })
    }

    fn plan(
        &mut self,
        choice: PlanChoice,
        only: PartFilter<'_>,
        ask: impl FnOnce() -> Result<ListView, CommandError>,
    ) -> Rc<Result<ListView, Message>> {
        let shown = self.plan.as_ref().filter(|shown| {
            let of = PartFilter {
                group: shown.group.as_deref(),
                storey: shown.storey.as_deref(),
                view: shown.view.as_deref(),
                among: shown.among,
                ..only
            };
            shown.choice == choice && of == only
        });
        if let Some(shown) = shown {
            return Rc::clone(&shown.list);
        }
        let list = ask();
        let list = Rc::new(list.map_err(|error| reason(error, None, &self.specs)));
        self.plan = Some(ShownPlan {
            choice,
            group: only.group.map(str::to_owned),
            storey: only.storey.map(str::to_owned),
            view: only.view.map(str::to_owned),
            among: only.among,
            list: Rc::clone(&list),
        });
        list
    }

    /// The pictures of a group of details, one for each of them. They are drawn from walls that are
    /// built for it, so they are asked for when they are shown.
    pub fn pictures(&mut self, host: &dyn CommandHost, group: &str) -> Rc<Vec<DetailPicture>> {
        if let Some((_, pictures)) = self.pictures.as_ref().filter(|(id, _)| id == group) {
            return Rc::clone(pictures);
        }
        let pictures = Rc::new(host.detail_pictures(group));
        self.pictures = Some((group.to_owned(), Rc::clone(&pictures)));
        pictures
    }

    /// The parts of the catalogue. Their folder is read for it, so they are asked for when they are shown.
    pub fn catalog(&mut self, host: &dyn CommandHost) -> Rc<CatalogView> {
        let read = || Rc::new(host.catalog());
        Rc::clone(self.catalog.get_or_insert_with(read))
    }

    /// The parts of the catalogue as far as somebody has looked at them, see [`Self::catalog`].
    pub fn parts(&self) -> &[CatalogPartView] {
        self.catalog.as_ref().map_or(&[], |view| &view.parts)
    }

    /// The group of details that new walls are built with.
    pub fn chosen_group(&self) -> Option<&DetailGroupView> {
        self.groups.iter().find(|group| group.is_chosen)
    }

    /// The group that has this name in one of the languages.
    pub fn group_named(&self, name: &str) -> Option<&DetailGroupView> {
        let mut groups = self.groups.iter();
        groups.find(|group| [&group.name.de, &group.name.en].contains(&&name.to_owned()))
    }

    pub fn group(&self, id: &str) -> Option<&DetailGroupView> {
        self.groups.iter().find(|group| group.id == id)
    }

    pub fn spec(&self, id: &str) -> Option<&CommandSpec> {
        self.specs.iter().find(|spec| spec.id == id)
    }

    pub fn element(&self, id: u64) -> Option<&ElementView> {
        self.places
            .get(&id)
            .and_then(|place| self.elements.get(*place))
    }

    /// `Breite 100, Höhe 200`, to recognise a preset by.
    pub fn preset_values(&self, preset: &PresetView, language: Language) -> String {
        let params = self
            .spec(&preset.command)
            .map_or(&[][..], |spec| spec.params);
        let values = params.iter().filter_map(|param| {
            let value = preset.params.get(param.name)?;
            let shown = format::shown(param.kind, value, language, self);
            Some(format!("{} {shown}", texts::short_label(param, language)))
        });
        values.collect::<Vec<_>>().join(", ")
    }

    pub fn has_presets(&self, command: &str) -> bool {
        self.presets.iter().any(|preset| preset.command == command)
    }

    pub fn joint(&self, id: u64) -> Option<&JointView> {
        self.joints.iter().find(|joint| joint.id == id)
    }

    pub fn aid(&self, id: u64) -> Option<&AidView> {
        self.aids.iter().find(|aid| aid.id == id)
    }

    /// Whether all parts of a wall, a roof or the like are chosen.
    pub fn has_whole_selected(&self) -> bool {
        let is_chosen = |id: &u64| self.selection.binary_search(id).is_ok();
        let mut units = self.units.iter().filter(|parts| !parts.is_empty());
        units.any(|parts| parts.iter().all(is_chosen))
    }

    /// How many constructions of this kind there are, see [`input::KINDS`].
    pub fn count_of(&self, kind: &str) -> usize {
        match kind {
            "wall" => self.walls.len(),
            "roof" => self.roofs.len(),
            "floor" => self.floors.len(),
            _ => self.others.iter().filter(|own| own.kind == kind).count(),
        }
    }

    /// A roof by its number.
    pub fn roof(&self, number: u64) -> Option<&Roof> {
        self.roofs.iter().find(|roof| roof.number == number)
    }

    pub fn roof_of(&self, construction: u64) -> Option<&Roof> {
        let mut roofs = self.roofs.iter();
        roofs.find(|roof| roof.construction == construction)
    }

    /// The assembly an element belongs to directly.
    pub fn assembly_of(&self, element: u64) -> Option<u64> {
        let mut all = self.assemblies.iter();
        let own = all.find(|assembly| assembly.elements.contains(&element));
        own.map(|assembly| assembly.id)
    }

    /// Why a command cannot start. A command that works on elements starts without a selection: it
    /// asks for them.
    pub fn blocked(&self, spec: &CommandSpec) -> Option<&Message> {
        if self.has_plan && spec.id == "edit.delete" {
            return None;
        }
        self.on_plan
            .get(spec.id)
            .or_else(|| self.unavailable_for(spec))
    }

    pub fn unavailable_for(&self, spec: &CommandSpec) -> Option<&Message> {
        if matches!(spec.id, "wall.opening" | "timberwall.opening")
            && self.timber_opening().is_some()
        {
            return None;
        }
        let asks_for_elements = self.selection.is_empty()
            && !self.elements.is_empty()
            && spec
                .params
                .iter()
                .any(|param| param.kind == ParamKind::Elements && input::is_asked(spec, param));
        self.unavailable
            .get(window::session_command(spec.id))
            .filter(|_| !asks_for_elements)
    }

    pub fn aim_timber_opening(
        &mut self,
        origin: DVec3,
        direction: DVec3,
        span: Option<[f64; 2]>,
        timber: Option<(u64, DVec3)>,
    ) {
        let mut nearest = None;
        if let Some(span) = span {
            for (number, _, targets) in &self.timber_openings {
                let wall = self
                    .others
                    .iter()
                    .find(|own| own.kind == "timberwall" && own.number == *number);
                for target in targets {
                    let visible = wall
                        .and_then(|own| own.params.get("side_parts")?.get(target.side.to_string()))
                        .and_then(Value::as_array)
                        .is_some_and(|parts| {
                            parts
                                .iter()
                                .filter_map(Value::as_u64)
                                .any(|id| self.element(id).is_some_and(|part| part.visible))
                        });
                    if !visible {
                        continue;
                    }
                    let Some((on_timber, distance)) = target.hit(origin, direction, span, timber)
                    else {
                        continue;
                    };
                    let score = (!on_timber, distance);
                    if nearest.is_none_or(|(best, _)| score < best) {
                        nearest = Some((score, (*number, target.number)));
                    }
                }
            }
        }
        self.timber_opening = Some(OpeningAim {
            opening: nearest.map(|(_, key)| key),
            selection: self.selection.clone(),
        });
    }

    pub fn clear_timber_opening(&mut self) {
        self.timber_opening = None;
    }

    pub fn timber_opening(&self) -> Option<(u64, u64)> {
        if self.has_plan {
            return None;
        }
        if let Some(aim) = &self.timber_opening {
            return aim.opening;
        }
        let [part] = self.selection.as_slice() else {
            return None;
        };
        if self.element(*part).is_none_or(|part| !part.visible) {
            return None;
        }
        let mut found = self.timber_openings.iter().flat_map(|(wall, _, targets)| {
            targets.iter().filter_map(|target| {
                target
                    .bounds_timber(*part)
                    .then_some((*wall, target.number))
            })
        });
        let first = found.next()?;
        found.next().is_none().then_some(first)
    }

    pub fn context(&self, language: Language, reference: Option<DVec3>) -> input::Context<'_> {
        input::Context {
            language,
            reference,
            pointer: None,
            square: self.square,
            selection: &self.chosen,
            elements: &self.element_ids,
            units: &self.named_units,
            joints: &self.joint_ids,
        }
    }

    /// What a wall, a roof, a window and so on can be called on a line, and the elements that a wall, a floor or a roof is
    /// taken apart into.
    fn names_of_units(&self) -> Vec<input::Unit> {
        let mut units = Vec::new();
        let mut add = |name: &str, title: (String, String), elements: &[u64]| {
            units.push(input::Unit {
                name: name.to_owned(),
                title: Message::new(title.0, title.1),
                elements: elements.to_vec(),
            });
        };
        let title =
            |[en, de]: [&str; 2], number: u64| (format!("{en} {number}"), format!("{de} {number}"));
        let pieces = |words: [&str; 2], number: u64, apart: &[Piece]| {
            let pieces = apart.iter().map(|piece| {
                let (en, de) = title(words, number);
                let own = piece.number;
                (
                    piece.name.clone(),
                    (format!("{en} / {own}"), format!("{de} / {own}")),
                    piece.elements.clone(),
                )
            });
            pieces.collect::<Vec<_>>()
        };
        let (of_wall, of_floor) = (["Wall", "Wand"], ["Floor", "Decke"]);
        let of_roof = ["Roof", "Dach"];
        for wall in &self.walls {
            add(&wall.name, title(of_wall, wall.id), wall.elements());
            for (name, title, elements) in pieces(of_wall, wall.id, &wall.apart) {
                add(&name, title, &elements);
            }
        }
        for roof in &self.roofs {
            add(&roof.name, title(of_roof, roof.number), &roof.elements);
            for (name, title, elements) in pieces(of_roof, roof.number, &roof.apart) {
                add(&name, title, &elements);
            }
        }
        for floor in &self.floors {
            add(&floor.name, title(of_floor, floor.number), &floor.elements);
            for (name, title, elements) in pieces(of_floor, floor.number, &floor.apart) {
                add(&name, title, &elements);
            }
        }
        for other in &self.others {
            let is_door = other.params.get("kind").is_some_and(|kind| kind == "door");
            let is_on_wall = other.params.get("stand").is_some_and(|own| own == "wall");
            let words = match other.kind {
                "windows" if is_door => ["Door", "Tür"],
                "windows" => ["Window", "Fenster"],
                "stair" => ["Stair", "Treppe"],
                "canopy" if is_on_wall => ["Terrace roof", "Terrassendach"],
                "canopy" => ["Carport", "Carport"],
                "railing" => ["Guardrail", "Umwehrung"],
                "timberwall" => ["Timber-framed wall", "Fachwerkwand"],
                _ => continue,
            };
            add(&other.name, title(words, other.number), &other.elements);
        }
        units
    }

    /// The length of the finished part, not rounded. None while it is being worked out.
    pub fn finished_length(&self, id: u64) -> Option<f64> {
        self.lengths.get(&id).copied()
    }

    /// Whether cuts end this timber before its drawn end.
    pub fn is_drawn_longer(&self, id: u64) -> bool {
        self.drawn_longer.contains(&id)
    }

    /// The joint that says where this end of the timber is.
    pub fn held_end(&self, id: u64, is_start: bool) -> Option<u64> {
        let mut held = self.held_ends.iter();
        let held = held.find(|own| (own.0, own.1) == (id, is_start));
        held.map(|(.., joint)| *joint)
    }

    /// `#12 Sparren links`, or `#12` if the element has no name.
    pub fn element_name(&self, id: u64) -> String {
        match self.element(id) {
            Some(element) if !element.name.trim().is_empty() => {
                format!("#{id} {}", element.name.trim())
            }
            _ => format!("#{id}"),
        }
    }
}

/// Neither “selection” nor “all” names a particular part or means bare Delete.
pub(crate) enum Target {
    Omitted,
    Selection,
    All,
    Named,
}

/// How a command starts while the model is hidden by a plan.
pub(crate) enum PlanCommand {
    Run,
    Delete,
    Ask(Message),
}
