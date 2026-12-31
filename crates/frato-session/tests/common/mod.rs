//! Shared helpers: a fake geometry kernel that counts its calls, and short ways to run commands.
#![allow(dead_code)]
#[cfg(feature = "kernel")]
pub mod house;
pub mod plans;

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use frato_command::{Cell, CommandError, CommandHost, ElementView, Outcome};
use frato_geom::brep::{Face, Piece, Surface};
use frato_geom::{Aabb, Brep, DVec2, DVec3, Frame, Mesh, Shape};
use frato_io_native::{Format, Package};
use frato_session::{
    Evaluated, Geometry, GeometryError, Session, Solid, StepHead, StepItem, StepShape, StepShapes,
};
use frato_timber::Part;
use serde_json::{Value, json};

/// The cases of a table that one of several tests looks at, so that they run side by side.
#[derive(Clone, Copy)]
pub struct Share {
    pub own: usize,
    pub count: usize,
}

impl Share {
    pub fn of<T>(self, cases: impl IntoIterator<Item = T>) -> impl Iterator<Item = T> {
        cases.into_iter().skip(self.own).step_by(self.count)
    }
}

/// One test for every name, which calls the check with its share. As their names make the count, no case can
/// be left out.
#[allow(unused_macros)]
macro_rules! shares {
    (@names [$($name:ident)+]) => { [$(stringify!($name)),+] };
    (@tests $check:ident $all:tt $($name:ident)+) => {$(
        #[test]
        fn $name() {
            let names = $crate::common::shares!(@names $all);
            let own = names.iter().position(|name| *name == stringify!($name));
            $check($crate::common::Share { own: own.unwrap(), count: names.len() });
        }
    )+};
    ($check:ident: $($name:ident)+) => {
        $crate::common::shares! { @tests $check [$($name)+] $($name)+ }
    };
}
#[allow(unused_imports)]
pub(crate) use shares;

/// Volumes are the blank's minus the volumes of the `Remove` cuts (which is exact when the cuts do
/// not overlap and lie inside); meshes are the box around the blank.
#[derive(Default)]
pub struct Fake {
    pub evaluations: AtomicUsize,
    /// Fail every part that has cuts.
    pub fail_cuts: AtomicBool,
    /// How many faces of a body from another program cannot be drawn.
    pub missing_faces: AtomicUsize,
    /// Tell where solids are, by the box around the blank, and let everything weigh something.
    pub measures: AtomicBool,
    /// As long as somebody holds it, no part is finished.
    pub gate: std::sync::Mutex<()>,
}

impl Fake {
    pub fn session() -> (Session, Arc<Fake>) {
        let fake = Arc::new(Fake::default());
        let session = Session::with_workers(fake.clone(), 3);
        (session, fake)
    }

    pub fn count(&self) -> usize {
        self.evaluations.load(Ordering::SeqCst)
    }
}

fn box_mesh(blank: &Shape) -> Mesh {
    let (frame, size): (Frame, DVec3) = match blank {
        Shape::Block { frame, size } => (*frame, *size),
        Shape::Prism {
            frame,
            region,
            height,
        } => {
            let corners = || {
                region
                    .outer()
                    .iter()
                    .map(|corner| DVec2::new(corner.x, corner.y))
            };
            let low = corners().reduce(DVec2::min).unwrap();
            let high = corners().reduce(DVec2::max).unwrap();
            let frame = frame.moved(frame.vector_to_world(low.extend(0.0)));
            (frame.unwrap(), (high - low).extend(*height))
        }
        Shape::Cylinder {
            frame,
            radius,
            height,
        } => (*frame, DVec3::new(2.0 * radius, 2.0 * radius, *height)),
        Shape::Body { frame, brep } => {
            let around = brep.bounds().unwrap();
            (frame.moved(around.min).unwrap(), around.size())
        }
    };
    let mut mesh = Mesh::default();
    for i in 0..8u32 {
        let corner = DVec3::new(
            if i & 1 == 0 { 0.0 } else { size.x },
            if i & 2 == 0 { 0.0 } else { size.y },
            if i & 4 == 0 { 0.0 } else { size.z },
        );
        mesh.positions.push(frame.point_to_world(corner));
        mesh.normals.push(DVec3::Z);
    }
    mesh.triangles = vec![
        [0, 2, 1],
        [1, 2, 3],
        [4, 5, 6],
        [5, 7, 6],
        [0, 1, 4],
        [1, 5, 4],
        [2, 6, 3],
        [3, 6, 7],
        [0, 4, 2],
        [2, 4, 6],
        [1, 3, 5],
        [3, 7, 5],
    ];
    mesh.triangle_faces = vec![0; mesh.triangles.len()];
    for (from, to) in [
        (0, 1),
        (2, 3),
        (4, 5),
        (6, 7),
        (0, 2),
        (1, 3),
        (4, 6),
        (5, 7),
        (0, 4),
        (1, 5),
        (2, 6),
        (3, 7),
    ] {
        mesh.edges
            .push(vec![mesh.positions[from], mesh.positions[to]]);
    }
    mesh
}

