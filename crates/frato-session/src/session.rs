//! The session: owns the document, answers `CommandHost`, and feeds the viewport.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, Weak};

use frato_command::{
    AidView, AssemblyView, BalanceView, CatalogView, CommandError, CommandHost, CommandSpec,
    ConstructionView, CuttingChoice, DetailGroupView, DetailPicture, DocumentState, DrawingState,
    DrawingView, DrawnNumber, ElementKind, ElementView, FieldView, InsulationChoice, JointView,
    Language, LayoutField, LayoutView, ListKind, ListView, Message, NameView, Outcome, PartFilter,
    PlaceView, PlanSetView, PlanView, PresetView, SavedViewView, Table, Text, colour,
};
use frato_doc::History;
use frato_floor::PieceJoint;
use frato_geom::{DVec2, DVec3, Plane};
use frato_io_native::{Format, Package};
use frato_lists::CsvSettings;
use frato_materials::{Look, Material, Materials};
use frato_timber::{Element, ElementId, Joint, JointId, Kind, Model, Section};
use serde_json::Value;

use crate::catalog::Catalog;
use crate::checks::{Beside, Known, Unfinished};
use crate::clipboard::Clip;
use crate::detail_files::Profile;
use crate::detail_pictures::pictures;
use crate::doc::{Doc, FileDoc};
use crate::drawings::Pictures;
use crate::engine::{Engine, Plan};
use crate::geometry::Geometry;
use crate::joints::{self, told};
use crate::lifting_points::Kept;
use crate::modules::SPECS;
use crate::recipe::Recipe;
use crate::scene::{Scene, SceneItem, SceneOutline};
use crate::selection::Selection;
use crate::sheathing_rows::{Fastening, SheetFixing};
use crate::sheathing_view::Drawn;
use crate::storey_names::storeys;
use crate::visibility::Visibility;

/// What went wrong while building the solid of an element, for the user to read.
#[derive(Debug, Clone, PartialEq)]
pub struct EvaluationNote {
    pub element: u64,
    /// The joint whose cut failed, if the kernel could say which.
    pub joint: Option<u64>,
    pub message: Message,
}

/// A copy of the drawing, ready to be written by any thread. See [`Session::copy_job`].
pub struct CopyJob {
    format: Format,
    package: Result<Package<FileDoc>, Message>,
}

impl CopyJob {
    /// Writes the copy to `path`, atomically. It does not keep a `.bak` of what was there.
    pub fn write(&self, path: &std::path::Path) -> Result<(), Message> {
        let bytes = self
            .format
            .to_bytes(self.package.as_ref().map_err(Clone::clone)?)
            .map_err(|error| error.message().clone())?;
        frato_io_native::write_file(path, &bytes).map_err(|error| error.message().clone())
    }
}

pub(crate) const RECOVERY_ROWS: &str = "recovery/materials.json";
pub(crate) const RECOVERY_NOTE: &str = "recovery/materials.txt";

