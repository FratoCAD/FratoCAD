//! The window with a small roof truss in the real session, drawn as boxes.
//!
//! ```text
//! cargo run -p frato-ui --example demo
//! cargo run -p frato-ui --example demo -- --screenshot out.png --light --english
//!     --size 1920x1080 --scale 1.5 --scene beam --layout workbench
//! cargo run -p frato-ui --example demo -- --screenshot out.png --select 1,4 --type 'move|x500'
//!     --active '0;0;200'
//! cargo run -p frato-ui --example demo -- --screenshot out.png --tab assemblies --area evaluate
//!     --row Binder
//! ```
//!
//! In the typed text `|` is Enter.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::cast_possible_truncation
)]

#[path = "../tests/host/mod.rs"]
mod host;
#[path = "demo/view.rs"]
mod view;

use std::{fs::File, io::BufWriter, path::PathBuf};

use egui::{Event, Key, Modifiers, vec2};
use egui_kittest::{
    Harness,
    kittest::{NodeT, Queryable},
};
use frato_command::{CommandGroup, CommandHost, CommandSpec, Language, Message, Text};
use frato_geom::DVec3;
use frato_ui::{
    Content, FileDialogs, FileReply, FileRequest, Layout, ListTab, NativeDialogs, Pick, Settings,
    Ui, theme::Shade,
};
use host::Host;
use serde_json::json;
use view::{Solid, View};

struct App {
    host: Host,
    window: Ui,
    view: View,
}

impl App {
    fn new(host: Host, settings: Settings, dialogs: impl FileDialogs + 'static) -> Self {
        let mut window = Ui::new(settings, Box::new(dialogs));
        for spec in view::COMMANDS {
            window.add_command(spec);
        }
        // The program itself brings these; here they only show their buttons.
        for (id, word, group) in [
            (
                "agents.connect",
                Text::new("agents", "agenten"),
                CommandGroup::File,
            ),
            (
                "view.measure",
                Text::new("measure", "messen"),
                CommandGroup::List,
            ),
            (
                "view.plane_face",
                Text::new("plane", "ebene"),
                CommandGroup::List,
            ),
            (
                "view.plane_view",
                Text::new("sheet", "bildebene"),
                CommandGroup::List,
            ),
            (
                "view.plane_off",
                Text::new("free", "frei"),
                CommandGroup::List,
            ),
        ] {
            window.add_command(CommandSpec {
                id,
                word,
                label: word,
                help: word,
                group,
                shortcut: None,
                params: &[],
            });
        }
        const SNAPS: [(&str, Text); 6] = [
            ("snap.end", Text::new("corners", "ecken")),
            ("snap.mid", Text::new("middles", "mitten")),
            ("snap.intersection", Text::new("crossings", "kreuzungen")),
            ("snap.perpendicular", Text::new("squareon", "lot")),
            ("snap.edge", Text::new("edges", "kanten")),
            ("snap.axis", Text::new("axes", "achsen")),
        ];
        let mouse = ("view.mouse", Text::new("mouse", "maus"));
        for (id, word) in SNAPS.into_iter().chain([mouse]) {
            window.add_command(CommandSpec {
                id,
                word,
                label: word,
                help: word,
                group: CommandGroup::Edit,
                shortcut: None,
                params: &[],
            });
        }
        window.set_switched(&["snap.end", "snap.mid", "snap.intersection", "snap.edge"]);
        window.set_mouse_hint(Some(view::mouse_hint()));
        Self {
            host,
            window,
            view: View::default(),
        }
    }