impl Geometry for Fake {
    fn evaluate(&self, part: &Part) -> Result<Evaluated, GeometryError> {
        drop(self.gate.lock());
        self.evaluations.fetch_add(1, Ordering::SeqCst);
        if self.fail_cuts.load(Ordering::SeqCst) && !part.cuts.is_empty() {
            return Err(GeometryError::new("the boolean failed").at_cut(part.cuts.len() - 1));
        }
        let missing = self.missing_faces.load(Ordering::SeqCst);
        if let (Shape::Body { brep, .. }, 1..) = (&part.blank, missing) {
            let surface = Evaluated::surface(Arc::new(box_mesh(&part.blank)), None);
            return Ok(surface.without_faces(missing, brep.faces.len()));
        }
        let removed: f64 = part
            .cuts
            .iter()
            .map(|c| match &c.cut {
                frato_geom::Cut::Remove(shape) => shape.volume(),
                frato_geom::Cut::Trim(_) => 0.0,
            })
            .sum();
        let least = f64::from(u8::from(self.measures.load(Ordering::SeqCst)));
        Ok(Evaluated {
            solid: Solid::new(part.blank.clone()),
            volume: (part.blank.volume() - removed).max(least),
            mesh: Arc::new(box_mesh(&part.blank)),
        })
    }

    fn centroid(&self, solid: &Solid) -> Result<DVec3, GeometryError> {
        let corners = self.corners(solid)?;
        Ok(corners.iter().copied().sum::<DVec3>() / 8.0)
    }

    fn corners(&self, solid: &Solid) -> Result<Vec<DVec3>, GeometryError> {
        let shape = solid.get::<Shape>();
        let shape = shape.filter(|_| self.measures.load(Ordering::SeqCst));
        let shape = shape.ok_or_else(|| GeometryError::new("it measures nothing"))?;
        Ok(box_mesh(shape).positions)
    }

    fn bounds(&self, solid: &Solid, frame: &Frame) -> Result<Aabb, GeometryError> {
        let corners = self.corners(solid)?.into_iter();
        Ok(Aabb::around(corners.map(|own| frame.point_to_world(own))).unwrap())
    }

    fn step(&self, _: &StepHead<'_>, items: &[StepItem<'_>]) -> Result<String, GeometryError> {
        let mut text = String::from("FAKE-STEP\n");
        for item in items {
            let shape = item
                .solid
                .get::<Shape>()
                .ok_or_else(|| GeometryError::new("foreign solid"))?;
            text.push_str(&format!("{} {:?}\n", item.name, shape.volume()));
        }
        Ok(text)
    }

    /// Two balls and one thing that cannot be read, whatever the file says.
    fn read_step(&self, _: &str) -> Result<StepShapes, GeometryError> {
        let ball = Face {
            surface: Surface::Sphere {
                frame: Frame::WORLD,
                radius: 50.0,
            },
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
        let places = [0.0, 500.0].map(|x| Frame::WORLD.moved(DVec3::X * x).unwrap());
        let shape = StepShape {
            name: Some("Ball".to_owned()),
            brep,
            places: places.to_vec(),
        };
        Ok(StepShapes {
            shapes: vec![shape],
            missing: vec!["#7: it has no faces".to_owned()],
        })
    }
}

pub fn run(session: &mut Session, id: &str, params: Value) -> Outcome {
    match session.execute(id, &params) {
        Ok(outcome) => {
            assert_all_ids(id, &outcome);
            outcome
        }
        Err(error) => panic!("{id} {params} failed: {error:?}"),
    }
}