pub struct Session {
    pub(crate) history: History<Doc>,
    pub(crate) selection: Selection,
    pub(crate) visibility: Visibility,
    /// What imports into this drawing hid at once. When one is done again, so is that.
    pub(crate) covers: BTreeSet<ElementId>,
    /// What the command at work mirrors where it stands, and in which plane. Its next step takes that away.
    pub(crate) mirrored: Option<(BTreeSet<ElementId>, Plane)>,
    pub(crate) path: Option<PathBuf>,
    pub(crate) last_folder: Option<PathBuf>,
    pub(crate) exports: crate::exports::Exports,
    /// Entries of the file that this version does not know; written back unchanged.
    pub(crate) extras: BTreeMap<String, Vec<u8>>,
    /// Keys of `model.json` that this version does not know.
    pub(crate) rest: BTreeMap<String, Value>,
    pub(crate) engine: RefCell<Engine>,
    pub(crate) selection_columns: RefCell<Option<crate::by_value::Columns>>,
    /// The fasteners of the sheets, with the state of the drawing they were reckoned for.
    pub(crate) fastening: RefCell<Option<(Weak<Doc>, Arc<Fastening>)>>,
    /// Their rows as the view shows them.
    pub(crate) drawn_rows: RefCell<Option<Drawn>>,
    /// What the elements weigh, by their keys.
    pub(crate) weights: RefCell<HashMap<String, Kept>>,
    pub(crate) format: Format,
    pub(crate) csv: CsvSettings,
    /// The language of the window, if there is one.
    pub(crate) spoken: Option<Language>,
    /// The language of the names that the command at work gives, see `naming.rs`.
    pub(crate) names_in: Option<Language>,
    /// The drawing of which it was said that it keeps names in another language.
    pub(crate) told_names: Option<u64>,
    /// The drawing of which it was said that windows and openings are counted together.
    pub(crate) told_counting: Option<u64>,
    /// The highest number that a plan of a drawing had, by the number of the drawing. Undo does not lower it.
    pub(crate) last_drawing: Option<(u64, u64)>,
    /// The highest number that a thing put on a plan had, by the numbers of the drawing and the plan.
    pub(crate) last_things: std::collections::HashMap<(u64, u64), u64>,
    /// What the materials are: the rows of the drawing, then those of the profile, then ours.
    pub(crate) materials: Materials,
    /// A file that `file.new` starts from instead of an empty drawing.
    pub(crate) template: Option<PathBuf>,
    /// What the plans for bars and for boards take from the settings when the command is not given it.
    pub(crate) usual_bars: CuttingChoice,
    pub(crate) usual_boards: CuttingChoice,
    /// Whether what lies on a wall goes aside with it when nobody says so.
    pub(crate) usual_along: bool,
    /// What new constructions are made of.
    pub(crate) usual: crate::usual::UsualValues,
    /// The group of details from the settings of which it was said that it is no longer there.
    pub(crate) told_group: Option<String>,
    /// How the pieces of a joist meet in a new floor.
    pub(crate) usual_joist_joint: PieceJoint,
    /// The lorries of the settings, as `load.plan` reads them.
    pub(crate) usual_vehicles: Option<String>,
    /// The glass and the bars of new windows, as they stand in the settings.
    pub(crate) usual_window: [String; 2],
    /// The groups of construction details that are kept for all drawings.
    pub(crate) profile: Profile,
    /// The states of groups that were kept while this drawing was open. A lower one in the drawing means
    /// that the change was undone.
    pub(crate) kept_here: BTreeMap<String, u32>,
    /// The user's rows from the profile.
    profile_materials: Vec<Material>,
    // The drawing keeps the folder rows that supplied its parts. Keep the
    // layer separate until writing: flattening can change word/alias priority.
    pub(crate) carried: BTreeMap<String, Material>,
    pub(crate) folder_names: BTreeMap<String, Option<(u8, String)>>,
    /// The firm and the title blocks from the profile.
    pub(crate) sheet_profile: crate::title_blocks::SheetProfile,
    /// Symbols for plans, kept for all drawings.
    pub(crate) symbols: crate::drawings::Symbols,
    pub(crate) logo: Option<Arc<frato_drawing::Logo>>,
    /// The user's own lists from the profile.
    pub(crate) layouts: Vec<frato_lists::ListLayout>,
    /// Counts the drawings opened so far.
    drawing: u64,
    /// Counts the document states handed to the engine.
    pub(crate) generation: u64,
    pub(crate) revision: u64,
    pub(crate) scene_revision: u64,
    /// How many of the revisions only selected something else.
    choices: u64,
    /// How many of the scene's revisions only selected something else.
    scene_choices: u64,
    /// How often finished work of the background was taken in.
    arrivals: u64,
    /// What was copied last or came from the clipboard of the system.
    pub(crate) clip: Option<Clip>,
    pub(crate) catalog: Catalog,
    /// Joined elements work as one. A state of the session, not of the file.
    pub(crate) join_mode: bool,
    scene: Option<Arc<Scene>>,
    /// What the checks for clashes have asked so far, see [`Known`] for how long it stays.
    pub(crate) known_clashes: Arc<Mutex<Known>>,
    /// The check that goes on beside the caller, or its answer until the command asks for it.
    pub(crate) beside: Option<Beside>,
    /// The solids that the check waits for.
    pub(crate) unfinished: Option<Unfinished>,
    /// What the plans of the drawing look like.
    pub(crate) pictures: Pictures,
}

impl Session {
    /// An empty document. `geometry` builds the solids, on as many threads as the machine has
    /// processors up to four, and on half of them, up to eight, if it has more: the kernel has eight threads, and the
    /// window needs one too.
    pub fn new(geometry: Arc<dyn Geometry>) -> Self {
        let workers = std::thread::available_parallelism().map_or(2, |n| {
            let all = n.get();
            all.min(4).max((all / 2).min(8))
        });
        Self::with_workers(geometry, workers)
    }

    pub fn with_workers(geometry: Arc<dyn Geometry>, workers: usize) -> Self {
        let mut session = Self {
            history: History::new(Doc::default()),
            selection: Selection::default(),
            covers: BTreeSet::new(),
            mirrored: None,
            visibility: Visibility::default(),
            path: None,
            last_folder: None,
            extras: BTreeMap::new(),
            rest: BTreeMap::new(),
            exports: Default::default(),
            engine: RefCell::new(Engine::new(geometry, workers)),
            selection_columns: RefCell::default(),
            fastening: RefCell::default(),
            drawn_rows: RefCell::default(),
            weights: RefCell::default(),
            format: crate::doc::newest_format(),
            csv: CsvSettings::german(),
            spoken: None,
            names_in: None,
            told_names: None,
            told_counting: None,
            last_drawing: None,
            last_things: std::collections::HashMap::new(),
            profile_materials: Vec::new(),
            carried: BTreeMap::new(),
            folder_names: BTreeMap::new(),
            layouts: Vec::new(),
            materials: Materials::default(),
            template: None,
            usual_bars: CuttingChoice::default(),
            usual_along: false,
            usual_joist_joint: PieceJoint::default(),
            usual_vehicles: None,
            usual_boards: CuttingChoice {
                boards: true,
                ..CuttingChoice::default()
            },
            usual: crate::usual::UsualValues {
                materials: crate::UsualMaterials::without_window(),
                ..crate::usual::UsualValues::default()
            },
            told_group: None,
            usual_window: Default::default(),
            profile: Profile::default(),
            sheet_profile: crate::title_blocks::SheetProfile::default(),
            symbols: crate::drawings::Symbols::default(),
            logo: None,
            kept_here: BTreeMap::new(),
            drawing: 0,
            generation: 0,
            revision: 0,
            scene_revision: 0,
            choices: 0,
            scene_choices: 0,
            arrivals: 0,
            clip: None,
            catalog: Catalog::default(),
            join_mode: true,
            scene: None,
            known_clashes: Arc::default(),
            beside: None,
            unfinished: None,
            pictures: Pictures::default(),
        };
        session.document_replaced(BTreeSet::new());
        session
    }