    fn frame(&mut self, root: &mut egui::Ui) {
        if self.host.session.poll() {
            self.window.model_changed();
        }
        let scene = self.host.session.scene();
        let solids: Vec<Solid> = scene.items.iter().map(Solid::of).collect();
        let joints = self.host.joints();
        let running = self.window.running();
        let shade = self.window.settings().shade;
        let mut seen = view::Seen::default();
        let view = &mut self.view;
        self.window.set_dragging(view.dragging);
        let output = self.window.show(root, &mut self.host, |ui| {
            seen = view.show(ui, &solids, &joints, running.as_ref(), shade);
        });
        for (id, _) in output.invoked {
            self.view.run(id);
        }
        self.window.set_pointer(seen.pointer);
        if let Some(click) = seen.click {
            let taken = click
                .picks
                .iter()
                .any(|pick| self.window.pick(&mut self.host, *pick));
            if !taken {
                let element = click.picks.iter().find_map(|pick| match pick {
                    Pick::Element(id) => Some(*id),
                    _ => None,
                });
                let mode = match (element, click.add) {
                    (Some(id), true) if self.host.selection().contains(&id) => "remove",
                    (Some(_), true) => "add",
                    (None, true) => return,
                    (Some(_), false) => "replace",
                    (None, false) => "none",
                };
                let params = match element {
                    Some(id) => json!({"elements": [id], "mode": mode}),
                    None => json!({"mode": mode}),
                };
                self.host.execute("edit.select", &params).unwrap();
            }
            root.ctx().request_repaint();
        }
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.frame(ui);
    }
}

/// Another division of the window, made of data only.
const WORKBENCH: &str = r#"[
    {"content": "command_bar", "side": "top", "size": 68, "visible": true},
    {"content": {"tools": {"groups": ["file", "edit", "create", "move", "change"]}},
        "side": "top", "size": 54, "visible": true},
    {"content": "status", "side": "bottom", "size": 24, "visible": true},
    {"content": "defaults", "side": "bottom", "size": 34, "visible": true},
    {"content": "lists", "side": "right", "size": 400, "visible": true},
    {"content": {"tools": {"groups": ["view", "cut", "joint", "list"]}},
        "side": "left", "size": 92, "visible": true},
    {"content": "inspector", "side": "bottom", "size": 210, "visible": true},
    {"content": {"title": {"commands": []}}, "side": "top", "size": 40, "visible": false}
]"#;

struct Options {
    screenshot: Option<PathBuf>,
    size: egui::Vec2,
    scale: f32,
    scene: String,
    select: Vec<u64>,
    text: String,
    active: Option<DVec3>,
    /// The lists are open, and the model has something for each of them.
    lists: bool,
    /// The row that is clicked in the open list.
    row: String,
    settings: Settings,
}

fn options() -> Options {
    let mut options = Options {
        screenshot: None,
        size: vec2(1280.0, 800.0),
        scale: 1.0,
        scene: String::new(),
        select: Vec::new(),
        text: String::new(),
        active: None,
        lists: false,
        row: String::new(),
        settings: Settings::default(),
    };
    let mut arguments = std::env::args().skip(1);
    while let Some(argument) = arguments.next() {
        let mut value = || arguments.next().expect("this option needs a value");
        match argument.as_str() {
            "--screenshot" => options.screenshot = Some(value().into()),
            "--size" => {
                let size = value();
                let (width, height) = size.split_once('x').expect("--size 1280x800");
                options.size = vec2(width.parse().unwrap(), height.parse().unwrap());
            }
            "--scale" => options.scale = value().parse().expect("--scale 1.5"),
            "--scene" => options.scene = value(),
            "--select" => {
                let ids = value();
                options.select = ids.split(',').map(|id| id.parse().unwrap()).collect();
            }
            "--active" => {
                let point = value();
                let values = point.split(';').map(|value| value.parse().unwrap());
                options.active = DVec3::from_slice(&values.collect::<Vec<_>>()).into();
            }
            "--tab" => {
                options.lists = true;
                options.settings.list_tab = serde_json::from_value(json!(value())).unwrap();
            }
            "--row" => options.row = value().replace('_', " "),
            "--list" => options.settings.lists.layout = value(),
            "--area" => {
                options.settings.work_area = serde_json::from_value(json!(value())).unwrap();
            }
            "--type" => options.text = value().replace('|', "\n"),
            "--light" | "--dark" => {
                let is_light = argument == "--light";
                options.settings.shade = if is_light { Shade::Light } else { Shade::Dark };
                options.settings.keeps_shade = true;
            }
            "--english" => options.settings.language = Language::English,
            "--german" => options.settings.language = Language::German,
            "--layout" => {
                options.settings.layout = match value().as_str() {
                    "workbench" => serde_json::from_str(WORKBENCH).unwrap(),
                    _ => Layout::default(),
                }
            }
            other => panic!("unknown option {other}"),
        }
    }
    options
}