pub fn run_err(session: &mut Session, id: &str, params: Value) -> CommandError {
    match session.execute(id, &params) {
        Ok(outcome) => panic!("{id} {params} should fail but gave {outcome:?}"),
        Err(error) => error,
    }
}

/// All files below a folder, sorted, so that every share means the same ones.
pub fn files_in(folder: &Path) -> Vec<PathBuf> {
    let (mut folders, mut files) = (vec![folder.to_owned()], Vec::new());
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                folders.push(path);
            } else {
                files.push(path);
            }
        }
    }
    files.sort();
    files
}

/// Checks the notes of a command and what its answer says in both languages.
pub fn assert_all_ids(id: &str, outcome: &Outcome) {
    fn check(id: &str, value: &Value) {
        match value {
            Value::Array(list) => list.iter().for_each(|value| check(id, value)),
            Value::Object(map) => match (map.get("en"), map.get("de")) {
                (Some(Value::String(en)), Some(Value::String(de))) => {
                    assert_ids(id, en);
                    assert_ids(id, de);
                }
                _ => map.values().for_each(|value| check(id, value)),
            },
            _ => {}
        }
    }
    for note in outcome.notes.iter().chain(&outcome.details) {
        assert_ids(id, &note.en);
        assert_ids(id, &note.de);
    }
    check(id, &outcome.value);
}

/// Elements and joints are written the way people type them: `#8`, not `E8` or `Holz 8`.
pub fn assert_ids(what: &str, text: &str) {
    const BEFORE: [&str; 8] = [
        "holz",
        "hölzer",
        "bauteil",
        "verbindung",
        "element",
        "elements",
        "joint",
        "joints",
    ];
    let mut before = String::new();
    for word in text.split_whitespace() {
        let word = word.trim_start_matches(['(', '„', '“']);
        let digits = word.trim_start_matches(['E', 'J']);
        let is_number = digits.starts_with(|c: char| c.is_ascii_digit());
        let is_bare = digits.len() == word.len() && !BEFORE.contains(&before.as_str());
        assert!(!is_number || is_bare, "{what}: {before} {word} in: {text}");
        before = word.to_lowercase();
    }
}

/// The volume of a part and all its corners in the world, in hundredths of a millimetre.
pub fn wood(session: &mut Session, id: u64) -> (f64, BTreeSet<[i64; 3]>) {
    session.wait_idle();
    assert_eq!(session.evaluation_notes(), vec![]);
    let scene = session.scene();
    let item = scene.items.iter().find(|item| item.id == id).unwrap();
    let ends = |line: &Vec<DVec3>| [line[0], line[line.len() - 1]];
    let corners = item.mesh.edges.iter().flat_map(ends).map(|corner| {
        let at = item.frame.point_to_world(corner) * 100.0;
        at.to_array().map(|value| value.round() as i64)
    });
    (item.mesh.enclosed_volume(), corners.collect())
}

/// The volume of the solid, as the lists have it.
pub fn volume(session: &mut Session, id: u64) -> f64 {
    session.wait_idle();
    assert_eq!(session.evaluation_notes(), vec![]);
    let table = session.list("production", None).unwrap();
    let at = table.columns.iter().position(|c| c.key == "volume_each");
    let mut rows = table.rows.iter();
    let row = rows.find(|row| row.elements.contains(&id)).unwrap();
    match row.cells[at.unwrap()] {
        Cell::Number { value, .. } => value * 1e9,
        ref other => panic!("{other:?}"),
    }
}

pub fn assert_volume(session: &mut Session, id: u64, by_hand: f64) {
    let found = volume(session, id);
    assert!(
        (found - by_hand).abs() < 1.0,
        "#{id}: {found}, by hand {by_hand}"
    );
}

/// The values of a joint that has nothing to complain about.
pub fn joint_params(session: &Session, joint: u64) -> Value {
    let joints = session.joints();
    let joint = joints.iter().find(|view| view.id == joint).unwrap();
    assert_eq!(joint.issue, None);
    joint.params.clone()
}

/// A notch without a partner.
pub fn recess(session: &mut Session, element: u64, mut values: Value) -> u64 {
    values["elements"] = json!([element]);
    let outcome = run(session, "joint.recess", values);
    outcome.value["joints"][0].as_u64().unwrap()
}

/// The format that reads drawings of every version.
pub fn newest() -> Format {
    Format::new(&[Ok, Ok, Ok, Ok, Ok, Ok, Ok, Ok])
}

