//! How long the everyday commands take in a drawing, and how long they hold the window up:
//! `cargo run --release -p fratocad --example speed -- FILE [--copies 3] [--times 3] [--only WORD]
//! [--ifc FILE] [--keep FOLDER] [--workers N]`. FILE is a drawing with at least a wall and a roof, `new` is an empty one.
//!
//! Every line is measured with the window around it, drawn as the program draws it but without a screen.
//! There are three times for it, in milliseconds, each the least of all runs:
//! - `command`: until the command is back. The window stands still.
//! - `picture`: the longest picture from then until everything is worked out. The window stands still too.
//! - `done`: from the start until everything is worked out and drawn.
//!
//! `--copies` puts copies of the whole drawing beside it first. `--keep` writes lists, sheets and
//! volumes into a folder, to compare what two versions of the program make of the same drawing.
#![allow(dead_code)]

#[path = "../src/arrivals.rs"]
mod arrivals;
#[path = "../src/quiet.rs"]
mod quiet;
#[path = "../src/scene.rs"]
mod scene;

use std::error::Error;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use egui::{Pos2, RawInput, vec2};
use egui_kittest::wgpu::create_render_state;
use egui_wgpu::{RenderState, RendererOptions, WgpuSetupCreateNew};
use frato_command::{CommandHost, PartFilter};
use frato_session::{KernelGeometry, Session};
use frato_ui::{FileDialogs, FileReply, FileRequest, Marks, Settings, Ui};
use frato_viewport::gpu::with_windows_compiler;
use frato_viewport::{Scene, Theme, ViewportState};
use serde_json::{Value, json};

type Done<T = ()> = Result<T, Box<dyn Error>>;

/// How long the program waits between two pictures while solids are built.
const PAUSE: Duration = Duration::from_millis(30);

struct NoDialogs;

impl FileDialogs for NoDialogs {
    fn ask(&mut self, _: FileRequest) {}
    fn reply(&mut self) -> Option<FileReply> {
        None
    }
}

/// Threads that build solids; as many as the program takes if it is 0.
static WORKERS: AtomicUsize = AtomicUsize::new(0);

fn session() -> Session {
    match WORKERS.load(Ordering::Relaxed) {
        0 => Session::new(Arc::new(KernelGeometry)),
        workers => Session::with_workers(Arc::new(KernelGeometry), workers),
    }
}

