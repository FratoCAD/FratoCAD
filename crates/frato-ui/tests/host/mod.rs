//! The real session behind the window, on a geometry that needs no kernel: everything has the looks of
//! its blank, and its volume behind the planes that cut it off.

#![allow(
    dead_code,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

mod plans;

use std::{
    cell::{Cell, RefCell},
    path::PathBuf,
    sync::Arc,
};

use frato_command::{
    AidView, AssemblyView, BalanceView, CatalogView, CommandError, CommandHost, CommandSpec,
    ConstructionView, DetailGroupView, DetailPicture, DocumentState, DrawingState, DrawingView,
    ElementView, FieldView, JointView, Language, LayoutField, LayoutView, ListKind, ListView,
    Message, NameView, Outcome, PartFilter, PlaceView, PlanSetView, PlanView, PresetView,
    SavedViewView,
};
use frato_geom::brep::{Face, Piece, Surface};
use frato_geom::{Aabb, Brep, Convex, Cut, DVec3, Frame, Mesh, Plane, Shape};
use frato_session::{
    Evaluated, Geometry, GeometryError, SPECS, Session, Solid, StepHead, StepItem, StepShape,
    StepShapes,
};
use frato_timber::Part;
pub use plans::Plans;
use serde_json::{Value, json};
use tempfile::TempDir;

/// With `drawn`, the mesh is a whole box with its faces and edges, enough for sheets and plans.
struct Boxes {
    drawn: bool,
}

impl Geometry for Boxes {
    fn evaluate(&self, part: &Part) -> Result<Evaluated, GeometryError> {
        Ok(Evaluated {
            solid: Solid::new(part.blank.clone()),
            volume: volume_behind_planes(part),
            mesh: Arc::new(box_around(&part.blank, self.drawn)),
        })
    }

    /// Of the box around the blank, which is the blank for everything with straight edges and square corners.
    fn centroid(&self, solid: &Solid) -> Result<DVec3, GeometryError> {
        let blank = solid.get::<Shape>();
        let blank = blank.ok_or_else(|| GeometryError::new("foreign solid"))?;
        let corners = box_around(blank, false).positions;
        Ok(corners.iter().sum::<DVec3>() / corners.len() as f64)
    }

    fn corners(&self, solid: &Solid) -> Result<Vec<DVec3>, GeometryError> {
        let blank = solid.get::<Shape>();
        let blank = blank.ok_or_else(|| GeometryError::new("foreign solid"))?;
        Ok(box_around(blank, false).positions)
    }

    fn bounds(&self, solid: &Solid, frame: &Frame) -> Result<Aabb, GeometryError> {
        let blank = solid.get::<Shape>();
        let blank = blank.ok_or_else(|| GeometryError::new("foreign solid"))?;
        let corners = box_around(blank, false).positions.into_iter();
        let around = Aabb::around(corners.map(|corner| frame.point_to_world(corner)));
        around.ok_or_else(|| GeometryError::new("no corners"))
    }

    fn step(&self, _: &StepHead<'_>, items: &[StepItem<'_>]) -> Result<String, GeometryError> {
        Ok(items
            .iter()
            .map(|item| format!("{}\n", item.name))
            .collect())
    }

    /// A ball for every line, by the name in it: what [`Self::step`] writes comes back like this.
    fn read_step(&self, text: &str) -> Result<StepShapes, GeometryError> {
        let surface = Surface::Sphere {
            frame: Frame::WORLD,
            radius: 50.0,
        };
        let ball = Face {
            surface,
            forward: true,
            loops: vec![],
        };
        let brep = Brep {
            tolerance: 1e-3,
            faces: vec![ball],
            pieces: vec![Piece {
                shells: vec![vec![0]],
            }],
            ..Brep::default()
        };
        let shapes = text.lines().map(|name| StepShape {
            name: Some(name.to_owned()),
            brep: brep.clone(),
            places: vec![Frame::WORLD],
        });
        Ok(StepShapes {
            shapes: shapes.collect(),
            missing: vec![],
        })
    }
}

/// Of a squared timber what the planes leave, of everything else all of the blank.
fn volume_behind_planes(part: &Part) -> f64 {
    let Shape::Block { frame, size } = &part.blank else {
        return part.blank.volume();
    };
    let planes = part.cuts.iter().filter_map(|cut| match &cut.cut {
        Cut::Trim(plane) => {
            let at = frame.point_to_local(plane.origin());
            Some(Plane::new(at, frame.vector_to_local(plane.normal())).unwrap())
        }
        Cut::Remove(_) => None,
    });
    let mut left = Convex::block(DVec3::ZERO, *size);
    for plane in planes {
        left = left.and_then(|wood| wood.behind(&plane));
    }
    left.map_or(0.0, |wood| wood.volume())
}