    /// The drawing as it goes into a file. Besides `model.json` there are the entries of unknown
    /// kinds and the points of the plans. With the format that holds all of it.
    pub(crate) fn package(&self, template: bool) -> Result<(Format, Package<FileDoc>), Message> {
        let doc = self.history.state();
        let rows = crate::taking_out::travelling(doc, &self.materials, false, template)?;
        let mut package = self.raw_package();
        package.document.materials = crate::doc::listed(rows.iter());
        Ok((doc.format_with(&rows), package))
    }

    fn raw_package(&self) -> Package<FileDoc> {
        let doc = self.history.state();
        let mut extras = self.extras.clone();
        for (name, bytes) in doc.plans.entries() {
            extras.insert(name, bytes.as_ref().clone());
        }
        let document = FileDoc::of(doc, &self.visibility.without_guests(), &self.rest);
        Package { document, extras }
    }

    /// The user's own rows of the list of materials, from the profile. Rows that make no sense are
    /// dropped. They stand below the rows of the drawing and above the ones that ship.
    pub fn set_profile_materials(&mut self, rows: Vec<Material>) {
        self.profile_materials = rows;
        self.weigh();
        self.weights.borrow_mut().clear();
        self.pictures.clear();
        // The parts may look different now.
        self.scene_revision += 1;
    }

    /// The user's rows from the profile as they are now. The window writes them to the settings when
    /// they differ from what is stored.
    pub fn profile_materials(&self) -> &[Material] {
        &self.profile_materials
    }

    pub(crate) fn weigh(&mut self) {
        let doc = self.history.state();
        let live = &self.catalog.shelf.materials;
        let mut folder: Vec<_> = self.carried.values().cloned().collect();
        // Prices are looked up separately, never carried with a drawing.
        let mut extra = Vec::new();
        let mut retained: BTreeMap<_, _> = self.carried.keys().zip(&mut folder).collect();
        for row in live {
            if let Some(known) = retained.get_mut(&row.name.to_lowercase()) {
                known.price = row.price;
            } else {
                extra.push(row.clone());
            }
        }
        folder.extend(extra);
        self.materials = Materials::with_folder(&doc.materials, &self.profile_materials, &folder);
        let indices: BTreeMap<_, _> = self
            .carried
            .keys()
            .enumerate()
            .map(|(i, k)| (k, i))
            .collect();
        for (name, original) in &self.folder_names {
            let hit = original
                .as_ref()
                .and_then(|(rank, key)| Some((*rank, *indices.get(key)?)));
            self.materials.bind_folder(name, hit);
        }
        for name in crate::taking_out::material_names(doc) {
            if self.folder_names.contains_key(&name) {
                continue;
            }
            let original = match self.materials.find(&name) {
                Some((row, frato_materials::Layer::Folder)) => {
                    let key = row.name.to_lowercase();
                    let mut copy = row.clone();
                    copy.price = None;
                    self.carried.entry(key.clone()).or_insert(copy);
                    self.materials.folder_rank(&name).map(|rank| (rank, key))
                }
                // A user may remove an overriding row explicitly.
                Some((_, frato_materials::Layer::Drawing | frato_materials::Layer::Profile)) => {
                    continue;
                }
                _ => None,
            };
            self.folder_names.insert(name, original);
        }
        self.catalog.differences = self.material_differences();
    }

    /// The file that `file.new` starts from; the new drawing has none of its name, so saving never
    /// overwrites the template. One that cannot be read leaves an empty drawing and a remark.
    pub fn set_template(&mut self, template: Option<PathBuf>) {
        self.template = template;
    }

    /// What a plan for bars, or one for boards, takes when it is not told it. What cannot be is left out and
    /// returned with the reason.
    pub fn set_usual_cutting(&mut self, mut choice: CuttingChoice) -> Vec<(&'static str, Message)> {
        let wrong = self.check_cutting(&choice);
        for (name, _) in &wrong {
            match *name {
                "stock" => choice.stock = None,
                "kerf" => choice.kerf = None,
                "trim" => choice.trim = None,
                _ => choice.trim_end = None,
            }
        }
        if choice.boards {
            self.usual_boards = choice;
        } else {
            self.usual_bars = choice;
        }
        wrong
    }

    /// The two of them, bars first.
    pub fn usual_cutting(&self) -> [&CuttingChoice; 2] {
        [&self.usual_bars, &self.usual_boards]
    }

    /// The glass and the glazing bars that a new window gets when nobody types them, as one would type them. What makes no
    /// sense counts as none.
    pub fn set_usual_window(&mut self, glass: &str, bars: &str) {
        self.usual_window = [glass, bars].map(str::to_owned);
    }

