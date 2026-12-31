//! AI agents work on the drawing through the MCP server of `frato-mcp`: without a window
//! (`fratocad --mcp`, one agent on standard input and output) or beside the running window, where
//! the user switches it on and hands the agent address and token.

use std::path::PathBuf;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, SyncSender, channel, sync_channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use frato_command::{CommandGroup, CommandHost, CommandSpec, Language, Text};
use frato_mcp::{Bridge, BridgeConfig, HttpInfo, HttpOptions, McpConfig, McpServer, PictureSource};
use frato_session::{CatalogReach, KernelGeometry, Session};
use frato_ui::{dialog, tick};
use frato_viewport::{Camera, Scene, StandardView, ViewportState};

use crate::scene;
use crate::settings::{self, Profile};
use crate::studio::Studio;

/// How long a picture waits for the solids. The server gives up a little later.
const PATIENCE: Duration = Duration::from_secs(25);

/// Where a picture can be taken from. The sides are parallel, so that lengths can be compared in them.
#[derive(Clone, Copy)]
enum Place {
    Side(StandardView),
    /// From a corner of the building: degrees from the front to the right, and above the horizon.
    Corner(f64, f64),
}

const VIEWS: [(&str, Place); 13] = [
    ("space", Place::Side(StandardView::Isometric)),
    ("front", Place::Side(StandardView::Front)),
    ("right", Place::Side(StandardView::Right)),
    ("back", Place::Side(StandardView::Back)),
    ("left", Place::Side(StandardView::Left)),
    ("top", Place::Side(StandardView::Top)),
    ("bottom", Place::Side(StandardView::Bottom)),
    ("space_front_left", Place::Corner(-45.0, 35.0)),
    ("space_back_right", Place::Corner(135.0, 35.0)),
    ("space_back_left", Place::Corner(-135.0, 35.0)),
    ("eye_front_right", Place::Corner(35.0, 5.0)),
    ("eye_front_left", Place::Corner(-35.0, 5.0)),
    ("space_below", Place::Corner(45.0, -30.0)),
];

impl Place {
    fn camera(self) -> Camera {
        let mut viewport = ViewportState::default();
        match self {
            Self::Side(view) => viewport.set_view(view),
            Self::Corner(from, up) => {
                let [from, up] = [from, up].map(f64::to_radians);
                viewport.look_from(Some(from), Some(up), None, None);
            }
        }
        viewport.camera
    }
}

/// A session without a window. The user's own lists, materials, catalogue and what the plans for bars and boards take
/// from the settings are there as they are in the window. Only the window can change them.
pub fn session(profile: &Profile) -> Session {
    let mut session = Session::new(Arc::new(KernelGeometry));
    // Do not read the user's catalogue before the allowed folders are known.
    session.reach_of_catalog(Some(CatalogReach::default()));
    settings::load(profile).give_to(profile, &mut session);
    let chosen = session.usual::<frato_session::UsualMaterials>().chosen();
    let _ = session.set_usual(chosen);
    session.allow_keeping_details(false);
    crate::export_permissions::install(&mut session, profile, false);
    session
}

type Wake = Arc<dyn Fn() + Send + Sync>;

/// Draws the model for agents on a graphics device of its own, so that it neither needs nor
/// disturbs the window.
struct Photographer {
    requests: Sender<SyncSender<Scene>>,
    wake: Option<Wake>,
    studio: Mutex<Option<Studio>>,
    is_plain: bool,
}

impl PictureSource for Photographer {
    fn views(&self) -> Vec<String> {
        VIEWS.iter().map(|(name, _)| (*name).to_owned()).collect()
    }

    fn render(&self, view: &str, width: u32, height: u32) -> Result<Vec<u8>, String> {
        let known = VIEWS.iter().find(|(name, _)| *name == view);
        let (_, place) = known.ok_or_else(|| format!("there is no view {view}"))?;
        let (answer, scene) = sync_channel(1);
        let closed = "the drawing is closed";
        self.requests.send(answer).map_err(|_| closed)?;
        if let Some(wake) = &self.wake {
            wake();
        }
        let scene = scene.recv_timeout(PATIENCE).map_err(|error| match error {
            RecvTimeoutError::Timeout => "the solids are still being built, ask again later",
            RecvTimeoutError::Disconnected => closed,
        })?;

        let mut studio = self.studio.lock().unwrap_or_else(PoisonError::into_inner);
        let studio = match &mut *studio {
            Some(open) => open,
            closed => closed.insert(Studio::open(self.is_plain)?),
        };
        studio.take(&scene, place.camera(), [width, height], true)
    }
}