/// The corners in the order of their bits: x, y, z.
fn box_around(blank: &Shape, drawn: bool) -> Mesh {
    let (frame, low, high): (Frame, DVec3, DVec3) = match blank {
        Shape::Block { frame, size } => (*frame, DVec3::ZERO, *size),
        Shape::Prism {
            frame,
            region,
            height,
        } => {
            // The pane in a frame does not begin at the corner of its outline.
            let corners = || region.outer().iter().map(|corner| corner.extend(0.0));
            let low = corners().fold(DVec3::MAX, DVec3::min);
            let high = corners().fold(DVec3::MIN, DVec3::max);
            (*frame, low, high.with_z(*height))
        }
        Shape::Cylinder {
            frame,
            radius,
            height,
        } => {
            let edge = DVec3::new(*radius, *radius, 0.0);
            (*frame, -edge, edge.with_z(*height))
        }
        Shape::Body { frame, brep } => {
            let around = brep.bounds().unwrap();
            (*frame, around.min, around.max)
        }
    };
    let corner = |bits: u8| {
        let pick = |bit: u8, low: f64, high: f64| if bits & bit == 0 { low } else { high };
        frame.point_to_world(DVec3::new(
            pick(1, low.x, high.x),
            pick(2, low.y, high.y),
            pick(4, low.z, high.z),
        ))
    };
    let positions: Vec<DVec3> = (0..8).map(corner).collect();
    if !drawn {
        return Mesh {
            positions,
            normals: vec![DVec3::Z; 8],
            triangles: vec![[0, 1, 2], [1, 3, 2]],
            ..Mesh::default()
        };
    }
    let centre = positions.iter().copied().sum::<DVec3>() / 8.0;
    let bits = [1u8, 2, 4];
    let (mut triangles, mut faces) = (Vec::new(), Vec::new());
    for (axis, own) in bits.iter().enumerate() {
        let (u, v) = (bits[(axis + 1) % 3], bits[(axis + 2) % 3]);
        for side in 0..2u32 {
            let base = if side == 1 { *own } else { 0 };
            let quad = [base, base | u, base | u | v, base | v];
            let at = |bit: u8| positions[usize::from(bit)];
            let middle = quad.iter().map(|bit| at(*bit)).sum::<DVec3>() / 4.0;
            let normal = (at(quad[1]) - at(quad[0])).cross(at(quad[2]) - at(quad[0]));
            let out = normal.dot(middle - centre) > 0.0;
            let corners = quad.map(u32::from);
            let [a, b, c, d] = corners;
            if out {
                triangles.extend([[a, b, c], [a, c, d]]);
            } else {
                triangles.extend([[a, c, b], [a, d, c]]);
            }
            faces.extend([axis as u32 * 2 + side; 2]);
        }
    }
    let mut edges = Vec::new();
    for low in 0..8u8 {
        for bit in bits {
            if low & bit == 0 {
                edges.push(vec![
                    positions[usize::from(low)],
                    positions[usize::from(low | bit)],
                ]);
            }
        }
    }
    Mesh {
        positions,
        normals: vec![DVec3::Z; 8],
        triangles,
        triangle_faces: faces,
        edges,
    }
}

/// The session, with a record of what the window asked of it.
pub struct Host {
    pub session: Session,
    pub log: Vec<(String, Value)>,
    /// The commands that the session refused, with its answer.
    pub refusals: Vec<(String, String)>,
    /// How often the elements were read.
    pub element_calls: Cell<usize>,
    pub preview_calls: Cell<usize>,
    /// What the next command says besides its own remarks, and what it keeps for the messages.
    pub notes: Vec<Message>,
    pub details: Vec<Message>,
    /// As if the solids were still being worked out.
    pub is_working: bool,
    /// Checks go on beside the window until this is false. What they were asked last is in `beside`.
    pub is_checking: bool,
    pub beside: Value,
    /// From where to where this element goes when it is cut; this geometry does not cut.
    pub cut: Option<(u64, (f64, f64))>,
    /// Kept plans that are made up.
    pub plans: Plans,
    /// The names of the symbols for plans.
    pub symbols: Vec<String>,
    specs: Vec<CommandSpec>,
}