    /// The same with the names of the parameters of `windows.create`.
    pub fn usual_window(&self) -> [(&'static str, &str); 2] {
        let [glass, bars] = &self.usual_window;
        [("glass", glass), ("bars", bars)]
    }

    /// Everything needed to write the drawing as a copy, without touching the session: the work of
    /// compressing and writing can then happen on another thread. The copy is a file like any other
    /// `.frato` file. The session's file name and its unsaved mark stay as they are.
    pub fn copy_job(&self) -> CopyJob {
        let (format, mut package) = self.recovery_package();
        self.export_rows(&mut package.document);
        CopyJob {
            format,
            package: Ok(package),
        }
    }

    // Never let a refusal to flatten materials prevent a crash copy. The
    // drawing stays as it is. Keep the external winners separately so that
    // restoring without the original share still gives the same weights.
    pub(crate) fn recovery_package(&self) -> (Format, Package<FileDoc>) {
        self.package(false).unwrap_or_else(|why| {
            let mut raw = self.raw_package();
            let names = crate::taking_out::material_names(self.history.state());
            let mut external = BTreeMap::new();
            for name in names {
                if let Some((
                    row,
                    frato_materials::Layer::Folder | frato_materials::Layer::Profile,
                )) = self.materials.find(&name)
                {
                    let mut row = row.clone();
                    row.price = None;
                    external.insert(row.name.to_lowercase(), row);
                }
            }
            let mut rows: Vec<_> = external.into_values().collect();
            if let Ok(bytes) = serde_json::to_vec(&rows) {
                raw.extras.insert(RECOVERY_ROWS.into(), bytes);
            }
            rows.extend(self.history.state().materials.iter().cloned());
            raw.extras.insert(
                RECOVERY_NOTE.into(),
                format!("{}\n{}\n", why.en, why.de).into_bytes(),
            );
            (self.history.state().format_with(&rows), raw)
        })
    }

    pub fn set_csv_settings(&mut self, settings: CsvSettings) {
        self.csv = settings;
    }

    /// The selected elements, in id order.
    pub fn selection(&self) -> Vec<u64> {
        self.selection.iter().map(|id| id.0).collect()
    }

    /// Takes in finished work of the background threads. Call it once per frame; it does not
    /// wait. True if the scene changed, also if a list or a check has waited for that work before.
    pub fn poll(&mut self) -> bool {
        let changed = self.engine.get_mut().poll();
        if changed {
            self.scene_revision += 1;
            self.arrivals += 1;
        }
        changed
    }

    /// Waits until all background work is done. For tests and headless use.
    pub fn wait_idle(&mut self) {
        self.engine.get_mut().wait_idle();
        self.poll();
    }

    /// True if the numbers of the current state are ready: part lists, numbering and STEP export
    /// then answer without waiting. As of the last `poll`; ask again after it while this is false.
    pub fn lists_ready(&self) -> bool {
        self.with_engine(|engine| engine.parts_ready())
            .unwrap_or(false)
    }

    /// True while solids are still being built, and until `poll` has told of the last of them.
    pub fn busy(&self) -> bool {
        self.with_engine(|engine| !engine.is_idle() || engine.has_news())
            .unwrap_or(false)
    }

    /// Of how many elements the solids are finished, and how many elements there are, while some are being built.
    pub fn progress(&self) -> Option<(usize, usize)> {
        self.with_engine(|engine| engine.progress()).flatten()
    }

    /// Another number as soon as another drawing is open.
    pub fn drawing(&self) -> u64 {
        self.drawing
    }

    pub fn scene_revision(&self) -> u64 {
        self.scene_revision
    }

    /// Whether the drawing holds this element, also if it is hidden or not built yet.
    pub fn contains(&self, element: u64) -> bool {
        self.history.state().contains(ElementId(element))
    }

    /// Changes with everything in the scene but the choice.
    fn scene_content(&self) -> u64 {
        self.scene_revision.saturating_sub(self.scene_choices)
    }

    /// Visibility, material colours and document changes, but not the arrival of display geometry.
    pub(crate) fn selection_content(&self) -> u64 {
        self.scene_content().saturating_sub(self.arrivals)
    }

    /// The visible elements with their meshes. Cheap if nothing changed since the last call, or only the
    /// choice.
    pub fn scene(&mut self) -> Arc<Scene> {
        if let Some(scene) = &self.scene
            && scene.revision == self.scene_revision
        {
            return Arc::clone(scene);
        }
        let content = self.scene_content();
        let scene = match self.scene.take() {
            Some(mut scene) if scene.content == content => {
                let sheathing = self.drawn_rows();
                // Copied only if somebody still holds the old one.
                let marked = Arc::make_mut(&mut scene);
                marked.revision = self.scene_revision;
                marked.sheathing = sheathing;
                for item in marked.items.iter_mut().chain(&mut marked.blanks) {
                    item.selected = self.selection.contains(&ElementId(item.id));
                }
                scene
            }
            _ => Arc::new(self.build_scene()),
        };
        self.scene = Some(Arc::clone(&scene));
        scene
    }

    fn build_scene(&mut self) -> Scene {
        let sheathing = self.drawn_rows();
        let doc = self.history.state();
        let content = self.scene_content();
        let engine = self.engine.get_mut();
        let current = engine.plan_is_current();
        let mut names = doc.names.resolver();
        // Thousands of parts, but only a few materials.
        let mut looks: HashMap<&str, Look> = HashMap::new();
        let (mut items, mut blanks) = (Vec::new(), Vec::new());
        let mut pending = 0;
        for (id, element) in doc.model.elements() {
            if self.visibility.is_hidden(id) {
                continue;
            }
            let done = engine.last_good(id).cloned();
            pending += usize::from(done.is_none());
            let mesh = done.as_ref().map(|done| Arc::clone(&done.mesh));
            let Some(mesh) = mesh.or_else(|| engine.blank(id)) else {
                continue;
            };
            let fresh = current
                && engine
                    .plan()
                    .and_then(|plan| plan.part(id))
                    .and_then(|part| engine.evaluated(&part.key))
                    .zip(done.as_ref())
                    .is_some_and(|(now, done)| Arc::ptr_eq(now, done));
            let material = element.attributes.material.as_str();
            let look = looks.entry(material);
            let look = *look.or_insert_with(|| self.materials.look(material));
            let list = if done.is_some() {
                &mut items
            } else {
                &mut blanks
            };
            list.push(SceneItem {
                id: id.0,
                mesh,
                frame: element.frame,
                selected: self.selection.contains(&id),
                look,
                paint: names.colour_of(&element.attributes),
                stale: !fresh,
            });
        }
        let is_shown = |id: &u64| {
            let id = ElementId(*id);
            doc.contains(id) && !self.visibility.is_hidden(id)
        };
        let fasteners = engine.plan().map_or(&[][..], |plan| &plan.fasteners);
        let fasteners = fasteners.iter().filter(|item| {
            doc.model.joint(JointId(item.joint)).is_some() && item.elements.iter().any(is_shown)
        });
        let outlines = doc.constructions.iter().filter(|construction| {
            let mut parts = construction.parts().map(|(_, id)| id).peekable();
            parts.peek().is_none() || parts.any(|id| !self.visibility.is_hidden(id))
        });
        let outlines = outlines.flat_map(|construction| {
            let is_drawn = construction.part_keys().next().is_none()
                || matches!(construction.recipe, Recipe::Window(_));
            let outlines = construction.outlines.iter();
            outlines.map(move |corners| SceneOutline {
                construction: construction.id,
                corners: corners.clone(),
                is_drawn,
            })
        });
        let labels = doc.names.labels.as_ref().map(|labels| {
            let parts = doc
                .model
                .elements()
                .filter(|(id, _)| !self.visibility.is_hidden(*id));
            let labelled = parts.filter_map(|(id, element)| labels.at(doc, id, element));
            labelled.collect::<Vec<_>>()
        });
        Scene {
            revision: self.scene_revision,
            content,
            fasteners: fasteners.cloned().collect(),
            items,
            blanks,
            pending,
            aids: doc.aids.scene(),
            dimensions: (doc.aids).dimensions(&doc.model, |id| self.visibility.is_hidden(id)),
            outlines: outlines.collect(),
            plans: doc.plans.scene(),
            labels: labels.unwrap_or_default(),
            sheathing,
        }
    }

    /// Problems with building solids, one per element that failed. Elements still being built are
    /// not mentioned.
    pub fn evaluation_notes(&self) -> Vec<EvaluationNote> {
        self.with_engine(|engine| notes_of(engine, &self.history.state().model))
            .unwrap_or_default()
    }

    pub(crate) fn with_engine<R>(&self, f: impl FnOnce(&mut Engine) -> R) -> Option<R> {
        self.engine.try_borrow_mut().ok().map(|mut e| f(&mut e))
    }

    /// Tells the views that other elements are selected, and that nothing else has changed.
    pub(crate) fn selection_changed(&mut self) {
        self.selection_ordered();
        self.scene_revision += 1;
        self.scene_choices += 1;
    }

    /// Tells the views that the same elements are selected in another order. The scene shows no order.
    pub(crate) fn selection_ordered(&mut self) {
        self.revision += 1;
        self.choices += 1;
    }

    /// Tells the engine and the views that the document is a new state.
    pub(crate) fn document_changed(&mut self) {
        self.selection_columns.get_mut().take();
        self.generation += 1;
        self.revision += 1;
        self.scene_revision += 1;
        // The bodies of the new state have their whole time.
        self.unfinished = None;
        self.weigh();
        let snapshot = self.history.snapshot();
        self.visibility.prune(|id| snapshot.contains(id));
        self.engine.get_mut().request(self.generation, snapshot);
    }

    /// The document was replaced as a whole (new, open, start of the session).
    pub(crate) fn document_replaced(&mut self, hidden: BTreeSet<ElementId>) {
        self.drawing += 1;
        self.kept_here.clear();
        self.carried.clear();
        self.folder_names.clear();
        self.known_clashes = Arc::default();
        self.pictures.clear();
        self.stop_preparing();
        self.selection = Selection::default();
        self.covers.clear();
        self.visibility = Visibility::new(hidden);
        self.document_changed();
    }

    /// Takes selected elements out that no longer exist. True if the selection changed.
    pub(crate) fn clean_selection(&mut self) -> bool {
        let doc = self.history.state();
        let before = self.selection.len();
        self.selection.retain(|id| doc.contains(*id));
        before != self.selection.len()
    }

    fn element_view(
        &self,
        id: ElementId,
        element: &Element,
        doc: &Doc,
        (bought, fastening): (&HashSet<ElementId>, &Fastening),
    ) -> ElementView {
        let (kind, length, width, height) = match &element.kind {
            Kind::Beam { section, length } => (
                match section {
                    Section::Rect { .. } => ElementKind::Beam,
                    Section::Round { .. } => ElementKind::RoundBeam,
                },
                *length,
                section.width(),
                section.height(),
            ),
            Kind::Panel { outline, thickness } => {
                let (mut low, mut high) = (
                    frato_geom::DVec2::splat(f64::MAX),
                    frato_geom::DVec2::splat(f64::MIN),
                );
                for corner in outline.outer() {
                    low = low.min(*corner);
                    high = high.max(*corner);
                }
                (
                    ElementKind::Panel,
                    (high.x - low.x).max(0.0),
                    (high.y - low.y).max(0.0),
                    *thickness,
                )
            }
            Kind::Body(body) => {
                let size = body.size();
                let kind = if body.profile.is_some() {
                    ElementKind::SteelBeam
                } else {
                    ElementKind::Body
                };
                (kind, size.x, size.y, size.z)
            }
        };
        let cut_length = || {
            let engine = self.engine.try_borrow().ok()?;
            let plan = engine.plan().filter(|_| engine.plan_is_current())?;
            engine.length_to_saw(plan.part(id)?)
        };
        let a = &element.attributes;
        ElementView {
            id: id.0,
            kind,
            name: a.name.clone(),
            group: a.group.clone(),
            subgroup: a.subgroup.clone(),
            storey: a.storey.clone(),
            material: a.material.clone(),
            colour: a.colour.map(colour::to_hex).unwrap_or_default(),
            comment: a.comment.clone(),
            user: doc.own_values(id, element),
            length,
            width,
            height,
            profile: element.profile().map(|p| p.to_string()).unwrap_or_default(),
            cut_length: cut_length(),
            auxiliary: doc.role(element) == frato_timber::Role::Auxiliary,
            bought: bought.contains(&id),
            visible: !self.visibility.is_hidden(id),
            selected: self.selection.contains(&id),
            part_number: doc.number(crate::doc::PRODUCTION, id),
            order_number: doc.number(crate::doc::ORDER, id),
            fastening: fastening.sheets.get(&id).map(SheetFixing::said),
        }
    }
}

fn notes_of(engine: &Engine, model: &frato_timber::Model) -> Vec<EvaluationNote> {
    let Some(plan) = engine.plan() else {
        return Vec::new();
    };
    plan.parts
        .iter()
        .filter_map(|planned| {
            let done = engine.evaluated(&planned.key);
            let undrawn = done.map(|done| (done, done.undrawn()));
            if let Some((done, (missing @ 1.., of))) = undrawn
                && done.flaw().is_none()
            {
                let (element, name) = (planned.id, model.called(planned.id));
                return Some(EvaluationNote {
                    element: element.0,
                    joint: None,
                    message: Message::new(
                        format!("{name} is not drawn completely: {missing} of its {of} faces could not be shown."),
                        format!("{name} ist nicht ganz zu sehen: {missing} von {of} Flächen ließen sich nicht zeichnen."),
                    ),
                });
            }
            if let Some(done) = done.filter(|done| done.flaw().is_some()) {
                let (element, name) = (planned.id, model.called(planned.id));
                let (en, de) = match done.known_volume() {
                    Some(_) => (
                        "Its volume is what its surface encloses.",
                        "Sein Volumen ist das, was die Oberfläche umschließt.",
                    ),
                    None => (
                        "Lists take the volume of its raw timber.",
                        "Listen rechnen mit dem Volumen des Rohlings.",
                    ),
                };
                if done.is_too_large() {
                    return Some(EvaluationNote {
                        element: element.0,
                        joint: None,
                        message: Message::new(
                            format!("Element {name} has too many faces to be made into a solid. It is only shown, without joints. {en}"),
                            format!("Bauteil {name} hat zu viele Flächen für einen Körper. Es wird nur gezeigt, ohne Verbindungen. {de}"),
                        ),
                    });
                }
                return Some(EvaluationNote {
                    element: element.0,
                    joint: None,
                    message: Message::new(
                        format!("No solid can be made from the shape of element {name}. It is only shown, without joints. {en}"),
                        format!("Aus der Form von Bauteil {name} lässt sich kein Körper bilden. Es wird nur gezeigt, ohne Verbindungen. {de}"),
                    ),
                });
            }
            let error = engine.failure(&planned.key)?;
            let joint = error
                .cut
                .and_then(|index| planned.part.cuts.get(index))
                .map(|cut| cut.joint);
            let (element, name) = (planned.id, model.called(planned.id));
            let message = match joint {
                Some(joint) => Message::new(
                    format!("Joint {joint} could not be built: {error}"),
                    format!(
                        "Die Verbindung {joint} ließ sich nicht herstellen: {}",
                        error.german
                    ),
                ),
                None => Message::new(
                    format!("Element {name} could not be built: {error}"),
                    format!(
                        "Das Holz {name} ließ sich nicht herstellen: {}",
                        error.german
                    ),
                ),
            };
            Some(EvaluationNote {
                element: element.0,
                joint: joint.map(|j| j.0),
                message,
            })
        })
        .collect()
}

fn joint_issue(
    plan: Option<&Plan>,
    notes: &[EvaluationNote],
    model: &Model,
    joint: &Joint,
) -> Option<Message> {
    let id = joint.id;
    plan.and_then(|plan| plan.issues.get(&id))
        .and_then(|list| list.first())
        .map(|kind| told(model, &joint.elements(), kind))
        .or_else(|| {
            notes
                .iter()
                .find(|note| note.joint == Some(id.0))
                .map(|note| note.message.clone())
        })
}

impl CommandHost for Session {
    fn selection_preview(
        &self,
        rounds: &serde_json::Value,
        active: &str,
    ) -> frato_command::SelectionPreview {
        self.preview_rounds(rounds, active)
    }

