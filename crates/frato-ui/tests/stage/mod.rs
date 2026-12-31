//! The whole window on a test stage: the real session, file dialogs that answer at once, and short
//! ways to type and to look at what is shown.

#![allow(
    dead_code,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use std::{cell::RefCell, path::PathBuf, rc::Rc};

use egui::{
    Event, Id, Key, Modifiers, Rect,
    accesskit::{Role, Toggled},
};
use egui_kittest::{
    Harness, Node,
    kittest::{NodeT, Queryable},
};
use frato_ui::{FileDialogs, FileReply, FileRequest, LookAt, Output, Pick, Settings, Ui};

use crate::host::Host;

/// What the window asked for, and what it will be told.
#[derive(Debug, Default)]
pub struct Files {
    pub asked: Vec<FileRequest>,
    /// The dialog stays open until a reply lies here.
    pub reply: Option<FileReply>,
}

struct FakeDialogs(Rc<RefCell<Files>>);

impl FileDialogs for FakeDialogs {
    fn ask(&mut self, request: FileRequest) {
        self.0.borrow_mut().asked.push(request);
    }

    fn reply(&mut self) -> Option<FileReply> {
        self.0.borrow_mut().reply.take()
    }
}

pub struct Scene {
    pub host: Host,
    pub window: Ui,
    pub files: Rc<RefCell<Files>>,
    pub output: Option<Output>,
    pub invoked: Vec<&'static str>,
    /// What was said for each of those.
    pub given: Vec<serde_json::Value>,
    /// Where the viewport was to move last.
    pub look_at: Option<LookAt>,
    /// What came back with a saved view.
    pub view: Option<serde_json::Value>,
    /// How often another drawing came.
    pub opened: usize,
    /// How often somebody ended an activity.
    pub ended: usize,
    /// How often the last click for one was taken back.
    pub taken_back: usize,
    /// The points that were typed for one.
    pub points: Vec<[f64; 3]>,
    /// The answers to the choices of one.
    pub chosen: Vec<(&'static str, usize)>,
    /// How many keys the viewport got to see.
    pub viewport_keys: usize,
}

pub struct Stage {
    pub harness: Harness<'static, Scene>,
}

impl Stage {
    pub fn new(host: Host) -> Self {
        Self::with(host, Settings::default(), [1280.0, 800.0], 1.0)
    }

    pub fn with(host: Host, settings: Settings, size: [f32; 2], scale: f32) -> Self {
        let files = Rc::new(RefCell::new(Files::default()));
        let scene = Scene {
            host,
            window: Ui::new(settings, Box::new(FakeDialogs(Rc::clone(&files)))),
            files,
            output: None,
            invoked: Vec::new(),
            given: Vec::new(),
            look_at: None,
            view: None,
            opened: 0,
            ended: 0,
            taken_back: 0,
            points: Vec::new(),
            chosen: Vec::new(),
            viewport_keys: 0,
        };
        let harness = Harness::builder()
            .with_size(size)
            .with_pixels_per_point(scale)
            .with_max_steps(80)
            .build_ui_state(
                |ui, scene: &mut Scene| {
                    let whole = ui.ctx().content_rect();
                    let mut root = ui.new_child(egui::UiBuilder::new().max_rect(whole));
                    root.set_clip_rect(whole);
                    let output = scene.window.show(&mut root, &mut scene.host, |ui| {
                        let is_key = |event: &&Event| matches!(event, Event::Key { .. });
                        scene.viewport_keys +=
                            ui.input(|input| input.events.iter().filter(is_key).count());
                    });
                    for (id, params) in &output.invoked {
                        scene.invoked.push(id);
                        scene.given.push(params.clone());
                    }
                    scene.look_at = output.look_at.clone().or(scene.look_at.take());
                    scene.view = output.view.clone().or(scene.view.take());
                    scene.opened += usize::from(output.opened);
                    scene.ended += usize::from(output.ended);
                    scene.taken_back += usize::from(output.taken_back);
                    let typed = output.point.map(|point| point.to_array());
                    scene.points.extend(typed);
                    scene.chosen.extend(output.chosen);
                    scene.output = Some(output);
                },
                scene,
            );
        let mut stage = Self { harness };
        stage.run();
        stage
    }

    pub fn run(&mut self) {
        self.harness.run_ok();
    }