/// The drawing as a program wrote it that knew no joints at openings, which alone make version 9.
pub fn before_opening_joints(s: &mut Session, path: &Path) {
    run(s, "file.save", json!({"path":path}));
    let mut doc = newest().load::<Value>(path).unwrap().package.document;
    let mut found = 0;
    for own in doc["constructions"].as_array_mut().unwrap() {
        let recipe = own["recipe"].as_object_mut().unwrap();
        found += usize::from(recipe.remove("trimmer_joint").is_some());
        if let Some(rules) = recipe.get_mut("rules").and_then(Value::as_object_mut) {
            found += usize::from(rules.remove("trimmer_joint").is_some());
        }
    }
    assert!(found > 0);
    Format::new(&[]).save(path, &Package::new(doc)).unwrap();
    run(s, "file.open", json!({"path":path}));
}

/// The number the command answered under `key`.
pub fn made(outcome: &Outcome, key: &str) -> u64 {
    outcome.value[key]
        .as_u64()
        .unwrap_or_else(|| panic!("no {key} in {:?}", outcome.value))
}

/// Draws walls along an outline with right angles, anticlockwise: it is the outer face of their studs, and their
/// inside, on which a wall is drawn, lies `depth` behind it. Answers their numbers.
pub fn walls_along(
    session: &mut Session,
    outline: &[[f64; 2]],
    depth: f64,
    more: &Value,
) -> Vec<u64> {
    let count = outline.len();
    let at = |k: usize| DVec2::from(outline[k % count]);
    let way = |k: usize| (at(k + 1) - at(k)).normalize();
    let inner = |k: usize| at(k) + (way(k + count - 1).perp() + way(k).perp()) * depth;
    let base = more["base"].as_f64().unwrap_or(0.0);
    let wall = |k: usize| {
        let [start, end] = [inner(k), inner(k + 1)].map(|corner| corner.extend(base));
        let mut wall = json!({"start": start, "end": end});
        let more = more.as_object().unwrap().clone();
        wall.as_object_mut().unwrap().extend(more);
        made(&run(session, "wall.create", wall), "wall")
    };
    (0..count).map(wall).collect()
}

pub fn beam(session: &mut Session, start: [f64; 3], end: [f64; 3], w: f64, h: f64) -> u64 {
    made(
        &run(
            session,
            "beam.create",
            json!({"start": start, "end": end, "width": w, "height": h}),
        ),
        "element",
    )
}

/// The elements as they are in the document. The length to saw is worked out in the background and
/// comes later.
pub fn drawn(session: &Session) -> Vec<ElementView> {
    let mut elements = session.elements();
    for element in &mut elements {
        element.cut_length = None;
    }
    elements
}

/// Everything that describes the document, for "nothing changed" checks.
pub fn fingerprint(session: &Session) -> String {
    let state = session.document();
    format!(
        "{:?}|{:?}|{:?}|{:?}|{:?}|{:?}",
        drawn(session),
        session.joints(),
        session.constructions(),
        state.modified,
        state.revision,
        session.selection()
    )
}

/// A sill of 120 x 200 x 3000 along X with its top at z = 200, and what is framed into it.
pub struct Framing {
    pub sill: u64,
    /// 100 x 160, leaning at 45 degrees and pushing towards -X; its axis is 1000 long to the top of
    /// the sill, which it meets at x = 1500.
    pub strut: u64,
    /// 80 x 160 x 1000, ending square at the side of the sill at x = 500, level with its top.
    pub joist: u64,
}

/// The beams alone, drawn so that they meet, without joints.
pub fn framing_beams(session: &mut Session) -> Framing {
    let sill = beam(session, [0.0; 3], [3000.0, 0.0, 0.0], 120.0, 200.0);
    // The section corner a beam is drawn by lies 50 beside and 80 below its axis.
    let half = std::f64::consts::FRAC_1_SQRT_2;
    let foot = DVec3::new(1500.0 + 80.0 * half, 110.0, 200.0 - 80.0 * half);
    let top = foot + DVec3::new(half, 0.0, half) * 1000.0;
    let strut = beam(session, top.to_array(), foot.to_array(), 100.0, 160.0);
    let joist = beam(
        session,
        [540.0, 120.0, 40.0],
        [540.0, 1120.0, 40.0],
        80.0,
        160.0,
    );
    Framing { sill, strut, joist }
}