    fn chosen(&self) -> Vec<u64> {
        self.selection.in_order().iter().map(|id| id.0).collect()
    }

    fn specs(&self) -> &[CommandSpec] {
        &SPECS
    }

    fn speak(&mut self, language: Language) {
        if self.spoken == Some(language) {
            return;
        }
        self.spoken = Some(language);
        if self.csv.language != language {
            self.csv = match language {
                Language::German => CsvSettings::german(),
                Language::English => CsvSettings::international(),
            };
        }
    }

    fn available(&self, id: &str) -> Result<(), CommandError> {
        self.check_available(id, true)
    }

    fn prepare(&mut self, id: &str, params: &Value) -> bool {
        id == "model.check"
            && (self.read_args(id, params)).is_ok_and(|(args, _)| self.prepare_check(&args))
    }

    fn question(&mut self, id: &str, params: &Value) -> Option<Message> {
        (id == "sheet.plans")
            .then(|| self.question_about_plans(params))
            .flatten()
    }

    fn stop_preparing(&mut self) {
        self.beside = None;
        self.unfinished = None;
    }

    fn execute(&mut self, id: &str, params: &Value) -> Result<Outcome, CommandError> {
        // The one place that all commands pass: notes of one kind are one sentence, and the single
        // notes stay in the details.
        self.run(id, params).map(|mut outcome| {
            // BTLx already groups by cause. Batch edits name each joint once;
            // folding would repeat those notes in the command details.
            if id == "file.export_btlx" || id == "joint.edit" && params.get("joints").is_some() {
                return outcome;
            }
            let (notes, folded) = frato_command::group_notes(std::mem::take(&mut outcome.notes));
            outcome.notes = notes;
            outcome.details.extend(folded);
            outcome
        })
    }