fn main() -> eframe::Result {
    let options = options();
    if let Some(path) = &options.screenshot {
        screenshot(&options, path);
        return Ok(());
    }
    let window = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size(options.size)
            .with_min_inner_size(vec2(720.0, 440.0)),
        ..eframe::NativeOptions::default()
    };
    eframe::run_native(
        "FratoCAD",
        window,
        Box::new(move |context| {
            let dialogs = NativeDialogs::for_window(context);
            Ok(Box::new(App::new(
                Host::saved_truss(),
                options.settings,
                dialogs,
            )))
        }),
    )
}

/// A picture must not open dialogs on the screen.
struct NoDialogs;

impl FileDialogs for NoDialogs {
    fn ask(&mut self, _request: FileRequest) {}

    fn reply(&mut self) -> Option<FileReply> {
        None
    }
}

/// Draws one scene without a window.
fn screenshot(options: &Options, path: &PathBuf) {
    let mut settings = options.settings.clone();
    if matches!(options.scene.as_str(), "parts" | "arrange") {
        settings.list_tab = ListTab::Parts;
    }
    if options.lists || matches!(options.scene.as_str(), "parts" | "lists" | "many" | "empty") {
        for area in &mut settings.layout.areas {
            area.visible |= area.content == Content::Lists;
        }
    }
    let host = match options.scene.as_str() {
        "empty" => Host::default(),
        "many" => Host::with_count(5000),
        "unsaved" => Host::truss(),
        _ => Host::saved_truss(),
    };
    let mut harness = Harness::builder()
        .with_size(options.size / options.scale)
        .with_pixels_per_point(options.scale)
        .with_max_steps(60)
        .wgpu()
        .build_ui_state(
            |ui, app: &mut App| {
                // The test window has a margin of its own.
                let whole = ui.ctx().content_rect();
                let mut root = ui.new_child(egui::UiBuilder::new().max_rect(whole));
                root.set_clip_rect(whole);
                app.frame(&mut root);
            },
            App::new(host, settings, NoDialogs),
        );
    harness.run_ok();
    if options.lists {
        fill(&mut harness);
    }
    if !options.select.is_empty() {
        harness.state_mut().host.select(&options.select);
    }
    harness.state_mut().window.set_active_point(options.active);
    if !options.row.is_empty() {
        harness
            .get_by_role_and_label(egui::accesskit::Role::Row, &options.row)
            .click();
        harness.run_ok();
    }
    play(&mut harness, &options.scene);
    write(&mut harness, &options.text);
    harness.run_ok();
    let image = harness.render().expect("the picture could not be drawn");
    let file = BufWriter::new(File::create(path).unwrap());
    let mut encoder = png::Encoder::new(file, image.width(), image.height());
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().unwrap();
    writer.write_image_data(image.as_raw()).unwrap();
}

/// A plan with three layers in their colours, 9 by 6 m.
fn plan(names: [&str; 3]) -> PathBuf {
    let mut layers = String::new();
    let mut lines = String::new();
    for (name, colour, chains) in [
        (names[0], 1, vec![[0, 0, 9000, 0], [9000, 0, 9000, 6000]]),
        (names[1], 5, vec![[1000, 0, 2000, 0]]),
        (names[2], 3, vec![[0, 6000, 9000, 6000]; 40]),
    ] {
        layers += &format!("0\nLAYER\n2\n{name}\n70\n0\n62\n{colour}\n");
        for [x1, y1, x2, y2] in chains {
            lines += &format!("0\nLINE\n8\n{name}\n10\n{x1}\n20\n{y1}\n11\n{x2}\n21\n{y2}\n");
        }
    }
    let path = host::folder().join("Obergeschoss.dxf");
    let text = format!(
        "0\nSECTION\n2\nTABLES\n0\nTABLE\n2\nLAYER\n{layers}0\nENDTAB\n0\nENDSEC\n\
         0\nSECTION\n2\nENTITIES\n{lines}0\nENDSEC\n0\nEOF\n"
    );
    std::fs::write(&path, text).unwrap();
    path
}