/// Two beams of 60 x 240 x 1000 along X, touching end to end at x = 1000.
pub fn beams_in_line(session: &mut Session, y: f64) -> [u64; 2] {
    [0.0, 1000.0].map(|x| beam(session, [x, y, 0.0], [x + 1000.0, y, 0.0], 60.0, 240.0))
}

pub struct Truss {
    pub tie: u64,
    pub left: u64,
    pub right: u64,
    pub post: u64,
    pub joints: Vec<u64>,
}

/// The four beams of the gable truss, without joints: tie, left and right rafter, king post.
pub fn truss_beams(session: &mut Session) -> Truss {
    let pitch = std::f64::consts::PI / 6.0;
    let (s, c) = pitch.sin_cos();
    let h = 180.0;
    let apex = DVec3::new(0.0, 0.0, 150.0 + 3000.0 * pitch.tan() + h / c);
    let length = 4000.0;
    let o1 = apex - length * DVec3::new(c, 0.0, s) - h * DVec3::new(-s, 0.0, c) - 40.0 * DVec3::Y;
    let o2 = apex - length * DVec3::new(-c, 0.0, s) - h * DVec3::new(s, 0.0, c) + 40.0 * DVec3::Y;
    let e1 = o1 + length * DVec3::new(c, 0.0, s);
    let e2 = o2 + length * DVec3::new(-c, 0.0, s);
    let tie = beam(
        session,
        [-3000.0, -60.0, 0.0],
        [3000.0, -60.0, 0.0],
        120.0,
        200.0,
    );
    let left = beam(session, o1.to_array(), e1.to_array(), 80.0, h);
    let right = beam(session, o2.to_array(), e2.to_array(), 80.0, h);
    let post = beam(
        session,
        [-50.0, -50.0, 200.0],
        [-50.0, -50.0, 1700.0],
        100.0,
        100.0,
    );
    Truss {
        tie,
        left,
        right,
        post,
        joints: Vec::new(),
    }
}

/// The gable truss of the timber tests, made by commands alone: span 6000, pitch 30 degrees.
pub fn build_truss(session: &mut Session) -> Truss {
    let Truss {
        tie,
        left,
        right,
        post,
        ..
    } = truss_beams(session);
    let mut joints = Vec::new();
    for rafter in [left, right] {
        let o = run(
            session,
            "joint.birdsmouth",
            json!({"rafter": rafter, "purlin": tie, "depth": 60.0}),
        );
        joints.push(made(&o, "joint"));
    }
    joints.push(made(
        &run(
            session,
            "joint.ridge",
            json!({"first": left, "second": right}),
        ),
        "joint",
    ));
    joints.push(made(
        &run(
            session,
            "joint.tenon",
            json!({"guest": post, "host": tie, "width": 60.0, "length": 60.0, "play": 1.0}),
        ),
        "joint",
    ));
    joints.push(made(
        &run(
            session,
            "joint.drill",
            json!({"elements": [tie, post], "start": [0.0, -100.0, 170.0],
                   "direction": [0.0, 1.0, 0.0], "diameter": 20.0}),
        ),
        "joint",
    ));
    Truss {
        tie,
        left,
        right,
        post,
        joints,
    }
}

/// A red PNG picture, 4 pixels wide and 2 high.
pub fn red_png() -> Vec<u8> {
    let text = "iVBORw0KGgoAAAANSUhEUgAAAAQAAAACCAIAAADwyuo0AAAAEElEQVR4nGP4z8AARwzIHABvqgf5gNwAKAAAAABJRU5ErkJggg==";
    base64::Engine::decode(&base64::engine::general_purpose::STANDARD, text).unwrap()
}

pub fn saved_wood(s: &mut Session) -> frato_timber::Model {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("wood.frato");
    run(s, "file.save", json!({"path":path}));
    let doc = newest().load::<Value>(&path).unwrap().package.document;
    serde_json::from_value(doc["model"].clone()).unwrap()
}

/// Measure the sawn blank in its own axes, including standing tenons.
pub fn finished_span(model: &frato_timber::Model, id: u64) -> f64 {
    let id = frato_timber::ElementId(id);
    let frame = model.element(id).unwrap().frame;
    let part = model.part(id).unwrap();
    let wood = frato_timber::Finished::of(&part, &frame, &frame).unwrap();
    let (a, b) = wood.reach(DVec3::X);
    b - a
}