    fn drawing_folder(&self) -> Option<PathBuf> {
        self.last_folder.clone()
    }

    fn document(&self) -> DocumentState {
        DocumentState {
            path: self.path.clone(),
            modified: self.history.modified(),
            undo: self.history.undo_name().cloned(),
            redo: self.history.redo_name().cloned(),
            revision: self.revision,
            content: self.revision.saturating_sub(self.choices) + self.arrivals,
            state: self.history.state_id(),
            drawing: self.drawing,
        }
    }

    fn elements(&self) -> Vec<ElementView> {
        let doc = self.history.state();
        let (bought, fastening) = (doc.bought(), self.fastening());
        doc.model
            .elements()
            .map(|(id, element)| self.element_view(id, element, doc, (&bought, &fastening)))
            .collect()
    }

    fn place(&self, element: u64) -> Option<PlaceView> {
        let element = self.history.state().model.element(ElementId(element))?;
        let (corner, length) = match &element.kind {
            Kind::Beam { length, .. } => (DVec3::ZERO, *length),
            Kind::Body(body) => (DVec3::ZERO, body.size().x),
            Kind::Panel { outline, .. } => {
                let corners = outline.outer().iter().copied();
                let low = corners.clone().reduce(DVec2::min)?;
                let high = corners.reduce(DVec2::max)?;
                (low.extend(0.0), high.x - low.x)
            }
        };
        let frame = &element.frame;
        let start = frame.point_to_world(corner);
        let bounds = element.bounds()?;
        Some(PlaceView {
            start: start.to_array(),
            end: (start + frame.x() * length).to_array(),
            axis: frame.x().to_array(),
            up: frame.z().to_array(),
            low: bounds.min.to_array(),
            high: bounds.max.to_array(),
        })
    }