    pub fn host(&mut self) -> &mut Host {
        &mut self.harness.state_mut().host
    }

    pub fn window(&mut self) -> &mut Ui {
        &mut self.harness.state_mut().window
    }

    pub fn viewport(&self) -> Rect {
        self.harness.state().output.as_ref().unwrap().viewport
    }

    // Keyboard

    /// Types the text; `\n` is Enter, `\r` is Ctrl+Enter and `\t` is Tab.
    pub fn write(&mut self, script: &str) -> &mut Self {
        self.run();
        for event in typed(script) {
            self.harness.event(event);
            self.run();
        }
        self
    }

    /// The same with every key in one frame, as after a slow command.
    pub fn write_at_once(&mut self, script: &str) -> &mut Self {
        self.harness.input_mut().events.extend(typed(script));
        self.harness.step();
        self.run();
        self
    }

    /// The same in two frames and not until the window is quiet: for many lines one after another.
    pub fn write_quickly(&mut self, script: &str) -> &mut Self {
        self.harness.input_mut().events.extend(typed(script));
        self.harness.step();
        self.harness.step();
        self
    }

    /// Presses the keys one after the other as Windows reports them on a German keyboard: `V Alt+S`.
    pub fn strike(&mut self, keys: &str) -> &mut Self {
        for key in keys.split(' ') {
            self.harness.input_mut().events.extend(struck(key));
            self.run();
        }
        self
    }

    pub fn press(&mut self, key: Key) -> &mut Self {
        self.press_with(Modifiers::NONE, key)
    }

    pub fn press_with(&mut self, modifiers: Modifiers, key: Key) -> &mut Self {
        self.harness.key_press_modifiers(modifiers, key);
        self.run();
        self
    }

    pub fn pick(&mut self, pick: Pick) -> bool {
        let scene = self.harness.state_mut();
        let taken = scene.window.pick(&mut scene.host, pick);
        self.run();
        taken
    }

    // What is shown

    pub fn focus(&self) -> Option<Id> {
        self.harness.ctx.memory(|memory| memory.focused())
    }

    pub fn bar_has_focus(&self) -> bool {
        self.focus() == Some(Id::unique("frato command line"))
    }

    pub fn bar(&self) -> Node<'_> {
        let bar = Id::unique("frato command line").accesskit_id();
        let mut fields = self.harness.query_all_by_role(Role::TextInput);
        fields
            .find(|field| field.accesskit_node().locate().0 == bar)
            .expect("the command line is always there")
    }

    /// What stands in the command line.
    pub fn line(&self) -> String {
        self.bar().value().unwrap_or_default()
    }

    /// The name of the open question, or of the line itself.
    pub fn question(&self) -> String {
        self.bar().accesskit_node().label().unwrap_or_default()
    }

    pub fn field<'a>(&'a self, label: &'a str) -> Node<'a> {
        self.harness.get_by_role_and_label(Role::TextInput, label)
    }

    pub fn shows(&self, part: &str) -> bool {
        self.harness
            .query_all_by_label_contains(part)
            .next()
            .is_some()
    }

    /// The first text in the window that contains the part.
    pub fn told(&self, part: &str) -> String {
        let node = self.harness.query_all_by_label_contains(part).next();
        let node = node.unwrap_or_else(|| panic!("nobody says {part}"));
        let node = node.accesskit_node();
        node.label().or_else(|| node.value()).unwrap_or_default()
    }

    pub fn click(&mut self, label: &str) -> &mut Self {
        self.harness.get_by_label(label).click();
        self.run();
        self
    }

    /// Goes to one of the lists.
    pub fn tab(&mut self, name: &str) -> &mut Self {
        self.harness.get_by_role_and_label(Role::Tab, name).click();
        self.run();
        self
    }

    /// The names of the tabs that are open.
    pub fn open_tabs(&self) -> Vec<String> {
        let tabs = self.harness.query_all_by_role(Role::Tab);
        let nodes = tabs.map(|tab| tab.accesskit_node());
        let open = nodes.filter(|tab| tab.toggled() == Some(Toggled::True));
        open.filter_map(|tab| tab.label()).collect()
    }

    // What arrived at the host and at the file dialogs

    /// The last question for a file name.
    pub fn asked(&self) -> Option<FileRequest> {
        self.harness.state().files.borrow().asked.last().cloned()
    }