/// The program without its frame: session, window and view, joined as in `app.rs`.
struct Desk {
    session: Session,
    window: Ui,
    ctx: egui::Context,
    gpu: RenderState,
    viewport: ViewportState,
    scene: Scene,
    arrivals: arrivals::Arrivals,
    marks: Marks,
    shown: Option<u64>,
    content: Option<u64>,
    told: Option<u64>,
    time: f64,
    /// The steps of the last picture and what each took.
    steps: Vec<(&'static str, Duration)>,
}

/// Takes the time from step to step.
struct Laps(Instant, Vec<(&'static str, Duration)>);

impl Laps {
    fn lap(&mut self, name: &'static str) {
        self.1.push((name, self.0.elapsed()));
        self.0 = Instant::now();
    }
}

impl Desk {
    fn new() -> Self {
        let mut setup = WgpuSetupCreateNew::without_display_handle();
        setup.instance_descriptor = with_windows_compiler(setup.instance_descriptor);
        let mut desk = Self {
            session: session(),
            window: Ui::new(Settings::default(), Box::new(NoDialogs)),
            ctx: egui::Context::default(),
            gpu: create_render_state(setup.into(), RendererOptions::default()),
            viewport: ViewportState::default(),
            scene: Scene::new(),
            arrivals: arrivals::Arrivals::default(),
            marks: Marks::default(),
            shown: None,
            content: None,
            told: None,
            time: 0.0,
            steps: Vec::new(),
        };
        desk.viewport.request_fit();
        desk.viewport.transition = 0.0;
        for _ in 0..4 {
            desk.picture();
        }
        desk
    }

    /// One picture of the whole window.
    fn picture(&mut self) -> Duration {
        let begin = Instant::now();
        let mut laps = Laps(begin, Vec::new());
        self.session.poll();
        laps.lap("take in what is ready");
        let marks = self.window.marks();
        let is_new = self.shown != Some(self.session.scene_revision());
        if is_new {
            let drawn = self.session.scene();
            laps.lap("scene of the session");
            let shown = self.content.replace(drawn.content);
            scene::carry(&drawn, shown, &mut self.scene);
            laps.lap("scene of the view, plans, outlines");
            self.shown = Some(self.session.scene_revision());
            let content = Some(self.session.document().content);
            if std::mem::replace(&mut self.told, content) != content {
                self.window.model_changed();
            }
            self.arrivals.take(&self.session, &drawn, &self.scene);
        }
        if is_new || marks != self.marks {
            scene::mark(&marks, &self.session.scene(), &mut self.scene);
            self.marks = marks;
        }
        laps.lap("arrivals and marks");
        self.time += 0.03;
        let input = RawInput {
            screen_rect: Some(egui::Rect::from_min_size(Pos2::ZERO, vec2(1500.0, 950.0))),
            time: Some(self.time),
            ..RawInput::default()
        };
        let Self {
            session,
            window,
            viewport,
            scene,
            gpu,
            ..
        } = self;
        let mut view = Duration::ZERO;
        let output = self.ctx.run_ui(input, |ui| {
            window.show(ui, session, |ui| {
                let begin = Instant::now();
                frato_viewport::show(ui, viewport, scene, &Theme::light(), gpu);
                view += begin.elapsed();
            });
        });
        laps.lap("window with the 3D view");
        laps.1.push(("of that, the 3D view", view));
        let size = output.pixels_per_point;
        let shapes = self.ctx.tessellate(output.shapes.clone(), size);
        std::hint::black_box(shapes);
        output.drop_without_applying_deltas();
        laps.lap("triangles of the window");
        self.steps = laps.1;
        begin.elapsed()
    }

    /// Draws until everything is worked out and shown, and gives the longest picture.
    fn settle(&mut self) -> Duration {
        let mut longest = Duration::ZERO;
        loop {
            longest = longest.max(self.picture());
            if !self.session.busy() && self.shown == Some(self.session.scene_revision()) {
                return longest;
            }
            std::thread::sleep(PAUSE);
        }
    }

    fn run(&mut self, id: &str, params: &Value) -> Done<Value> {
        let outcome = self.session.execute(id, params);
        Ok(outcome
            .map_err(|error| format!("{id} {params}: {error}"))?
            .value)
    }

    /// Undoes the last step without taking the time.
    fn back(&mut self) -> Done {
        self.run("edit.undo", &json!({}))?;
        self.settle();
        Ok(())
    }
}

/// Command, longest picture, done; in milliseconds.
type Times = [f64; 3];

struct Table {
    times: usize,
    only: Option<String>,
}

impl Table {
    fn wants(&self, name: &str) -> bool {
        self.only.as_ref().is_none_or(|word| name.contains(word))
    }

    /// Measures `work` and gives `after` the chance to bring everything back.
    fn line(
        &self,
        desk: &mut Desk,
        name: &str,
        mut work: impl FnMut(&mut Desk) -> Done,
        mut after: impl FnMut(&mut Desk) -> Done,
    ) -> Done {
        if !self.wants(name) {
            return Ok(());
        }
        let mut all: Vec<Times> = Vec::new();
        for _ in 0..self.times {
            let begin = Instant::now();
            if let Err(error) = work(desk) {
                println!("{name:<34} {error}");
                return Ok(());
            }
            let command = begin.elapsed();
            let picture = desk.settle();
            let done = begin.elapsed();
            all.push([command, picture, done].map(|time| time.as_secs_f64() * 1000.0));
            after(desk)?;
        }
        let of = |at: usize| all.iter().filter_map(move |times| times.get(at).copied());
        let least = |at: usize| of(at).fold(f64::INFINITY, f64::min);
        let most = |at: usize| of(at).fold(0.0, f64::max);
        println!(
            "{name:<34} {:>9.1} {:>9.1} {:>9.1}   {:>9.1} {:>9.1}",
            least(0),
            least(1),
            least(2),
            most(0),
            most(2)
        );
        Ok(())
    }
}

fn nothing(_: &mut Desk) -> Done {
    Ok(())
}

/// The first wall that can be moved by 10 mm across its line, as parameters of `wall.edit`.
fn wall_to_move(session: &Session) -> Option<Value> {
    let constructions = session.constructions();
    let sets = constructions.iter().filter(|own| own.kind == "walls");
    let mut walls = sets.flat_map(|set| set.params.get("walls")?.as_array().cloned());
    walls.find_map(|walls| {
        walls.iter().find_map(|wall| {
            let point = |name: &str| -> Option<[f64; 3]> {
                let list = wall.get(name)?.as_array()?;
                let at = |index: usize| list.get(index).and_then(Value::as_f64);
                Some([at(0)?, at(1)?, at(2).unwrap_or(0.0)])
            };
            let ([x0, y0, z0], [x1, y1, z1]) = (point("start")?, point("end")?);
            let length = (x1 - x0).hypot(y1 - y0);
            let (x, y) = ((y0 - y1) / length * 10.0, (x1 - x0) / length * 10.0);
            let element = wall.get("elements")?.as_array()?.first()?.clone();
            Some(json!({"elements": [element], "start": [x0 + x, y0 + y, z0],
                "end": [x1 + x, y1 + y, z1]}))
        })
    })
}

fn timber_of(session: &Session, kind: &str) -> Option<u64> {
    let constructions = session.constructions();
    let mut roofs = constructions.iter().filter(|own| own.kind == kind);
    roofs.find_map(|own| own.elements.first().copied())
}

/// What does not belong to a construction, else any timber.
fn single(session: &Session) -> Option<u64> {
    let elements = session.elements();
    let own: std::collections::HashSet<u64> = session
        .constructions()
        .into_iter()
        .flat_map(|own| own.elements)
        .collect();
    let mut free = elements.iter().filter(|element| !own.contains(&element.id));
    let id = free.next().or(elements.last())?.id;
    Some(id)
}

/// What a picture after a change asks for, each by itself, to see where its time goes.
fn inside(table: &Table, desk: &mut Desk) {
    type Asks = fn(&mut Desk);
    let all: [(&str, Asks); 15] = [
        ("scene of the session", |desk| {
            // A choice only marks the parts in it; the choice is taken back below.
            let all = json!({"mode": "all"});
            let _ = desk.session.execute("edit.select", &all);
            desk.session.scene();
        }),
        ("scene of the view", |desk| {
            let drawn = desk.session.scene();
            scene::carry_over(&drawn, &mut desk.scene);
        }),
        ("a view from nothing", |desk| {
            let drawn = desk.session.scene();
            scene::carry_over(&drawn, &mut Scene::new());
        }),
        ("elements", |desk| drop(desk.session.elements())),
        ("joints", |desk| drop(desk.session.joints())),
        ("constructions", |desk| drop(desk.session.constructions())),
        ("assemblies", |desk| drop(desk.session.assemblies())),
        ("balance", |desk| drop(desk.session.balance())),
        ("names", |desk| drop(desk.session.names())),
        ("materials", |desk| drop(desk.session.materials())),
        ("groups of details", |desk| {
            drop(desk.session.detail_groups())
        }),
        ("storeys", |desk| drop(desk.session.storeys())),
        ("lists and their columns", |desk| {
            drop(desk.session.lists());
            drop(desk.session.layouts());
            drop(desk.session.layout_fields());
        }),
        ("finished lengths", |desk| {
            let elements = desk.session.elements().into_iter();
            let lengths = elements.filter_map(|own| desk.session.finished_length(own.id));
            std::hint::black_box(lengths.count());
        }),
        ("commands that can run", |desk| {
            let specs = desk.session.specs();
            let count = specs
                .iter()
                .filter(|spec| desk.session.available(spec.id).is_ok());
            std::hint::black_box(count.count());
        }),
    ];
    for (name, ask) in all {
        let once = |_| {
            let begin = Instant::now();
            ask(desk);
            begin.elapsed().as_secs_f64() * 1000.0
        };
        let least = (0..table.times).map(once).fold(f64::INFINITY, f64::min);
        println!("  inside: {name:<24} {least:>9.1}");
    }
    let _ = desk
        .session
        .execute("edit.select", &json!({"mode": "none"}));
    desk.settle();
    if let Some(id) = single(&desk.session) {
        let once = |_| {
            let up = json!({"elements": [id], "by": [0, 0, 10]});
            let _ = desk.session.execute("modify.move", &up);
            let begin = Instant::now();
            desk.session.wait_idle();
            let time = begin.elapsed().as_secs_f64() * 1000.0;
            let _ = desk.session.execute("edit.undo", &json!({}));
            desk.session.wait_idle();
            time
        };
        let least = (0..table.times).map(once).fold(f64::INFINITY, f64::min);
        println!("  inside: working out all parts, beside {least:>9.1}");
    }
    desk.settle();
    let mut best: Vec<(&str, Duration)> = Vec::new();
    for turn in 0..2 * table.times {
        let mode = if turn % 2 == 0 { "all" } else { "none" };
        let _ = desk
            .session
            .execute("edit.select", &json!({ "mode": mode }));
        desk.picture();
        if best.is_empty() {
            best.clone_from(&desk.steps);
        }
        for (own, new) in best.iter_mut().zip(&desk.steps) {
            own.1 = own.1.min(new.1);
        }
        desk.settle();
    }
    for (name, time) in best {
        let time = time.as_secs_f64() * 1000.0;
        println!("  picture after choosing: {name:<24} {time:>9.1}");
    }
}

/// The check as the window has it done, beside the pictures: how long the window stood still at most, and when the
/// findings were there. With another drawing open in between nothing is known from earlier checks.
fn check_beside(table: &Table, desk: &mut Desk) {
    let name = "check beside the window";
    if !table.wants(name) {
        return;
    }
    desk.settle();
    let ask = json!({});
    let (mut still, begin) = (Duration::ZERO, Instant::now());
    loop {
        let turn = Instant::now();
        let goes_on = desk.session.prepare("model.check", &ask);
        let done = !goes_on && desk.session.execute("model.check", &ask).is_ok();
        still = still.max(turn.elapsed());
        if done || !goes_on {
            break;
        }
        still = still.max(desk.picture());
        std::thread::sleep(PAUSE);
    }
    let [still, all] = [still, begin.elapsed()].map(|time| time.as_secs_f64() * 1000.0);
    println!("{name:<34} {still:>9.1} {:>9} {all:>9.1}", "");
}

/// Lists as text, with every digit of the numbers, and the corners of everything drawn.
fn results(session: &mut Session) -> Done<String> {
    session.wait_idle();
    let mut text = String::new();
    for list in session.lists() {
        let view = session.list_of(&list.id, PartFilter::default());
        writeln!(text, "{} {view:?}", list.id)?;
    }
    for element in session.elements() {
        writeln!(text, "{element:?} {:?}", session.place(element.id))?;
    }
    for joint in session.joints() {
        writeln!(text, "{joint:?}")?;
    }
    writeln!(text, "{:?}", session.balance())?;
    writeln!(text, "{:?}", session.evaluation_notes())?;
    let drawn = session.scene();
    for item in &drawn.items {
        let sum = item.mesh.positions.iter().map(|at| format!("{at:?}"));
        let sum = sum.fold(0_u64, |sum, at| {
            let bytes = at.bytes();
            bytes.fold(sum, |sum, byte| {
                (sum ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
            })
        });
        writeln!(text, "{} {sum:x} {:?}", item.id, item.frame)?;
    }
    Ok(text)
}

fn main() -> Done {
    let mut words = std::env::args().skip(1);
    let file = words.next().ok_or("name a drawing, or `new`")?;
    let mut table = Table {
        times: 3,
        only: None,
    };
    let (mut copies, mut ifc, mut keep) = (0_u32, None, None);
    while let Some(word) = words.next() {
        let value = words.next().ok_or(format!("{word} needs a value"))?;
        match word.as_str() {
            "--copies" => copies = value.parse()?,
            "--times" => table.times = value.parse()?,
            "--workers" => WORKERS.store(value.parse()?, Ordering::Relaxed),
            "--only" => table.only = Some(value),
            "--ifc" => ifc = Some(std::path::absolute(value)?),
            "--keep" => keep = Some(PathBuf::from(value)),
            other => return Err(format!("unknown option {other}").into()),
        }
    }
    let own = std::env::temp_dir().join(format!("fratocad-speed-{}", std::process::id()));
    let folder = std::path::absolute(keep.as_deref().unwrap_or(&own))?;
    std::fs::create_dir_all(&folder)?;
    let result = measure(
        &table,
        &file,
        copies,
        ifc.as_deref(),
        &folder,
        keep.is_some(),
    );
    if keep.is_none() {
        std::fs::remove_dir_all(&own)?;
    }
    result
}

fn measure(
    table: &Table,
    file: &str,
    copies: u32,
    ifc: Option<&Path>,
    folder: &Path,
    keeps: bool,
) -> Done {
    let path = |name: &str| folder.join(name);
    let mut desk = Desk::new();
    let mut drawing = path("drawing.frato");
    if file != "new" {
        desk.run("file.open", &json!({"path": std::path::absolute(file)?}))?;
        if copies > 0 {
            desk.run("edit.select", &json!({"mode": "all"}))?;
            let by = json!({"by": [30_000, 0, 0], "count": copies});
            desk.run("modify.copy", &by)?;
            desk.run("edit.select", &json!({"mode": "none"}))?;
        }
    }
    desk.settle();
    desk.run("file.save", &json!({ "path": drawing }))?;
    println!(
        "{} parts, {} joints, {} constructions, on {}",
        desk.session.elements().len(),
        desk.session.joints().len(),
        desk.session.constructions().len(),
        desk.gpu.adapter.get_info().name
    );
    println!(
        "{:<34} {:>9} {:>9} {:>9}   {:>9} {:>9}",
        "least of all runs, ms", "command", "picture", "done", "most: cmd", "done"
    );

    if table.wants("open") {
        // Each time in a program that has nothing worked out yet.
        let mut all: Vec<Times> = Vec::new();
        for _ in 0..table.times {
            let mut fresh = Desk::new();
            let begin = Instant::now();
            fresh.run("file.open", &json!({ "path": drawing }))?;
            let command = begin.elapsed();
            let picture = fresh.settle();
            all.push([command, picture, begin.elapsed()].map(|time| time.as_secs_f64() * 1000.0));
        }
        let least = |at: usize| {
            let times = all.iter().filter_map(|times| times.get(at).copied());
            times.fold(f64::INFINITY, f64::min)
        };
        let [command, picture, done] = [least(0), least(1), least(2)];
        println!("{:<34} {command:>9.1} {picture:>9.1} {done:>9.1}", "open");
    }
    table.line(&mut desk, "nothing happens", nothing, nothing)?;
    if table.wants("inside") {
        inside(table, &mut desk);
    }
    let command =
        |id: &'static str, params: Value| move |desk: &mut Desk| desk.run(id, &params).map(|_| ());
    drawing.set_file_name("saved.frato");
    table.line(
        &mut desk,
        "save",
        command("file.save", json!({ "path": drawing })),
        nothing,
    )?;

    if let Some(id) = single(&desk.session) {
        let one = json!([id]);
        let none = command("edit.select", json!({"mode": "none"}));
        table.line(
            &mut desk,
            "choose one",
            command("edit.select", json!({ "elements": one })),
            &none,
        )?;
        table.line(
            &mut desk,
            "choose everything",
            command("edit.select", json!({"mode": "all"})),
            &none,
        )?;
        let hide = command("edit.show", json!({"elements": one, "mode": "hide"}));
        let show = command("edit.show", json!({"mode": "all"}));
        table.line(&mut desk, "hide one", &hide, |desk| {
            show(desk)?;
            desk.settle();
            Ok(())
        })?;
        let away = json!({"elements": one, "by": [0, 0, 10]});
        let away = command("modify.move", away);
        let back = |desk: &mut Desk| desk.back();
        table.line(&mut desk, "move one timber", &away, back)?;
        if table.wants("undo the move") {
            away(&mut desk)?;
            desk.settle();
            table.line(
                &mut desk,
                "undo the move",
                command("edit.undo", json!({})),
                |desk| {
                    desk.run("edit.redo", &json!({}))?;
                    desk.settle();
                    Ok(())
                },
            )?;
            desk.back()?;
        }
        let longer = json!({"elements": one, "end": "end", "by": 10});
        table.line(
            &mut desk,
            "one timber longer",
            command("modify.length", longer),
            back,
        )?;
        let copy = json!({"elements": one, "by": [0, 0, 5000]});
        table.line(
            &mut desk,
            "copy one timber",
            command("modify.copy", copy),
            back,
        )?;
        table.line(
            &mut desk,
            "delete one timber",
            command("edit.delete", json!({ "elements": one })),
            back,
        )?;
        if let Some(wall) = wall_to_move(&desk.session) {
            table.line(&mut desk, "move a wall", command("wall.edit", wall), back)?;
        }
        if let Some(rafter) = timber_of(&desk.session, "roof") {
            let pitch = json!({"elements": [rafter], "pitch": 0.7});
            table.line(
                &mut desk,
                "another pitch",
                command("roof.edit", pitch),
                back,
            )?;
        }
        let number = json!({"purpose": "production", "keep": false});
        table.line(
            &mut desk,
            "number",
            command("list.number", number.clone()),
            back,
        )?;
        desk.run("list.number", &number)?;
        desk.settle();
        for list in ["production", "order", "material"] {
            let show = |desk: &mut Desk| {
                let made = desk.session.list_of(list, PartFilter::default());
                made.map(|_| ()).map_err(Into::into)
            };
            table.line(&mut desk, &format!("list {list}"), show, nothing)?;
        }
        table.line(
            &mut desk,
            "check for clashes",
            command("model.check", json!({})),
            nothing,
        )?;
        check_beside(table, &mut desk);
        if table.wants("inside") {
            for find in ["overlap", "apart", "headroom", "through"] {
                let only = command("model.check", json!({ "find": [find] }));
                table.line(
                    &mut desk,
                    &format!("  inside the check: {find}"),
                    only,
                    nothing,
                )?;
            }
        }
        for (name, id, params) in [
            (
                "sheets of parts",
                "sheet.part",
                json!({"path": path("parts.pdf")}),
            ),
            (
                "plans of walls",
                "sheet.plans",
                json!({"path": path("plans.pdf"), "by": "group"}),
            ),
            (
                "plan of the house",
                "sheet.plan",
                json!({"path": path("house.pdf")}),
            ),
            (
                "ground plans",
                "sheet.ground_plan",
                json!({"path": path("ground.pdf")}),
            ),
            (
                "plans for a permit",
                "sheet.permit",
                json!({"path": path("permit.pdf")}),
            ),
        ] {
            // What was drawn before is not known a second time.
            table.line(&mut desk, name, command(id, params), nothing)?;
        }
        table.line(
            &mut desk,
            "write IFC",
            command("file.export_ifc", json!({"path": path("out.ifc")})),
            nothing,
        )?;
        table.line(
            &mut desk,
            "write BTLx",
            command("file.export_btlx", json!({"path": path("out.btlx")})),
            nothing,
        )?;
        if keeps {
            std::fs::write(path("results.txt"), results(&mut desk.session)?)?;
        }
    }
    let own = path("out.ifc");
    let own = own.is_file().then_some(own.as_path());
    for (name, file) in [("read IFC of our own", own), ("read a large IFC", ifc)] {
        if let Some(file) = file.filter(|_| table.wants(name)) {
            let read = command("file.import_ifc", json!({ "path": file }));
            let mut fresh = Desk::new();
            table.line(&mut fresh, name, read, |desk| {
                *desk = Desk::new();
                Ok(())
            })?;
        }
    }
    Ok(())
}