    fn finished_length(&self, element: u64) -> Option<f64> {
        let engine = self.engine.try_borrow().ok()?;
        let plan = engine.plan().filter(|_| engine.plan_is_current())?;
        let planned = plan.part(ElementId(element))?;
        // The rounded one is there as soon as the solid is done.
        engine.length_to_saw(planned)?;
        let finished = engine.finished_length(planned);
        Some(finished.unwrap_or_else(|| planned.part.gross_length()))
    }

    fn reaches(&self, element: u64) -> Option<(f64, f64)> {
        let engine = self.engine.try_borrow().ok()?;
        let plan = engine.plan().filter(|_| engine.plan_is_current())?;
        engine.span(plan.part(ElementId(element))?)
    }

    fn joints(&self) -> Vec<JointView> {
        let doc = self.history.state();
        let (plan, notes) = self
            .with_engine(|engine| {
                (
                    engine.plan().filter(|_| engine.plan_is_current()).cloned(),
                    notes_of(engine, &doc.model),
                )
            })
            .unwrap_or_default();
        let wedges = doc.constructions.wedges();
        let lines = crate::references::lines(doc);
        // Just after an edit or undo the last plan can belong to a different
        // drawing state. An old dowel must not change its name while we wait.
        let pegs = match &plan {
            None => crate::joints::placed_pegs(&doc.model),
            Some(plan) => plan
                .fasteners
                .iter()
                .filter(|item| {
                    matches!(
                        item.hardware,
                        crate::hardware::Hardware::Fastener {
                            kind: frato_timber::FastenerKind::Peg,
                            ..
                        }
                    )
                })
                .map(|item| JointId(item.joint))
                .collect(),
        };
        let mut by_rule = crate::element_screws_list::by_rule(doc);
        doc.model
            .joints()
            .map(|joint| {
                let mut described = joints::describe(&doc.model, &joint.params);
                let references =
                    crate::references::shown(doc, &lines, joint, &mut described.params);
                JointView {
                    id: joint.id.0,
                    label: if wedges.contains(&joint.id) {
                        Text::new("Wedge beside riser", "Keil neben Setzstufe")
                    } else if pegs.contains(&joint.id) {
                        crate::fasteners::kind_name(frato_timber::FastenerKind::Peg)
                    } else {
                        described.label
                    },
                    elements: joint.elements().iter().map(|e| e.0).collect(),
                    enabled: joint.enabled,
                    issue: joint_issue(plan.as_deref(), &notes, &doc.model, joint),
                    edit_command: described.command,
                    params: described.params,
                    references,
                    by_rule: by_rule.remove(&joint.id),
                }
            })
            .collect()
    }