/// The end of the [`Photographer`] on the thread of the session.
struct Models {
    requests: Receiver<SyncSender<Scene>>,
    waiting: Vec<SyncSender<Scene>>,
}

impl Models {
    /// Hands out the model once its solids are complete. A picture that is asked for after a
    /// command therefore always shows what the command did.
    fn answer(&mut self, session: &mut Session) {
        self.waiting.extend(self.requests.try_iter());
        if self.waiting.is_empty() || session.busy() {
            return;
        }
        let mut model = Scene::new();
        let drawn = session.scene();
        scene::carry_over(&drawn, &mut model);
        scene::carry_outlines(&drawn, &mut model);
        scene::carry_rows(&drawn, &mut model);
        for waiting in self.waiting.drain(..) {
            // Whoever gave up waiting does not mind.
            let _ = waiting.try_send(model.clone());
        }
    }
}

fn pictures(wake: Option<Wake>, is_plain: bool) -> (Photographer, Models) {
    let (sender, requests) = channel();
    let photographer = Photographer {
        requests: sender,
        wake,
        studio: Mutex::new(None),
        is_plain,
    };
    let models = Models {
        requests,
        waiting: Vec::new(),
    };
    (photographer, models)
}

fn config(session: &Session, photographer: Photographer, folders: &[PathBuf]) -> McpConfig {
    let mut config = McpConfig::new(session.specs().to_vec());
    let answers = session.usual_answers(Language::English).into_iter();
    config.of_settings = answers
        .map(|(command, param, _)| (command, param))
        .collect();
    config.picture = Some(Arc::new(photographer));
    for folder in folders {
        config.paths = config.paths.allow_write(folder);
    }
    config
}

/// Serves one agent on standard input and output until it leaves.
pub fn serve_stdio(session: &mut Session, folders: &[PathBuf]) -> Result<(), String> {
    let bridge = Bridge::new(BridgeConfig::default());
    let (photographer, mut models) = pictures(None, false);
    let config = config(session, photographer, folders);
    let server =
        McpServer::start_stdio(bridge.client(), config).map_err(|error| error.to_string())?;
    while !server.is_finished() {
        bridge.wait_and_serve(session, Duration::from_millis(20));
        session.poll();
        models.answer(session);
    }
    bridge.close();
    Ok(())
}

pub const COMMAND: CommandSpec = CommandSpec {
    id: "agents.connect",
    word: Text::new("agents", "agenten"),
    label: Text::new("AI agents", "KI-Agenten"),
    help: Text::new(
        "Lets an AI agent on this computer work in this drawing.",
        "Lässt einen KI-Agenten auf diesem Rechner in dieser Zeichnung arbeiten.",
    ),
    group: CommandGroup::File,
    shortcut: None,
    params: &[],
};

struct Running {
    server: McpServer,
    bridge: Bridge,
    models: Models,
}

/// The access of agents to the open window. Off until the user switches it on.
#[derive(Default)]
pub struct Access {
    /// Pictures without the patterns of the materials, like the window.
    pub is_plain: bool,
    open: bool,
    /// Whether agents may read and write files beside the drawing.
    files: bool,
    running: Option<Running>,
    trouble: Option<String>,
}

impl Access {
    pub fn open(&mut self) {
        self.open = true;
    }

    /// Refuses what agents have asked for, because the window is about to close.
    pub fn refuse(&self) {
        if let Some(running) = &self.running {
            running.bridge.refuse();
        }
    }

    /// Carries out what agents have asked for. Call it once per frame.
    pub fn serve(&mut self, session: &mut Session) {
        if let Some(running) = &mut self.running {
            if running.bridge.pending() == 0 {
                running.models.answer(session);
                return;
            }
            // What the user keeps for all drawings is not for agents to change.
            let before = session.allow_keeping_details(false);
            let exports = session.allow_export_storage(false);
            // Nor is the folder of the catalogue, and what lies in it only if they may read there.
            for _ in 0..64 {
                let reach = CatalogReach {
                    folders: session
                        .drawing_folder()
                        .filter(|_| self.files)
                        .into_iter()
                        .collect(),
                    may_choose: false,
                };
                let reached = session.reach_of_catalog(Some(reach));
                let served = running.bridge.serve_some(session, 1);
                session.reach_of_catalog(reached);
                if served == 0 || running.bridge.pending() == 0 {
                    break;
                }
            }
            session.allow_export_storage(exports);
            session.allow_keeping_details(before);
            running.models.answer(session);
        }
    }