/// Something for every list: assemblies, walls, saved views, aids, a plan, names, findings and
/// messages.
fn fill(harness: &mut Harness<'_, App>) {
    let settings = harness.state().window.settings().clone();
    let german = settings.language == Language::German;
    let word = |de: &'static str, en: &'static str| if german { de } else { en };
    let pair = word("Sparrenpaar", "Pair of rafters");
    let plan = plan(
        word("Wand Möbel Treppe", "Walls Furniture Stairs")
            .split(' ')
            .collect::<Vec<_>>()
            .try_into()
            .unwrap(),
    );
    let language = word("de", "en");
    for (id, params) in [
        (
            "wall.create",
            json!({"start": [0, -3000, 0], "end": [6000, -3000, 0], "language": language,
                "name": word("Südwand", "South wall")}),
        ),
        (
            "wall.create",
            json!({"start": [0, -7000, 0], "end": [0, -3000, 0], "build_up": "inner",
                "name": word("Giebel", "Gable")}),
        ),
        (
            "wall.opening",
            json!({"wall": 1, "position": 1000, "width": 1200, "height": 1000, "sill": 900}),
        ),
        (
            "wall.opening",
            json!({"wall": 1, "position": 4000, "width": 900, "height": 2100, "sill": 0,
                "kind": "door"}),
        ),
        (
            "name.set",
            json!({"pattern": word("Kehlbohle*", "Valley*"), "ifc": "member", "colour": "#2f6fb0",
                "lists": ["production", "order"], "add_length": 100}),
        ),
        (
            "field.set",
            json!({"key": "surface", "title_de": "Oberfläche", "title_en": "Surface",
                "values": word("sägerau;gehobelt", "rough;planed")}),
        ),
        (
            "field.set",
            json!({"key": "lot", "title_de": "Lieferlos", "title_en": "Delivery"}),
        ),
        (
            "field.value",
            json!({"elements": [2, 3], "key": "surface", "value": word("gehobelt", "planed")}),
        ),
        ("file.import_dxf", json!({"path": plan, "unit": "mm"})),
        ("assembly.create", json!({"elements": [2, 3], "name": pair})),
        (
            "assembly.create",
            json!({"elements": [1, 2, 3], "name": word("Binder", "Truss")}),
        ),
        ("aid.line", json!({"from": [0, 0, 0], "to": [0, 4000, 0]})),
        (
            "aid.grid",
            json!({"x_distances": "3*2000", "y_distances": "4000"}),
        ),
        ("view.save", json!({"name": word("Übersicht", "Overview")})),
        ("edit.show", json!({"elements": [2, 3], "mode": "isolate"})),
        ("view.save", json!({"name": pair})),
        ("edit.show", json!({"mode": "all"})),
        ("edit.select", json!({"mode": "none"})),
    ] {
        harness.state_mut().host.run(id, &params);
        harness.run_ok();
    }
    write(harness, word("kollision\n", "clash\n"));
    harness.key_press_modifiers(Modifiers::COMMAND, Key::Enter);
    harness.run_ok();
    // The check goes to its findings.
    let App { window, .. } = harness.state_mut();
    window.set_settings(settings);
    window.error(Message::new(
        "The file could not be written: the disk is full.",
        "Die Datei ließ sich nicht schreiben: Der Datenträger ist voll.",
    ));
    harness.run_ok();
}