    fn is_worked_out(&self) -> bool {
        self.with_engine(Engine::is_worked_out).unwrap_or(false)
    }

    fn presets(&self) -> Vec<PresetView> {
        let all = self.history.state().presets.iter();
        all.flat_map(|(command, named)| {
            named.iter().map(|(name, params)| PresetView {
                command: command.clone(),
                name: name.clone(),
                params: Value::Object(params.clone()),
            })
        })
        .collect()
    }

    fn lists(&self) -> Vec<ListKind> {
        let mut kinds = crate::lists::kinds();
        kinds.extend(self.profile_layouts().iter().map(|own| ListKind {
            id: own.id.clone(),
            title: Message::new(own.name_en.clone(), own.name_de.clone()),
        }));
        kinds
    }

    fn layouts(&self) -> Vec<LayoutView> {
        self.layout_views()
    }

    fn layout_fields(&self) -> Vec<LayoutField> {
        Session::layout_fields(self)
    }

    fn list_of(&self, id: &str, only: PartFilter<'_>) -> Result<ListView, CommandError> {
        self.list_view(id, only)
    }

    fn sheet_view(&self) -> frato_command::SheetView {
        Session::sheet_view(self)
    }

    fn title_picture(
        &self,
        name: &str,
        kind: frato_command::TitleKind,
    ) -> Option<frato_command::SheetPicture> {
        self.title_view(name, kind)
    }

    fn cutting_plan(
        &self,
        choice: &CuttingChoice,
        only: PartFilter<'_>,
    ) -> Result<ListView, CommandError> {
        self.cutting_view(choice, only)
    }

    fn insulation_list(
        &self,
        choice: &InsulationChoice,
        only: PartFilter<'_>,
    ) -> Result<ListView, CommandError> {
        self.insulation_view(choice, only)
    }

    fn check_cutting(&self, choice: &CuttingChoice) -> Vec<(&'static str, Message)> {
        self.wrong_in(choice)
    }

    fn check_text(&self, command: &str, param: &str, text: &str) -> Result<(), Message> {
        match (command, param) {
            ("load.plan", "vehicles") => crate::loads::check_vehicles(text),
            ("windows.create", "bars") => crate::window_order::check_bars(text),
            _ => Ok(()),
        }
    }

    fn symbols(&self) -> Vec<String> {
        self.symbol_names()
    }

    fn storeys(&self) -> Vec<String> {
        let storeys = storeys(self.history.state()).into_iter();
        storeys.map(|(name, _)| name).collect()
    }

    fn clipboard(&self) -> Option<String> {
        self.clip_text()
    }

    fn set_clipboard(&mut self, text: &str) -> Result<(), Message> {
        self.take_clip(text)
    }

    fn catalog(&self) -> CatalogView {
        self.catalog_view()
    }

    fn look_at_catalog(&mut self) {
        self.renew_catalog();
    }

    fn steel_profiles(&self) -> Vec<String> {
        frato_timber::SteelProfile::listed().collect()
    }

    fn catalog_remark(&self, part: &str) -> Option<String> {
        self.remark_of(part)
    }

    fn joins(&self) -> bool {
        self.join_mode()
    }

    fn assemblies(&self) -> Vec<AssemblyView> {
        self.assembly_views()
    }

    fn constructions(&self) -> Vec<ConstructionView> {
        self.construction_views()
    }

    fn balance(&self) -> Option<BalanceView> {
        self.balance_view()
    }

    fn detail_groups(&self) -> Vec<DetailGroupView> {
        self.group_views()
    }

    fn detail_pictures(&self, group: &str) -> Vec<DetailPicture> {
        self.shown_group(group).map(pictures).unwrap_or_default()
    }

    fn assembly_list(&self) -> Result<Table, CommandError> {
        self.build_assembly_list()
    }

    fn saved_views(&self) -> Vec<SavedViewView> {
        self.saved_view_list()
    }

    fn drawings(&self) -> Vec<DrawingView> {
        self.drawing_views()
    }

    fn plan_sets(&self) -> Vec<PlanSetView> {
        self.plan_set_views()
    }

    fn drawing_sheet(&mut self, drawing: u64) -> Option<DrawingState> {
        self.drawing_state(drawing)
    }

    fn drawing_part_at(&mut self, drawing: u64, place: [f64; 2]) -> Option<u64> {
        self.drawing_part(drawing, place)
    }

    fn drawing_name_at(&mut self, drawing: u64, place: [f64; 2]) -> Option<String> {
        self.drawing_name(drawing, place)
    }

    fn drawing_number(
        &mut self,
        drawing: u64,
        number: DrawnNumber,
        says: &Value,
    ) -> Option<String> {
        self.number_on_plan(drawing, number, says)
    }

    fn aids(&self) -> Vec<AidView> {
        let doc = self.history.state();
        doc.aids.views(&doc.model)
    }

    fn plans(&self) -> Vec<PlanView> {
        self.history.state().plans.views()
    }

    fn names(&self) -> Vec<NameView> {
        self.name_views()
    }

    fn materials(&self) -> Vec<frato_command::MaterialView> {
        self.material_views()
    }

    fn fields(&self) -> Vec<FieldView> {
        self.field_views()
    }
}