impl Default for Host {
    fn default() -> Self {
        Self {
            session: Session::with_workers(Arc::new(Boxes { drawn: false }), 2),
            log: Vec::new(),
            refusals: Vec::new(),
            element_calls: Cell::new(0),
            preview_calls: Cell::new(0),
            notes: Vec::new(),
            details: Vec::new(),
            is_working: false,
            is_checking: false,
            beside: Value::Null,
            cut: None,
            plans: Plans::default(),
            symbols: Vec::new(),
            specs: SPECS.to_vec(),
        }
    }
}

impl Host {
    /// The same, with boxes that a sheet or a plan can be drawn of.
    pub fn drawn() -> Self {
        Self {
            session: Session::with_workers(Arc::new(Boxes { drawn: true }), 2),
            ..Self::default()
        }
    }

    /// Runs a command without writing it down.
    pub fn run(&mut self, id: &str, params: &Value) -> Value {
        let result = self.session.execute(id, params);
        self.session.wait_idle();
        let outcome = result.unwrap_or_else(|error| panic!("{id} {params}: {error:?}"));
        outcome.value
    }

    /// A small roof truss of eight elements, numbered, with nothing selected.
    ///
    /// The joints are 1: rafter on purlin, 2: ridge, 3: post into tie beam, 4: brace on post, which
    /// has lost its partner.
    pub fn truss() -> Self {
        let mut host = Self::default();
        let beams = [
            (
                "Zerrbalken",
                [-3000.0, -60.0, 0.0],
                [3000.0, -60.0, 0.0],
                120,
                200,
            ),
            (
                "Sparren links",
                [-3374.1016, -40.0, -65.9877],
                [90.0, -40.0, 1934.0123],
                80,
                180,
            ),
            (
                "Sparren rechts",
                [3374.1016, 40.0, -65.9877],
                [-90.0, 40.0, 1934.0123],
                80,
                180,
            ),
            (
                "Hängepfosten",
                [-50.0, -50.0, 200.0],
                [-50.0, -50.0, 1700.0],
                100,
                100,
            ),
            (
                "Pfette",
                [-1440.0, -1500.0, 900.0],
                [-1440.0, 1500.0, 900.0],
                120,
                160,
            ),
            (
                "Pfette",
                [1560.0, -1500.0, 900.0],
                [1560.0, 1500.0, 900.0],
                120,
                160,
            ),
            (
                "Kopfband",
                [50.0, -40.0, 700.0],
                [750.0, -40.0, 1300.0],
                80,
                100,
            ),
        ];
        for (name, start, end, width, height) in beams {
            let params = json!({"start": start, "end": end, "width": width, "height": height,
                "name": name, "material": "C24"});
            host.run("beam.create", &params);
        }
        host.run(
            "beam.round",
            &json!({"start": [-2900, 0, -2400], "end": [-2900, 0, 0], "diameter": 160,
                "name": "Stütze", "material": "GL24h"}),
        );
        let groups = [
            ("Binder 1", json!([1, 2, 3, 4, 7])),
            ("Pfetten", json!([5, 6])),
        ];
        for (group, elements) in groups {
            host.run(
                "edit.attributes",
                &json!({"elements": elements, "group": group}),
            );
        }
        for (id, params) in [
            (
                "joint.birdsmouth",
                json!({"rafter": 2, "purlin": 5, "depth": 70}),
            ),
            ("joint.ridge", json!({"first": 2, "second": 3})),
            (
                "joint.tenon",
                json!({"guest": 4, "host": 1, "width": 40, "length": 80}),
            ),
            ("joint.trim", json!({"guest": 7, "host": 4})),
            ("modify.move", json!({"elements": [7], "by": [0, 300, 0]})),
            ("list.number", json!({})),
        ] {
            host.run(id, &params);
        }
        host.select(&[]);
        host
    }

    /// The truss with a plan under it, for the commands that work on one.
    pub fn truss_on_a_plan() -> Self {
        let mut host = Self::truss();
        let plan = folder().join("Plan.dxf");
        let line = "0\nSECTION\n2\nENTITIES\n0\nLINE\n8\n0\n10\n0\n20\n0\n11\n6000\n21\n0\n";
        std::fs::write(&plan, format!("{line}0\nENDSEC\n0\nEOF\n")).unwrap();
        host.run("file.import_dxf", &json!({"path": plan}));
        host
    }

    /// The same as a file of its own.
    pub fn saved_truss() -> Self {
        let mut host = Self::truss_on_a_plan();
        host.run(
            "file.save",
            &json!({"path": folder().join("Carport Nord.frato")}),
        );
        host
    }