    /// Closes the file dialog.
    pub fn reply(&mut self, reply: FileReply) -> &mut Self {
        let files = Rc::clone(&self.harness.state().files);
        files.borrow_mut().reply = Some(reply);
        // The window looks for the reply ten times a second.
        self.harness.run_steps(12);
        self.run();
        self
    }

    pub fn commands(&self) -> Vec<&str> {
        let log = &self.harness.state().host.log;
        log.iter().map(|(id, _)| id.as_str()).collect()
    }

    pub fn last(&self) -> (&str, serde_json::Value) {
        let last = self.harness.state().host.log.last();
        last.map_or(("", serde_json::Value::Null), |(id, params)| {
            (id.as_str(), params.clone())
        })
    }
}

/// What Windows reports for a key, down and up. `Num*` and `Num5` are those of the number pad, `~D` is
/// a D that is held down until it repeats itself.
pub fn struck(name: &str) -> Vec<Event> {
    let mut modifiers = Modifiers::NONE;
    let mut name = name;
    while let Some((held, rest)) = name.split_once('+').filter(|(_, rest)| !rest.is_empty()) {
        match held {
            "Ctrl" => modifiers = modifiers | Modifiers::CTRL | Modifiers::COMMAND,
            "Alt" => modifiers |= Modifiers::ALT,
            "Shift" => modifiers |= Modifiers::SHIFT,
            other => panic!("{other} is not held down"),
        }
        name = rest;
    }
    let repeats = name.starts_with('~');
    let name = name.trim_start_matches('~');
    // The key that egui names, the place it has on an American keyboard, and what it writes.
    let (key, physical_key, text) = match name {
        "Num*" => (None, None, "*"),
        ">" => (None, None, ">"),
        "*" => (Some(Key::CloseBracket), Some(Key::CloseBracket), "*"),
        "/" => (Some(Key::Slash), Some(Key::Num7), "/"),
        "?" => (Some(Key::Questionmark), Some(Key::Minus), "?"),
        "Ä" => (Some(Key::Quote), Some(Key::Quote), "ä"),
        "Z" => (Some(Key::Z), Some(Key::Y), "z"),
        // AltGr and Q; the system takes AltGr away.
        "@" => (Some(Key::Q), Some(Key::Q), "@"),
        "Num5" => (Some(Key::Num5), None, "5"),
        "Space" => (Some(Key::Space), Some(Key::Space), " "),
        _ => {
            let key = Key::from_name(name).unwrap_or_else(|| panic!("{name} is no key"));
            let text = if name.chars().count() == 1 { name } else { "" };
            (Some(key), Some(key), text)
        }
    };
    if "*/?>".contains(name) {
        modifiers |= Modifiers::SHIFT;
    }
    let text = if modifiers.shift {
        text.to_owned()
    } else {
        text.to_lowercase()
    };
    let event = |pressed, repeat| {
        key.map(|key| Event::Key {
            key,
            physical_key,
            pressed,
            repeat,
            modifiers,
        })
    };
    // Ctrl takes the text away, Alt does not.
    let text = (!text.is_empty() && !modifiers.ctrl).then_some(Event::Text(text));
    let down = |repeat| event(true, repeat).into_iter().chain(text.clone());
    let again = if repeats { 2 } else { 0 };
    let again = (0..again).flat_map(|_| down(true));
    down(false)
        .chain(again)
        .chain(event(false, false))
        .collect()
}

fn typed(script: &str) -> Vec<Event> {
    let press = |key, modifiers| Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    };
    let mut events = Vec::new();
    for part in script.split_inclusive(['\n', '\r', '\t']) {
        let words = part.trim_end_matches(['\n', '\r', '\t']);
        if !words.is_empty() {
            events.push(Event::Text(words.to_owned()));
        }
        match part.chars().last() {
            Some('\n') => events.push(press(Key::Enter, Modifiers::NONE)),
            Some('\r') => events.push(press(Key::Enter, Modifiers::COMMAND)),
            Some('\t') => events.push(press(Key::Tab, Modifiers::NONE)),
            _ => {}
        }
    }
    events
}

pub fn chosen(path: &str) -> FileReply {
    FileReply::Chosen(PathBuf::from(path))
}