    fn start(&mut self, session: &Session, ctx: &egui::Context) {
        let ctx = ctx.clone();
        let wake: Wake = Arc::new(move || ctx.request_repaint());
        let bridge = Bridge::new(BridgeConfig {
            wake: Some(wake.clone()),
            ..BridgeConfig::default()
        });
        let (photographer, models) = pictures(Some(wake), self.is_plain);
        let mut config = config(session, photographer, &[]);
        config.follow_drawing = self.files;
        match McpServer::start_http(bridge.client(), config, HttpOptions::default()) {
            Ok(server) => {
                self.trouble = None;
                self.running = Some(Running {
                    server,
                    bridge,
                    models,
                });
            }
            Err(error) => self.trouble = Some(error.to_string()),
        }
    }

    /// Whether agents may work in this window now.
    pub fn is_on(&self) -> bool {
        self.running.is_some()
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    pub fn show(
        &mut self,
        ctx: &egui::Context,
        session: &Session,
        theme: &frato_ui::theme::Theme,
        language: Language,
    ) {
        if !self.open {
            return;
        }
        let say = |en, de| Text::new(en, de).get(language);
        let title = COMMAND.label.get(language);
        self.open = dialog(ctx, "frato agents", title, theme, language, |ui| {
            let line = |ui: &mut egui::Ui, text: &str| {
                let text = egui::RichText::new(text).color(theme.ink);
                ui.add(egui::Label::new(text).wrap());
            };
            line(
                ui,
                say(
                    "An AI agent on this computer can draw, change and list here. You see every step and can undo it.",
                    "Ein KI-Agent auf diesem Rechner kann hier zeichnen, ändern und auswerten. Jeder Schritt ist zu sehen und lässt sich zurücknehmen.",
                ),
            );
            ui.add_space(8.0);
            let mut on = self.running.is_some();
            let may_work = say("Agents may work here", "Agenten dürfen hier arbeiten");
            let mut change = tick(ui, theme, may_work, &mut on, true).changed();
            let has_folder = self.files || session.document().path.is_some();
            let files = say(
                "Agents may read and write files in the drawing's folder",
                "Agenten dürfen Dateien im Ordner der Zeichnung lesen und schreiben",
            );
            let answer = tick(ui, theme, files, &mut self.files, has_folder);
            change |= answer.changed();
            if self.files
                && let Some(path) = session.drawing_folder()
            {
                ui.label(path.display().to_string());
            }
            if !has_folder {
                answer.on_hover_text(say(
                    "Save the drawing first.",
                    "Dafür muss die Zeichnung gespeichert sein.",
                ));
            }
            if change {
                // The rules of a server are fixed, so a change starts a new one.
                self.running = None;
                if on {
                    self.start(session, ctx);
                }
            }
            if let Some(info) = self.running.as_ref().and_then(|run| run.server.http_info()) {
                ui.add_space(8.0);
                line(
                    ui,
                    &format!("{} {}", say("Address:", "Adresse:"), info.url()),
                );
                let copy = say(
                    "Copy command for Claude Code",
                    "Befehl für Claude Code kopieren",
                );
                if ui.button(copy).clicked() {
                    ctx.copy_text(claude_code(info));
                }
                line(
                    ui,
                    say(
                        "The command contains the key to this drawing. It is valid until agents are switched off or the program ends.",
                        "Der Befehl enthält den Schlüssel zu dieser Zeichnung. Er gilt, bis die Agenten abgeschaltet werden oder das Programm endet.",
                    ),
                );
            }
            if let Some(trouble) = &self.trouble {
                ui.colored_label(theme.error, trouble);
            }
        });
    }
}

fn claude_code(info: &HttpInfo) -> String {
    format!(
        "claude mcp add --transport http fratocad {} --header \"Authorization: Bearer {}\"",
        info.url(),
        info.token
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use frato_command::CommandError;
    use serde_json::json;

    #[test]
    fn without_a_window_what_the_user_keeps_can_be_used_and_the_lists_not_changed() {
        let folder = tempfile::tempdir().expect("a folder");
        let list = json!({"name_de": "Lader", "columns": [{"field": "count"}]});
        let row = json!({"name": "Eibe", "density": 700.0});
        let shelf = folder.path().join("shelf");
        let file = json!({"own_lists": [list], "materials": [row], "catalogue": shelf}).to_string();
        std::fs::write(folder.path().join("settings.json"), &file).expect("written");
        let mut session = session(&Profile::in_folder(folder.path(), true));
        let shown = session
            .list("own:Lader", None)
            .map(|list| list.columns.len());
        assert_eq!(shown, Ok(1));
        assert!(session.materials().iter().any(|row| row.name == "Eibe"));
        assert_eq!(session.catalog_folder(), Some(shelf.as_path()));
        for (id, params) in [
            ("list.layout", json!({"name": "Lader", "columns": "name"})),
            ("list.layout_delete", json!({"name": "Lader"})),
            ("material.delete", json!({"name": "Eibe", "kept": true})),
        ] {
            let refused = session.execute(id, &params).map(|_| ());
            assert!(matches!(refused, Err(CommandError::Refused(_))), "{id}");
        }
    }

    /// The tenons of the settings count, and of the materials only one that somebody has chosen. The tools name no
    /// number where the settings decide.
    #[test]
    fn without_a_window_the_settings_of_the_workshop_count() -> Result<(), CommandError> {
        let folder = tempfile::tempdir().expect("a folder");
        for (materials, material) in [
            (json!({}), ""),
            (json!({"timber": "C24"}), ""),
            (json!({"timber": "GL24h"}), "GL24h"),
        ] {
            let file = json!({"new_materials": materials, "new_tenons": {"length": 60.0}});
            std::fs::write(folder.path().join("settings.json"), file.to_string()).expect("written");
            let mut session = session(&Profile::in_folder(folder.path(), true));
            for (start, end) in [
                ([0, 0, 0], [0, 2000, 0]),
                ([-140, 1000, 140], [-140, 1000, 1140]),
            ] {
                let beam = json!({"start": start, "end": end, "width": 140, "height": 140});
                session.execute("beam.create", &beam)?;
            }
            session.execute("joint.tenon", &json!({"guest": 2, "host": 1}))?;
            assert!(
                session
                    .elements()
                    .iter()
                    .all(|own| own.material == material)
            );
            assert_eq!(session.joints()[0].params["length"], json!(60.0));

            let config = config(&session, pictures(None, false).0, &[]);
            let catalog = frato_mcp::Catalog::with_settings(&config.specs, &config.of_settings);
            let tool = |name: &str| {
                let tool = catalog.tools().iter().find(|tool| tool.name == name);
                tool.expect("a tool").input_schema["properties"].clone()
            };
            let (brace, tenon) = (tool("joint__brace"), tool("joint__tenon"));
            for name in ["leg", "width", "height", "thickness", "play"] {
                assert_eq!(brace[name].get("default"), None, "{name}");
                let told = brace[name]["description"].as_str().unwrap_or_default();
                assert!(told.contains("settings"), "{told}");
            }
            assert_eq!(tenon["thickness"].get("default"), None);
            // Some have no number of the program either.
            for (command, name) in [
                ("railing__create", "rail_height"),
                ("railing__create", "baluster_gap"),
                ("fastener__create", "diameter"),
                ("fastener__crossings", "diameter"),
                ("stair__create", "width"),
                ("panel__create", "thickness"),
            ] {
                let told = &tool(command)[name]["description"];
                let told = told.as_str().unwrap_or_default();
                assert!(told.contains("the settings of the user count"), "{told}");
            }
            assert_eq!(tenon["offset_y"]["default"], json!(0.0));
        }
        Ok(())
    }

    #[test]
    fn a_picture_waits_for_the_solids_of_the_command_before_it() -> Result<(), CommandError> {
        let mut session = Session::new(Arc::new(frato_session::KernelGeometry));
        let (photographer, mut models) = pictures(None, false);
        session.execute(
            "beam.create",
            &json!({"start": [0, 0, 0], "end": [1000, 0, 0], "width": 60, "height": 160}),
        )?;
        let (answer, scene) = sync_channel(1);
        assert!(photographer.requests.send(answer).is_ok());
        models.answer(&mut session);
        assert!(session.busy() && scene.try_recv().is_err());
        session.wait_idle();
        models.answer(&mut session);
        let length = scene.try_recv().ok().and_then(|scene| scene.bounds());
        assert_eq!(length.map(|bounds| bounds.size().x.round()), Some(1000.0));

        // The staples of a sheet on it are in the picture too.
        let sheet = json!({"origin": [0, 0, 160], "length": 1000, "width": 200, "thickness": 15});
        session.execute("panel.create", &sheet)?;
        let staples = json!({"elements": [2], "kind": "staple"});
        session.execute("sheathing.fasten", &staples)?;
        session.execute("view.sheathing", &json!({"show": "on"}))?;
        session.wait_idle();
        let (answer, scene) = sync_channel(1);
        assert!(photographer.requests.send(answer).is_ok());
        models.answer(&mut session);
        assert_eq!(scene.try_recv().map(|scene| scene.aids().count()), Ok(1));
        Ok(())
    }
}