    /// A long list for speed tests.
    pub fn with_count(count: u32) -> Self {
        let mut host = Self::default();
        host.run(
            "beam.create",
            &json!({"start": [0, 0, 0], "end": [1000, 0, 0], "width": 60, "height": 120,
                "name": "Latte"}),
        );
        host.run(
            "modify.copy",
            &json!({"elements": [1], "by": [0, 100, 0], "count": count - 1}),
        );
        host.select(&[]);
        host
    }

    /// Two studs, 1 and 2, and two made-up plans that show them.
    pub fn with_plan() -> Self {
        let mut host = Self::default();
        for x in [40.0, 1960.0] {
            let stud =
                json!({"start": [x, 0.0, 0.0], "end": [x, 0.0, 1000.0], "width": 80, "height": 80});
            host.run("beam.create", &stud);
        }
        host.select(&[]);
        host.plans.add("Wand Süd");
        host.plans.add("Dach");
        host
    }

    /// Adds a command that the session does not know yet.
    pub fn announce(&mut self, spec: CommandSpec) {
        self.specs.push(spec);
    }

    pub fn select(&mut self, ids: &[u64]) {
        let params = if ids.is_empty() {
            json!({"mode": "none"})
        } else {
            json!({"elements": ids, "mode": "replace"})
        };
        self.run("edit.select", &params);
    }

    pub fn selection(&self) -> Vec<u64> {
        let elements = self.session.elements().into_iter();
        let selected = elements.filter(|element| element.selected);
        selected.map(|element| element.id).collect()
    }
}

/// A new folder for the files of one test.
pub fn folder() -> PathBuf {
    thread_local! {
        static FOLDERS: RefCell<Vec<TempDir>> = const { RefCell::new(Vec::new()) };
    }
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().to_owned();
    FOLDERS.with_borrow_mut(|folders| folders.push(folder));
    path
}

impl CommandHost for Host {
    fn speak(&mut self, language: Language) {
        self.session.speak(language);
    }

    fn specs(&self) -> &[CommandSpec] {
        &self.specs
    }

    fn execute(&mut self, id: &str, params: &Value) -> Result<Outcome, CommandError> {
        // The window asks this by itself, for what is chosen.
        if id == "drawing.things" && !self.plans.views().is_empty() {
            return Ok(self.plans.things(params));
        }
        self.log.push((id.to_owned(), params.clone()));
        let made_up = self.plans.execute(id, params);
        let mut result = made_up.unwrap_or_else(|| self.session.execute(id, params));
        match &mut result {
            Ok(outcome) => {
                outcome.notes.append(&mut self.notes);
                outcome.details.append(&mut self.details);
            }
            Err(error) => self.refusals.push((id.to_owned(), format!("{error:?}"))),
        }
        // Otherwise it would depend on the computer's speed what is on the screen.
        self.session.wait_idle();
        result
    }

    fn prepare(&mut self, id: &str, params: &Value) -> bool {
        if self.is_checking {
            assert_eq!(id, "model.check");
            self.beside.clone_from(params);
        }
        self.is_checking
    }

    fn question(&mut self, id: &str, params: &Value) -> Option<Message> {
        self.session.question(id, params)
    }

    fn stop_preparing(&mut self) {
        self.is_checking = false;
    }

    fn available(&self, id: &str) -> Result<(), CommandError> {
        if id.starts_with("drawing.") {
            return Ok(());
        }
        self.session.available(id)
    }

    fn document(&self) -> DocumentState {
        self.session.document()
    }

    fn elements(&self) -> Vec<ElementView> {
        self.element_calls.set(self.element_calls.get() + 1);
        self.session.elements()
    }

    fn selection_preview(&self, rounds: &Value, active: &str) -> frato_command::SelectionPreview {
        self.preview_calls.set(self.preview_calls.get() + 1);
        self.session.selection_preview(rounds, active)
    }

    fn chosen(&self) -> Vec<u64> {
        self.session.chosen()
    }

    fn place(&self, element: u64) -> Option<PlaceView> {
        self.session.place(element)
    }

    fn is_worked_out(&self) -> bool {
        !self.is_working
    }

    fn finished_length(&self, element: u64) -> Option<f64> {
        let is_done = !self.is_working;
        let cut = self.cut.filter(|(cut, _)| *cut == element);
        let length = cut.map(|(_, (from, to))| to - from);
        is_done.then(|| length.or_else(|| self.session.finished_length(element)))?
    }