fn write(harness: &mut Harness<'_, App>, text: &str) {
    for line in text.split_inclusive('\n') {
        harness.event(Event::Text(line.trim_end_matches('\n').to_owned()));
        if line.ends_with('\n') {
            harness.key_press(Key::Enter);
        }
        harness.run_ok();
    }
}

/// Brings the window into the state the picture is about, mostly by typing.
fn play(harness: &mut Harness<'_, App>, scene: &str) {
    let german = harness.state().window.settings().language == Language::German;
    let word = |de: &'static str, en: &'static str| if german { de } else { en };
    match scene {
        "beam" => {
            harness.state_mut().host.select(&[2]);
            write(harness, word("balken\n", "beam\n"));
            write(harness, "0;1200;0\n@6000;0;0\n");
        }
        "error" => {
            harness.state_mut().host.select(&[4]);
            write(
                harness,
                word(
                    "balken 0;1200;0 6000;12oo;0 100",
                    "beam 0;1200;0 6000;12oo;0 100",
                ),
            );
            write(harness, "\n");
        }
        "elements" => {
            write(harness, word("kopieren\n", "copy\n"));
            for id in [2, 3] {
                let App { window, host, .. } = harness.state_mut();
                assert!(window.pick(host, Pick::Element(id)));
            }
            harness.run_ok();
        }
        "mixed" | "parts" | "lists" => {
            harness.state_mut().host.select(&[2, 3, 5, 6]);
            harness.run_ok();
        }
        "palette" => {
            harness.key_press_modifiers(Modifiers::COMMAND, Key::K);
            harness.run_ok();
            write(harness, word("ver", "jo"));
        }
        "unsaved" => {
            harness.key_press_modifiers(Modifiers::COMMAND, Key::N);
            harness.run_ok();
        }
        "arrange" => write(harness, word("anordnung\n", "arrange\n")),
        "notices" => {
            harness.state_mut().host.select(&[1, 4]);
            harness.key_press(Key::Delete);
            harness.run_ok();
            harness.state_mut().window.error(Message::new(
                "The file could not be written: the disk is full.",
                "Die Datei ließ sich nicht schreiben: Der Datenträger ist voll.",
            ));
            harness.run_ok();
        }
        "tooltip" => {
            harness.get_by_label(word("Schieben", "Move")).hover();
            harness.run_ok();
            harness.step_dt_for(1.0);
        }
        "defaults" => {
            harness.state_mut().host.select(&[2]);
            let label = word("Neue Hölzer: Querschnitt", "New elements: Section");
            harness.get_by_label(label).click();
            harness.run_ok();
            harness.key_press_modifiers(Modifiers::COMMAND, Key::A);
            write(harness, "80\n");
        }
        "cutting" => {
            let label = word("Zuschnittplan", "Cutting plan");
            // The tool has the same name, but is no switch.
            harness
                .get_all_by_label(label)
                .find(|button| button.accesskit_node().toggled().is_some())
                .expect("the lists of the parts are open")
                .click();
            harness.run_ok();
        }
        "front" => {
            harness
                .get_by_label(word("Von vorne", "From the front"))
                .click();
            harness.run_ok();
        }
        "point" => {
            write(harness, word("balken\n", "beam\n"));
            let App { window, host, .. } = harness.state_mut();
            assert!(window.pick(host, Pick::Point(DVec3::new(0.0, 1200.0, 0.0))));
            harness.run_ok();
        }
        // Any command by its id, up to its first question.
        id => {
            let host = &mut harness.state_mut().host;
            let spec = host.specs().iter().find(|spec| spec.id == id).copied();
            if let Some(spec) = spec {
                write(harness, word(spec.word.de, spec.word.en));
                write(harness, "\n");
            }
        }
    }
}

trait StepFor {
    fn step_dt_for(&mut self, seconds: f32);
}

impl StepFor for Harness<'_, App> {
    /// Lets time pass, for tooltips.
    fn step_dt_for(&mut self, seconds: f32) {
        let steps = (seconds * 60.0).ceil() as usize;
        for _ in 0..steps {
            self.step();
        }
    }
}