    fn reaches(&self, element: u64) -> Option<(f64, f64)> {
        let is_done = !self.is_working;
        let cut = self.cut.filter(|(cut, _)| *cut == element);
        let reaches = cut.map(|(_, reaches)| reaches);
        is_done.then(|| reaches.or_else(|| self.session.reaches(element)))?
    }

    fn joints(&self) -> Vec<JointView> {
        self.session.joints()
    }

    fn lists(&self) -> Vec<ListKind> {
        self.session.lists()
    }

    fn list_of(&self, id: &str, only: PartFilter<'_>) -> Result<ListView, CommandError> {
        self.session.list_of(id, only)
    }

    fn cutting_plan(
        &self,
        choice: &frato_command::CuttingChoice,
        only: PartFilter<'_>,
    ) -> Result<ListView, CommandError> {
        self.session.cutting_plan(choice, only)
    }

    fn insulation_list(
        &self,
        choice: &frato_command::InsulationChoice,
        only: PartFilter<'_>,
    ) -> Result<ListView, CommandError> {
        self.session.insulation_list(choice, only)
    }

    fn check_cutting(&self, choice: &frato_command::CuttingChoice) -> Vec<(&'static str, Message)> {
        self.session.check_cutting(choice)
    }

    fn check_text(&self, command: &str, param: &str, text: &str) -> Result<(), Message> {
        self.session.check_text(command, param, text)
    }

    fn layouts(&self) -> Vec<LayoutView> {
        self.session.layouts()
    }

    fn layout_fields(&self) -> Vec<LayoutField> {
        CommandHost::layout_fields(&self.session)
    }

    fn symbols(&self) -> Vec<String> {
        self.symbols.clone()
    }

    fn storeys(&self) -> Vec<String> {
        self.session.storeys()
    }

    fn presets(&self) -> Vec<PresetView> {
        self.session.presets()
    }

    fn assemblies(&self) -> Vec<AssemblyView> {
        self.session.assemblies()
    }

    fn saved_views(&self) -> Vec<SavedViewView> {
        self.session.saved_views()
    }

    fn drawings(&self) -> Vec<DrawingView> {
        self.plans.views()
    }

    fn plan_sets(&self) -> Vec<PlanSetView> {
        self.plans.set_views()
    }

    fn drawing_sheet(&mut self, drawing: u64) -> Option<DrawingState> {
        self.plans.state(drawing)
    }

    fn drawing_part_at(&mut self, drawing: u64, place: [f64; 2]) -> Option<u64> {
        self.plans.part_at(drawing, place)
    }

    fn drawing_name_at(&mut self, drawing: u64, place: [f64; 2]) -> Option<String> {
        let part = self.plans.part_at(drawing, place)?;
        Some(format!("Ständer {part}"))
    }

    fn constructions(&self) -> Vec<ConstructionView> {
        self.session.constructions()
    }

    fn balance(&self) -> Option<BalanceView> {
        self.session.balance()
    }

    fn detail_groups(&self) -> Vec<DetailGroupView> {
        self.session.detail_groups()
    }

    fn detail_pictures(&self, group: &str) -> Vec<DetailPicture> {
        self.session.detail_pictures(group)
    }

    fn clipboard(&self) -> Option<String> {
        self.session.clipboard()
    }

    fn set_clipboard(&mut self, text: &str) -> Result<(), Message> {
        self.session.set_clipboard(text)
    }

    fn catalog(&self) -> CatalogView {
        self.session.catalog()
    }

    fn look_at_catalog(&mut self) {
        CommandHost::look_at_catalog(&mut self.session);
    }

    fn steel_profiles(&self) -> Vec<String> {
        self.session.steel_profiles()
    }

    fn catalog_remark(&self, part: &str) -> Option<String> {
        self.session.catalog_remark(part)
    }

    fn names(&self) -> Vec<NameView> {
        self.session.names()
    }

    fn materials(&self) -> Vec<frato_command::MaterialView> {
        CommandHost::materials(&self.session)
    }

    fn fields(&self) -> Vec<FieldView> {
        self.session.fields()
    }

    fn plans(&self) -> Vec<PlanView> {
        self.session.plans()
    }

    fn joins(&self) -> bool {
        self.session.joins()
    }

    fn aids(&self) -> Vec<AidView> {
        self.session.aids()
    }

    fn sheet_view(&self) -> frato_command::SheetView {
        CommandHost::sheet_view(&self.session)
    }

    fn title_picture(
        &self,
        name: &str,
        kind: frato_command::TitleKind,
    ) -> Option<frato_command::SheetPicture> {
        CommandHost::title_picture(&self.session, name, kind)
    }
}
