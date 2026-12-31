//! One frame of the application: the session answers the window's commands, its scene goes into the
//! 3D view, and clicks in the view go to the running command or change the selection.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use eframe::wgpu::DeviceType;
use frato_command::{CommandError, CommandHost, CuttingChoice, Language, Message, Text};
use frato_geom::{Aabb, DVec2, DVec3};
use frato_session::{KernelGeometry, Logo, Session, UsualRoofs, UsualValues};
use frato_ui::theme::Theme;
use frato_ui::{
    ActivePoint, Activity, Axis, Choose, Hold, LookAt, Marks, NativeDialogs, Pick, Progress,
    RecoveryAnswer, Running, Step, Ui, Wanted,
};
use frato_viewport::{
    AidId, Button, ItemId, LockDirection, MouseScheme, PartAxes, PickReport, ResolvedPoint, Scene,
    SelectMode, Shading, SnapKind, Target, TargetClick, ViewportEvent, ViewportState, WorkPlane,
};
use serde_json::{Value, json};

use crate::angles::{self, Angles};
use crate::arrivals::Arrivals;
use crate::clipboard::{self, SystemClipboard};
use crate::crash::{self, Note};
use crate::file_type::{self, FileType};
use crate::graphics::{self, Interface};
use crate::hanging::{Drawn, Hanging, Turned};
use crate::installer::Approved;
use crate::kept::{self, Kept};
use crate::look::{self, Pace};
use crate::manual;
use crate::measure::{How, Measure, Place};
use crate::options::Options;
use crate::picture::Script;
use crate::preferences::{self, Done};
use crate::recovery::{self, Recovery};
use crate::settings::{self, Profile, Saved, Stored};
use crate::signs::{self, Signs};
use crate::studio::Portraits;
use crate::trial::{self, Trial};
use crate::turn_axis::TurnAxis;
use crate::updates::{self, Updates};
use crate::{
    agents, axes, can, looks, measure, scene, section, section_at, snaps, truss, usual, views,
};

/// How long a change of the settings waits before it is written, so that dragging the window's
/// edge does not write the file all the time.
const SETTLE: Duration = Duration::from_secs(1);
/// Work on the solids that takes longer than this says in the status line how far it is.
const LONG_WORK: Duration = Duration::from_millis(500);

const ZOOM_BOX: &str = "view.zoom";

pub struct App {
    session: Session,
    /// The logo as it lies in the profile.
    logo: Option<Arc<Logo>>,
    window: Ui,
    viewport: ViewportState,
    scene: Scene,
    /// The session's scene that `scene` shows.
    shown: Option<u64>,
    /// And its content, see [`frato_session::Scene::content`].
    content: Option<u64>,
    /// Revision and content last shown to the window.
    told: Option<(u64, u64)>,
    /// The language in which it was told what the settings say.
    told_in: Language,
    /// The window has opened another drawing since.
    opened: bool,
    /// The session's drawing that `scene` shows.
    drawing: u64,
    /// What the window points to, as `scene` shows it.
    marks: Marks,
    /// How the model is shown, as the window was told for saving it.
    kept: Option<Kept>,
    /// The parts of a drawing are still coming in, and the view grows with them.
    arriving: bool,
    /// Parts of a drawing that was opened are still on their way: their colours are no news.
    loading: bool,
    /// Since when solids are being worked out.
    working_since: Option<Instant>,
    /// The view was turned to look down on a plan.
    on_plan: bool,
    arrivals: Arrivals,
    /// The settings as they are now, and as they are on disk.
    stored: Stored,
    on_disk: Stored,
    /// Settings that could not be written. The next try is when there are others, or at the end.
    unwritten: Option<Stored>,
    /// Since when they differ.
    unsaved_since: Option<Instant>,
    /// Where the user's files are. A picture is taken with given settings, which must not become
    /// the user's own.
    profile: Profile,
    recovery: Option<Recovery>,
    script: Script,
    /// The size the window gets once it is known how large it may be.
    wanted_size: Option<(egui::Vec2, bool)>,
    /// Whether the window was told how large it may be.
    has_limit: bool,
    agents: agents::Access,
    measure: Measure,
    angles: Angles,
    turn_axis: TurnAxis,
    /// Where the pointer is in the view, and how large that is.
    pointer: Option<(DVec2, DVec2)>,
    looks: looks::Looks,
    /// The elements that the last points of measuring lie on.
    measured: Vec<ItemId>,
    signs: Signs,
    /// What hangs at the cursor.
    hanging: Hanging,
    /// The timber that is being drawn.
    drawn: Drawn,
    turned: Turned,
    clipboard: SystemClipboard,
    /// The pictures of the catalogue that are being made.
    portraits: Portraits,
    /// The attempt with the patterns of the materials, once the first picture is due.
    trial: Option<Trial>,
    device: Option<trial::Card>,
    restart: Option<crate::restart::Restart>,
    handoff: Option<crate::restart::Handoff>,
    /// Whether the last picture of the window showed the model.
    is_drawn: bool,
    /// The command that set the work plane last.
    plane_from: &'static str,
    /// Watches whether the picture is too slow, as long as nobody has chosen how it looks.
    pace: Option<Pace>,
    /// Graphics card, driver and interface, in one line.
    card: String,
    /// The entry for `.frato` files in Windows; None in a run that is only a trial.
    file_type: Option<FileType>,
    /// Who opened these files when it was looked at last.
    files: Option<file_type::State>,
    /// The licences of the libraries, if they lie beside the program.
    licences: Option<PathBuf>,
    updates: Updates,
    /// Started once this window has closed.
    installer: Option<Approved>,
}

impl App {
    pub fn new(
        context: &eframe::CreationContext<'_>,
        options: Options,
        profile: Profile,
        stored: Stored,
        handoff: Option<crate::restart::Handoff>,
    ) -> Self {
        let clipboard = SystemClipboard::of(&options);
        let mut own = stored.window.clone();
        if let Some(light) = options.light {
            own.shade = if light {
                frato_ui::theme::Shade::Light
            } else {
                frato_ui::theme::Shade::Dark
            };
        }
        // The same script gives the same picture on every computer.
        own.keeps_shade |= options.light.is_some() || options.picture.is_some();
        if let Some(english) = options.english {
            own.language = if english {
                Language::English
            } else {
                Language::German
            };
        }
        let mut window = Ui::new(own, Box::new(NativeDialogs::for_window(context)));
        window.set_documents(options.documents());
        let own = [
            look::COMMAND,
            axes::COLOURS,
            axes::OF_PART,
            measure::COMMAND,
            snaps::MOUSE,
            agents::COMMAND,
        ];
        let own = views::COMMANDS.into_iter().chain(own);
        for spec in own.chain(snaps::COMMANDS) {
            window.add_command(spec);
        }
        for spec in crate::walk::COMMANDS {
            window.add_command(spec);
        }
        window.take_over(angles::COMMAND);
        for spec in [
            views::TURN,
            views::PLANE_POINTS,
            section_at::AXIS,
            section_at::SLAB,
            looks::BEFORE,
            looks::AFTER,
            looks::NEAR,
            preferences::SIDES,
            preferences::ALONG,
            preferences::JOISTS,
            manual::COMMAND,
            truss::COMMAND,
            graphics::COMMAND,
            preferences::ABOUT,
            file_type::COMMAND,
            crate::cutaway::COMMAND,
        ] {
            window.add_command(spec);
        }
        for spec in (preferences::COMMANDS.into_iter())
            .chain(usual::COMMANDS)
            .chain(updates::COMMANDS)
        {
            window.add_command(spec);
        }
        let mut viewport = ViewportState::default();
        viewport.keys = false;
        // A picture shows where the view ends, not the way there.
        viewport.transition = if options.picture.is_some() { 0.0 } else { 0.25 };
        viewport.request_fit();
        viewport.mouse_scheme = snaps::mouse(&stored.mouse);
        viewport.display = stored.display;
        viewport.sides_parallel = stored.sides_parallel;
        let mut session = Session::new(Arc::new(KernelGeometry));
        session.set_template(stored.template.clone());
        session.set_detail_folder(profile.detail_folder().map(Path::to_path_buf));
        session.set_symbol_folder(profile.symbol_folder());
        session.allow_keeping_details(profile.may_write());
        crate::export_permissions::install(&mut session, &profile, true);
        stored.give_to(&profile, &mut session);
        tell_plans(&session, &mut window);
        if let Some(said) = session.symbols_missing() {
            window.remark(said);
        }
        let logo = session.sheet_logo().cloned();
        let interval = options
            .recovery_seconds
            .map_or(recovery::INTERVAL, Duration::from_secs);
        let gpu = context.wgpu_render_state.as_ref();
        let card = gpu.map(|gpu| graphics::describe(&gpu.adapter.get_info()));
        if let Some(card) = &card {
            crash::know_card(card.clone());
        }
        let card = card.unwrap_or_default();
        let run = Note::of_this_run(card.clone());
        let recovery = profile
            .recovery_folder()
            .and_then(|folder| Recovery::start(folder, interval, &run));
        if let Some(folder) = profile.note_folder().filter(|_| profile.may_write()) {
            for run in recovery.iter().flat_map(Recovery::ended) {
                crash::add_silent(folder, run);
            }
            if let Some(notice) = crash::offer(folder) {
                window.show_notice(notice);
            }
        }
        let restart = crate::restart::Restart::for_window(&options);
        let mut stored = stored;
        stored.window = window.settings().clone();
        // The same script gives the same picture on every computer.
        let pace = (options.picture.is_none() && stored.look.is_none()).then(Pace::default);
        let is_software =
            gpu.is_some_and(|gpu| gpu.adapter.get_info().device_type == DeviceType::Cpu);
        let file_type = options.file_type();
        let files = file_type.as_ref().map(FileType::state);
        if files == Some(file_type::State::Nobody) && !stored.asked_file_type {
            stored.asked_file_type = true;
            let id = file_type::COMMAND.id;
            window.ask(
                file_type::question(),
                file_type::YES,
                id,
                file_type::entering(),
            );
        }
        if options.has_person() && !stored.knows_purpose {
            window.ask(
                preferences::purpose(),
                preferences::GOT_IT,
                preferences::UNDERSTOOD,
                json!({}),
            );
        }
        let told_in = window.settings().language;
        let updates = Updates::new(&options);
        let mut app = Self {
            session,
            logo,
            on_disk: stored.clone(),
            stored,
            unwritten: None,
            unsaved_since: None,
            profile,
            recovery,
            handoff,
            window,
            viewport,
            scene: Scene::new(),
            shown: None,
            content: None,
            told: None,
            told_in,
            opened: false,
            drawing: 0,
            marks: Marks::default(),
            kept: None,
            arriving: false,
            loading: false,
            working_since: None,
            on_plan: false,
            arrivals: Arrivals::default(),
            script: Script::new(&options.typed, options.picture),
            wanted_size: None,
            has_limit: false,
            agents: agents::Access::default(),
            measure: Measure::Off,
            angles: Angles::default(),
            turn_axis: TurnAxis::default(),
            pointer: None,
            looks: looks::Looks::default(),
            measured: Vec::new(),
            signs: Signs::default(),
            hanging: Hanging::default(),
            drawn: Drawn::default(),
            turned: Turned::default(),
            clipboard,
            portraits: Portraits::default(),
            trial: None,
            restart,
            device: gpu.map(|gpu| trial::Card::watch(&gpu.device, &context.egui_ctx)),
            is_drawn: false,
            plane_from: "view.plane_face",
            pace,
            card,
            file_type,
            files,
            licences: manual::licences(),
            updates,
            installer: None,
        };
        if app.handoff.is_none() {
            app.offer_copies();
        }
        app.show_look(app.stored.look.unwrap_or_default());
        app.offer_axes();
        if is_software {
            app.simplify();
        }
        if options.demo
            && let Err(error) = truss::build(&mut app.session)
        {
            app.window.error(reason(error));
        }
        if std::mem::take(&mut app.stored.has_old_keys) {
            app.window.remark(preferences::about_new_keys());
        }
        for note in std::mem::take(&mut app.stored.usual_notes) {
            app.window.remark(note);
        }
        if let Err(error) = scene::lay_plan(
            &mut app.session,
            options.plan.as_deref(),
            options.plan_height,
        ) {
            app.window.error(reason(error));
        }
        if let Some(file) = options.file {
            // A relative name would mean another place the next time.
            let file = std::path::absolute(&file).unwrap_or(file);
            // By way of the window, which shows the remarks about the file.
            app.window.open_path(&mut app.session, file);
        }
        if !options.select.is_empty() {
            app.select(&options.select, "replace");
        }
        app
    }

    /// Says something about how the program was started.
    pub fn say(&mut self, remark: Option<Message>) {
        if let Some(remark) = remark {
            self.window.remark(remark);
        }
    }

    /// Runs a command that did not come from the window; the window shows what went wrong.
    fn execute(&mut self, id: &str, params: &serde_json::Value) {
        if let Err(error) = self.session.execute(id, params) {
            self.window.error(reason(error));
        }
    }

    /// The command for the colours of the axes offers those of now.
    fn offer_axes(&mut self) {
        for (param, value) in self.stored.axes.offers() {
            self.window.set_usual(axes::COLOURS.id, param, Some(value));
        }
    }

    /// Draws like that from now on, and offers it the next time the command asks.
    fn show_look(&mut self, look: Shading) {
        self.viewport.shading = look;
        for (param, value) in look::offers(look) {
            self.window.set_usual(look::COMMAND.id, param, Some(value));
        }
    }

    /// The size the window should have. It opened with one that every graphics device can draw. `is_held` keeps it
    /// on the screen: the command line below must not be out of sight.
    pub fn wants_size(&mut self, size: [f32; 2], is_held: bool) {
        self.wanted_size = Some((size.into(), is_held));
    }

    /// Holds the window at what the graphics device can draw, however it is dragged: more would end the program.
    fn keep_to_limit(&mut self, ctx: &egui::Context, frame: &eframe::Frame) {
        let Some(gpu) = frame.wgpu_render_state() else {
            return;
        };
        let limit = gpu.device.limits().max_texture_dimension_2d;
        let most = egui::Vec2::splat(crate::options::most_side(limit, ctx.pixels_per_point()));
        if !std::mem::replace(&mut self.has_limit, true) {
            // It becomes a number of pixels, which holds on every screen.
            ctx.send_viewport_cmd(egui::ViewportCommand::MaxInnerSize(most));
        }
        // One that fills the screen gets it when it no longer does.
        let info = ctx.input(|input| input.viewport().clone());
        let is_free = info.maximized != Some(true);
        let Some((wanted, is_held)) = self.wanted_size.take_if(|_| is_free) else {
            return;
        };
        let is_larger = egui::Vec2::from(crate::options::first_size(wanted.into())) != wanted;
        let wanted = wanted.min(most);
        let scale = ctx.pixels_per_point();
        let fitted = info.outer_rect.zip(info.inner_rect).filter(|_| is_held);
        let fitted = fitted.and_then(|(outer, inner)| {
            let size = if is_larger { wanted } else { inner.size() };
            let work = crate::options::work_area(outer * scale)? / scale;
            let outer = egui::Rect::from_min_size(outer.min, outer.size() - inner.size() + size);
            crate::options::on_screen(outer, size, work)
        });
        if let Some((place, size)) = fitted {
            ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(size));
            ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(place));
        } else if is_larger {
            ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(wanted));
        }
    }

    /// Begins the attempt with the patterns before the first picture, and ends it when enough of them have come.
    fn try_patterns(&mut self, ctx: &egui::Context, gpu: &eframe::egui_wgpu::RenderState) {
        let is_drawn = std::mem::take(&mut self.is_drawn);
        let trial = match &mut self.trial {
            Some(trial) => trial,
            none => {
                let folder = self.profile.trial_folder();
                let (trial, said) = Trial::begin(folder, &gpu.adapter.get_info());
                self.viewport.patterns = !trial.is_plain();
                self.portraits.is_plain = trial.is_plain();
                self.agents.is_plain = trial.is_plain();
                if let Some(said) = said {
                    self.window.remark(said);
                }
                none.insert(trial)
            }
        };
        if let Some(device) = &self.device {
            trial.go_on(is_drawn, device);
        }
        if trial.is_running() {
            ctx.request_repaint();
        }
    }

    /// Takes the simple picture, unless somebody has chosen, and says so.
    fn simplify(&mut self) {
        if self.pace.take().is_some() {
            let look = look::simple(self.viewport.shading);
            self.stored.look = Some(look);
            self.show_look(look);
            self.window.remark(look::simplified());
        }
    }

    /// What clicks in the view are for besides choosing, as the command bar shows it.
    fn activity(&self) -> Option<Activity> {
        if !self.viewport.asks_zoom_box() {
            let language = self.window.settings().language;
            let angle = self.angles.activity(language);
            return angle.or_else(|| self.measure.activity(language));
        }
        Some(Activity {
            command: ZOOM_BOX,
            steps: vec![Step {
                label: Text::new("Box", "Rahmen"),
                value: Message::new("", ""),
                progress: Progress::Now,
                copies: None,
            }],
            choices: Vec::new(),
            hint: Message::new(
                "Draw a box with the left button",
                "Mit der linken Taste einen Rahmen ziehen",
            ),
            takes_points: false,
            goes_back: false,
            from: None,
        })
    }

    /// Gives the pointer the can once the command line says so, and takes it away with all its foam.
    fn hold_can(&mut self, ctx: &egui::Context) {
        let has_can = self.viewport.can().is_some();
        // The window has ended it already if a question or a dialog lies over it, and Esc is for that.
        if has_can && self.window.foams() {
            let esc = |input: &mut egui::InputState| {
                input.consume_key(egui::Modifiers::NONE, egui::Key::Escape)
            };
            let is_busy = self.measures() || self.viewport.asks_zoom_box() || self.agents.is_open();
            if is_busy || ctx.input_mut(esc) {
                self.window.end_foam();
            }
        }
        match (has_can, self.window.foams()) {
            (false, true) => {
                self.end_measuring();
                self.viewport.take_can();
            }
            (true, false) => {
                self.window.end_foam();
                self.viewport.put_can_away();
                ctx.request_repaint();
            }
            _ => {}
        }
        if has_can != self.viewport.can().is_some()
            && let Some(pace) = &mut self.pace
        {
            pace.forget();
        }
        if let Some(can) = self.viewport.can() {
            self.window.set_foam_hint(can::hint(can));
        }
    }

    fn measures(&self) -> bool {
        self.measure.is_on() || self.angles.is_on()
    }

    /// Measures distances or angles from now on, or ends what is on already.
    fn begin_measuring(&mut self, is_angle: bool) {
        let is_on = if is_angle {
            self.angles.is_on()
        } else {
            self.measure.is_on()
        };
        self.end_measuring();
        if !is_on && is_angle {
            self.angles.begin();
        } else if !is_on {
            self.measure.begin();
            self.measured.clear();
        }
    }

    /// What a click at the pointer means for measuring distances.
    fn place(&self) -> Option<Place> {
        let found = self.pointed()?;
        let view = (&self.viewport, &self.scene);
        Some(Place::clicked(&found, view, self.pointer?))
    }

    fn end_measuring(&mut self) {
        if let Some(result) = self.measure.end().or_else(|| self.angles.end()) {
            self.window.set_last(result);
        }
    }

    fn select(&mut self, ids: &[ItemId], mode: &str) {
        if !ids.is_empty() {
            self.execute("edit.select", &json!({"elements": ids, "mode": mode}));
        } else if mode == "replace" && !self.session.selection().is_empty() {
            self.execute("edit.select", &json!({"mode": "none"}));
        }
    }

    fn handle(&mut self, event: ViewportEvent) {
        if self.measures()
            && matches!(
                event,
                ViewportEvent::Clicked { .. } | ViewportEvent::ClickedEmpty { .. }
            )
        {
            if self.angles.is_on() {
                self.angles.click(&mut self.session, &self.viewport.camera);
            } else if self.is_unfinished() {
                self.window.set_last(unfinished());
            } else if let Some(found) = self.pointed() {
                let place = self.place().unwrap_or(Place::Open(found.point));
                self.measure.take(place, &mut self.session);
                let met = match event {
                    ViewportEvent::Clicked { report, .. } => Some(report.item),
                    _ => None,
                };
                // Two points of the last pair, and the first one of the next.
                let last = self.measured.len().saturating_sub(2);
                self.measured.drain(..last);
                self.measured
                    .extend(found.snap.and_then(|snap| snap.item).or(met));
            }
            return;
        }
        match event {
            ViewportEvent::Clicked {
                report,
                mode,
                modifiers,
            } => {
                let chooses = matches!(self.window.wanted(), Wanted::Element | Wanted::Elements);
                let is_taken = mode == SelectMode::Replace && self.offer(Some(&report));
                if is_taken && !chooses {
                    return;
                }
                // Whoever chooses for a command clicks at a corner of the part as well.
                self.window.set_active_point(self.viewport.active_point());
                self.window.set_clicked(Some(report.item));
                if is_taken {
                    return;
                }
                let selected = || {
                    let item = self.scene.get(report.item);
                    item.is_some_and(|item| item.selected)
                };
                let mode = match mode {
                    SelectMode::Replace if modifiers.command && selected() => "remove",
                    SelectMode::Replace if modifiers.command => "add",
                    SelectMode::Replace => "replace",
                    SelectMode::Add => "add",
                    SelectMode::Remove => "remove",
                };
                self.select(&[report.item], mode);
                if mode == "replace" {
                    self.aim_timber_opening(Some((report.item, report.point)));
                }
            }
            ViewportEvent::ClickedEmpty { mode, modifiers } => {
                if mode == SelectMode::Replace && !self.offer(None) && !modifiers.command {
                    self.window.set_active_point(None);
                    self.window.choose_nothing();
                    self.select(&[], "replace");
                    self.aim_timber_opening(None);
                }
            }
            ViewportEvent::Lasso {
                items, aids, mode, ..
            } => {
                if self.window.wanted() == Wanted::Elements {
                    let chosen = self.chosen();
                    for item in items.iter().filter(|item| !chosen.contains(item)) {
                        self.window.pick(&mut self.session, Pick::Element(*item));
                    }
                    return;
                }
                // Timbers win: whoever wants the aids alone draws the lasso round them alone.
                if items.is_empty() && !aids.is_empty() {
                    self.choose_aids(&aids, mode);
                    return;
                }
                let mode = match mode {
                    SelectMode::Replace => "replace",
                    SelectMode::Add => "add",
                    SelectMode::Remove => "remove",
                };
                self.select(&items, mode);
            }
            ViewportEvent::Hovered(_) | ViewportEvent::Snap(_) | ViewportEvent::Point(_) => {}
        }
    }

    fn aim_timber_opening(&mut self, timber: Option<(u64, DVec3)>) {
        if self.window.running().is_some() {
            return;
        }
        let Some((at, size)) = self.pointer else {
            return;
        };
        let ray = self.scene.ray(&self.viewport.camera, at, size);
        self.window.aim_timber_opening(
            &self.session,
            (ray.origin, ray.dir),
            self.scene.pick_span(&ray),
            timber,
        );
    }

    /// A click on something that is no element.
    fn handle_target(&mut self, click: TargetClick) {
        let replaces = click.mode == SelectMode::Replace;
        match click.hit.target {
            Target::Part(id) => {
                let Some(joint) = self.scene.part(id).map(|part| part.owner) else {
                    return;
                };
                let first = || {
                    let joints = self.session.joints().into_iter();
                    let mut own = joints.filter(|view| view.id == joint);
                    own.find_map(|view| view.elements.first().copied())
                };
                let pick = match self.window.wanted() {
                    Wanted::Joint => Some(Pick::Joint(joint)),
                    Wanted::Element | Wanted::Elements => first().map(Pick::Element),
                    _ => None,
                };
                let taken =
                    replaces && pick.is_some_and(|pick| self.window.pick(&mut self.session, pick));
                if !taken && click.mode != SelectMode::Remove {
                    self.window.show_joint(&mut self.session, joint);
                }
            }
            Target::Aid(id) => {
                let drawn = self.session.scene();
                if let Some(roof) = scene::construction_of(&drawn, id) {
                    // The signs on a window stand before its casement, so a click on them means its parts.
                    let is_asked =
                        matches!(self.window.wanted(), Wanted::Element | Wanted::Elements);
                    let own = self.session.constructions().into_iter();
                    let mut own = own.filter(|own| own.id == roof && own.kind == "windows");
                    let part = own.next().and_then(|own| own.elements.first().copied());
                    let pick = part.filter(|_| is_asked).map(Pick::Element);
                    let pick = pick.unwrap_or(Pick::Construction(roof));
                    let is_taken = replaces && self.window.pick(&mut self.session, pick);
                    if !is_taken && click.mode != SelectMode::Remove {
                        self.window.show_construction(&mut self.session, roof);
                    }
                    return;
                }
                if let Some(aid) = scene::aid_of(&drawn, id) {
                    self.click_aid(aid, &click);
                }
            }
            Target::Dimension(id) => self.click_aid(id, &click),
            Target::Marker(number) => {
                if let Ok(number) = usize::try_from(number) {
                    self.window.choose_finding(&mut self.session, number);
                }
            }
            Target::Item(_) => {}
        }
    }

    /// Gives an aid to the running command, or chooses it.
    fn click_aid(&mut self, aid: u64, click: &TargetClick) {
        let replaces = click.mode == SelectMode::Replace;
        if replaces && self.window.pick(&mut self.session, Pick::Aid(aid)) {
            return;
        }
        let mode = match click.mode {
            SelectMode::Replace if click.modifiers.command => Choose::Add,
            SelectMode::Replace => Choose::Only,
            SelectMode::Add => Choose::Add,
            SelectMode::Remove => Choose::Remove,
        };
        self.window.choose_aids(&mut self.session, &[aid], mode);
    }

    /// Moves the view to what somebody chose in a list.
    fn look_at(&mut self, what: &LookAt, viewport: egui::Rect) {
        let boxes: Vec<Aabb> = match what.place {
            Some((place, around)) => {
                let half = DVec3::splat(around.max(1.0));
                Aabb::around([place - half, place + half])
                    .into_iter()
                    .collect()
            }
            None => {
                let entries = what.elements.iter().filter_map(|id| self.scene.entry(*id));
                entries
                    .filter_map(|entry| entry.world_bounds().copied())
                    .collect()
            }
        };
        let corners: Vec<DVec3> = boxes.iter().flat_map(corners).collect();
        if !corners.is_empty() {
            let mut camera = self.viewport.camera;
            let size = DVec2::new(viewport.width().into(), viewport.height().into());
            camera.fit(&corners, size);
            self.viewport.go(camera);
        }
    }

    fn choose_aids(&mut self, ids: &[AidId], mode: SelectMode) {
        let drawn = self.session.scene();
        let aids = ids.iter().filter_map(|id| scene::aid_of(&drawn, *id));
        let aids: Vec<u64> = aids.collect();
        let mode = match mode {
            SelectMode::Replace => Choose::Only,
            SelectMode::Add => Choose::Add,
            SelectMode::Remove => Choose::Remove,
        };
        self.window.choose_aids(&mut self.session, &aids, mode);
    }

    /// What the pointer says of a place. A part that is not finished says none.
    fn pointed(&self) -> Option<ResolvedPoint> {
        let found = self.viewport.resolved_point().copied();
        found.filter(|found| !found.unfinished)
    }

    /// Whether the pointer is on a part that is not finished, where a point would be one of that part.
    fn is_unfinished(&self) -> bool {
        self.viewport
            .resolved_point()
            .is_some_and(|found| found.unfinished)
    }

    /// Offers a click to the running command. True if it took it.
    fn offer(&mut self, report: Option<&PickReport>) -> bool {
        let pick = match self.window.wanted() {
            Wanted::Nothing | Wanted::Aid => None,
            Wanted::Face if report.is_some_and(|report| report.unfinished) => {
                self.window.set_last(unfinished());
                return true;
            }
            Wanted::Face => {
                let face = report
                    .and_then(|report| WorkPlane::from_face(&self.scene, report.item, report.face));
                let Some(face) = face else {
                    // Beside the model or on a round face. What is chosen stays so.
                    return true;
                };
                Some(Pick::Face(face.origin, face.normal))
            }
            Wanted::Point if self.turn_axis.ends.is_some() => {
                // The next question is another one.
                self.turn_axis.ends.take().map(Pick::Edge)
            }
            Wanted::Point | Wanted::Direction => {
                let typed = self.window.running().as_ref().and_then(typed_target);
                if typed.is_none() && self.is_unfinished() {
                    self.window.set_last(unfinished());
                    return true;
                }
                let pointed = || self.pointed().map(|found| found.point);
                typed
                    .or_else(pointed)
                    .or_else(|| report.map(PickReport::active_point))
                    .map(Pick::Point)
            }
            Wanted::Element | Wanted::Elements => {
                report.map(|report| Pick::ElementAt(report.item, report.point))
            }
            Wanted::Joint => report.and_then(|report| self.joint_at(report).map(Pick::Joint)),
        };
        pick.is_some_and(|pick| self.window.pick(&mut self.session, pick))
    }

    /// The elements the running command has so far for what it asks now.
    fn chosen(&self) -> Vec<ItemId> {
        let running = self.window.running();
        let elements = running.and_then(|running| running.params.get(running.asked?).cloned());
        elements
            .and_then(|list| serde_json::from_value(list).ok())
            .unwrap_or_default()
    }

    /// The timbers that the running command is about: those it was told, else those that are chosen.
    fn turning(&self) -> Vec<ItemId> {
        let running = self.window.running();
        let told = running.and_then(|running| running.params.get("elements").cloned());
        told.and_then(|list| serde_json::from_value(list).ok())
            .unwrap_or_else(|| self.session.selection())
    }

    /// Of the clicked element's joints the one whose partner is nearest to the click.
    fn joint_at(&self, report: &PickReport) -> Option<u64> {
        let far = |id: &ItemId| {
            let bounds = self.scene.entry(*id).and_then(|entry| entry.world_bounds());
            bounds.map_or(f64::INFINITY, |bounds| distance(bounds, report.point))
        };
        let joints = self.session.joints().into_iter();
        joints
            .filter(|joint| joint.elements.contains(&report.item))
            .map(|joint| {
                let partners = joint.elements.iter().filter(|id| **id != report.item);
                (partners.map(far).fold(f64::INFINITY, f64::min), joint.id)
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, id)| id)
    }

    /// Takes over what a command about the settings came to.
    fn prefer(&mut self, done: Result<Done, Message>) {
        match done {
            Ok(Done::Template(path)) => {
                self.session.set_template(path.clone());
                self.stored.template = path;
            }
            Ok(Done::Keys(keys)) => self.window.set_keys(keys),
            Ok(Done::Understood) => {
                self.stored.knows_purpose = true;
                self.window.answered(&preferences::purpose());
            }
            Ok(Done::Written(path)) => self.window.remark(frato_ui::written_to(&path)),
            Ok(Done::Stock(stock)) => {
                let choice = CuttingChoice {
                    stock: stock.clone(),
                    ..CuttingChoice::default()
                };
                match self.session.check_cutting(&choice).into_iter().next() {
                    Some((_, reason)) => self.window.error(reason),
                    None => {
                        self.stored.stock = stock;
                        self.give_plans();
                    }
                }
            }
            Ok(Done::Lorries(text)) => {
                let wrong = text.as_deref().map(frato_session::check_vehicles);
                match wrong {
                    Some(Err(reason)) => self.window.error(reason),
                    _ => {
                        self.stored.lorries = text;
                        self.give_plans();
                    }
                }
            }
            Ok(Done::Folder) => {
                let folder = self.profile.folder().unwrap_or(Path::new(""));
                if self.profile.may_write() {
                    // Before the first change there is none.
                    let _ = std::fs::create_dir_all(folder);
                }
                if let Err(message) = manual::show(folder) {
                    self.window.error(message);
                }
            }
            Ok(Done::Licences) => {
                let file = self.licences.as_deref().unwrap_or(Path::new(""));
                if let Err(message) = manual::show(file) {
                    self.window.error(message);
                }
            }
            Ok(Done::UsualCatalog) => {
                let folder = self.profile.catalog_folder().map(Path::to_path_buf);
                self.session.set_catalog_folder(folder);
            }
            Err(message) => self.window.error(message),
        }
    }

    /// Takes over what new constructions are made of from now on.
    fn set_usual(&mut self, changed: Result<UsualValues, Message>) {
        let taken = changed.and_then(|mut all| {
            let group = &mut all.walls.details;
            if !group.is_empty() && *group != self.stored.usual.walls.details {
                *group = self.session.name_of_group(group).ok_or_else(|| {
                    Message::new(
                        format!("There is no group of details {group}."),
                        format!("Es gibt keine Detailgruppe {group}."),
                    )
                })?;
            }
            Ok(all)
        });
        match taken {
            Ok(all) => {
                usual::give(&all, &mut self.session);
                let known = self.stored.usual.doubts();
                for doubt in all.doubts() {
                    if !known.contains(&doubt) {
                        self.window.remark(doubt);
                    }
                }
                self.stored.usual = all;
                tell_plans(&self.session, &mut self.window);
            }
            Err(message) => self.window.error(message),
        }
    }

    /// The plans for bars and boards take from now on what the settings say.
    fn give_plans(&mut self) {
        self.stored.give_plans(&mut self.session);
        tell_plans(&self.session, &mut self.window);
        self.window.model_changed();
    }

    /// A settings write must not change the weight of an open drawing. Pick up the
    /// other windows' rows only at a drawing boundary, before building the scene.
    fn materials_for_drawing(&mut self) {
        if self.session.drawing() == self.drawing {
            return;
        }
        if let Some(rows) = self.session.take_committed_materials() {
            self.on_disk.materials = rows;
        }
        let local = self.session.profile_materials();
        if let Some((disk, rows)) =
            settings::materials_for_drawing(&self.profile, &self.on_disk.materials, local)
        {
            let changed = rows != local;
            self.session.materials_saved(&disk);
            self.on_disk.materials = disk;
            if changed {
                self.session.set_profile_materials(rows.clone());
                self.window.model_changed();
            }
            self.stored.materials = rows;
        }
    }

    /// Writes the settings once they have stayed the same for a moment and no button is down.
    fn save_settings(&mut self, ctx: &egui::Context) {
        // A catalogue Get already committed these rows. Do not write them again
        // over changes made in another window in the meantime.
        if let Some(rows) = self.session.take_committed_materials() {
            self.on_disk.materials = rows;
        }
        // What was kept for all drawings, or taken away again, is a setting like the others.
        if self.session.profile_materials() != self.stored.materials {
            self.stored.materials = self.session.profile_materials().to_vec();
        }
        if *self.session.sheet_profile() != self.stored.sheets {
            self.stored.sheets = self.session.sheet_profile().clone();
        }
        let logo = self.session.sheet_logo();
        if logo.map(Arc::as_ptr) != self.logo.as_ref().map(Arc::as_ptr) {
            self.logo = logo.cloned();
            settings::save_logo(&self.profile, logo.map(|logo| logo.png()));
        }
        let catalog = self.session.catalog_folder();
        let catalog = catalog.filter(|folder| Some(*folder) != self.profile.catalog_folder());
        if self.stored.catalog.as_deref() != catalog {
            self.stored.catalog = catalog.map(Path::to_path_buf);
        }
        if self.session.profile_layouts() != self.stored.lists {
            self.stored.lists = self.session.profile_layouts().to_vec();
        }
        let info = ctx.input(|input| input.viewport().clone());
        if info.minimized != Some(true) && info.fullscreen != Some(true) {
            let pair = |size: egui::Vec2| [size.x, size.y];
            let inner = info.inner_rect.map(|rect| pair(rect.size()));
            let outer = info.outer_rect.map(|rect| pair(rect.min.to_vec2()));
            let maximized = info.maximized == Some(true);
            self.stored.frame.observe(inner, outer, maximized);
        }
        if self.stored.window != *self.window.settings() {
            let before = std::mem::replace(&mut self.stored.window, self.window.settings().clone());
            let now = &self.stored.window;
            if (&before.lists, &before.windows, before.language)
                != (&now.lists, &now.windows, now.language)
            {
                self.give_plans();
            }
        }
        if !self.viewport.display.on_paper() {
            self.stored.display = self.viewport.display;
        }
        if self.stored == self.on_disk || self.unwritten.as_ref() == Some(&self.stored) {
            self.unsaved_since = None;
            return;
        }
        let since = *self.unsaved_since.get_or_insert_with(Instant::now);
        let settled = !ctx.input(|input| input.pointer.any_down());
        if since.elapsed() < SETTLE {
            ctx.request_repaint_after(SETTLE);
        } else if settled {
            self.flush_settings();
        }
    }

    fn flush_settings(&mut self) {
        if self.stored != self.on_disk {
            let saved = settings::save(&self.profile, &self.on_disk, &self.stored);
            if let Saved::Done(rows) = saved {
                self.on_disk = self.stored.clone();
                self.session.materials_saved(&rows);
            } else {
                self.unwritten = Some(self.stored.clone());
                if let Saved::Refused(why) = saved {
                    self.window.error(why);
                }
            }
        }
        self.unsaved_since = None;
    }

    fn offer_copies(&mut self) {
        if let Some(recovery) = &mut self.recovery {
            self.window
                .offer_recovery(recovery.found().iter().map(recovery::offer).collect());
        }
    }

    /// Looks for a newer version once a day, and tells of it while nothing else is being done.
    fn look_for_versions(&mut self, ctx: &egui::Context) {
        let (last, now) = (self.stored.looked_for_versions, crash::now());
        if self.stored.looks_for_versions
            && self.updates.is_time(last, now, ctx)
            && settings::claim_look(&self.profile, &mut self.on_disk, &mut self.stored, now)
        {
            self.updates.begin(ctx);
        }
        let is_free = self.window.running().is_none() && self.activity().is_none();
        let skipped = self.stored.skipped_version;
        let is_free = is_free && !self.window.is_closing() && !self.window.is_waiting();
        if let Some(installer) = self.updates.follow(&mut self.window, is_free, skipped) {
            self.installer = Some(installer);
            self.window.close(&self.session);
            ctx.request_repaint();
        }
        if !self.window.is_closing() {
            // Somebody would rather go on working.
            self.installer = None;
        }
    }

    /// The installer to start, if this window closed for it.
    pub fn installer(&mut self) -> Option<Approved> {
        self.installer.take()
    }

    /// Does what was decided about the copies of work from before a crash.
    fn answer_recovery(&mut self) {
        for answer in self.window.take_recovery_answers() {
            let Some(recovery) = &mut self.recovery else {
                continue;
            };
            match answer {
                RecoveryAnswer::Restore(id) => {
                    let run = Note::of_this_run(self.card.clone());
                    if let Err(message) = recovery.restore(&id, &mut self.session, &run) {
                        self.window.error(message);
                    }
                }
                RecoveryAnswer::Delete(id) => recovery.discard(&id),
                RecoveryAnswer::Later(id) => recovery.keep(&id),
            }
        }
    }

    /// Opens what was dropped on the window: a drawing, a plan or a file of another program.
    fn open_dropped(&mut self, ctx: &egui::Context) {
        let dropped = ctx.input(|input| input.raw.dropped_files.clone());
        let mut paths = dropped.into_iter().map(|file| file.path().to_path_buf());
        let Some(first) = paths.next() else {
            return;
        };
        let can_open = |path: &PathBuf| frato_ui::opened_by(&self.session, path).is_some();
        let path = if can_open(&first) {
            Some(first)
        } else {
            paths.find(can_open)
        };
        match path {
            Some(path) => self.window.open_path(&mut self.session, path),
            None => {
                let endings = frato_ui::openable(&self.session).join(", .");
                self.window.error(Message::new(
                    format!("Only files with these endings can be opened: .{endings}"),
                    format!("Nur Dateien mit diesen Endungen lassen sich öffnen: .{endings}"),
                ));
            }
        }
    }

    /// Lets Windows open `.frato` files with this program, or takes that back.
    fn enter_file_type(&mut self, enters: bool) -> Result<Message, Message> {
        let file_type = self.file_type.as_ref();
        let file_type = file_type.ok_or_else(file_type::about_trials)?;
        let done = if enters {
            file_type.register(self.window.settings().language)
        } else {
            file_type.unregister()
        };
        self.files = Some(file_type.state());
        done
    }
}

/// Tells the window which values of the plans and of new windows the session has from the settings.
fn tell_plans(session: &Session, window: &mut Ui) {
    for choice in session.usual_cutting() {
        for (name, value) in choice.values() {
            window.set_usual(choice.command(), name, value);
        }
    }
    for (name, value) in session.usual_window() {
        let value = (!value.is_empty()).then(|| value.into());
        window.set_usual("windows.create", name, value);
    }
    let roof = session.usual::<UsualRoofs>();
    for (name, value) in [("overhang", roof.overhang), ("verge", roof.verge)] {
        window.set_usual("roof.create", name, Some(value.into()));
    }
    window.set_taken(session.usual_answers(window.settings().language));
}

impl App {
    /// Closing a viewport would still submit this frame. Stop before returning to the painter.
    pub fn check_device(&mut self) {
        if let Some(reason) = self.device.as_ref().and_then(trial::Card::reason) {
            let reason = reason.to_owned();
            let saved = self.rescue();
            eprintln!("fratocad: {reason}");
            if let Some(recovery) = &mut self.recovery {
                recovery.leave_questions();
            }
            if let Some(start) = &self.restart {
                let state = self.session.document();
                let id = self
                    .recovery
                    .as_ref()
                    .and_then(Recovery::copy_id)
                    .filter(|_| state.modified);
                let file = state.path.as_deref().filter(|_| !state.modified);
                start.offer(self.window.settings().language, saved, id, file);
            }
            std::process::exit(3);
        }
    }

    /// Only the owner of the event loop knows whether even the last frame and teardown succeeded.
    pub fn finish(&mut self) {
        if let Some(mut recovery) = self.recovery.take() {
            recovery.finish();
        }
    }

    pub fn rescue(&mut self) -> bool {
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| match &mut self.recovery {
            Some(recovery) => recovery.rescue(&self.session),
            None => !self.session.document().modified,
        }))
        .unwrap_or(false)
    }
}

impl Drop for App {
    fn drop(&mut self) {
        // Also covers a panic while the window is still being set up.
        if self.recovery.is_some() && std::thread::panicking() {
            self.rescue();
        }
    }
}

impl eframe::App for &mut App {
    fn raw_input_hook(&mut self, ctx: &egui::Context, input: &mut egui::RawInput) {
        self.check_device();
        let works = self.session.busy()
            || self.hanging.is_busy()
            || self.window.is_checking()
            || self.window.is_drawing();
        let ready = !works;
        self.script.play(ctx, input, ready);
        if let Some(parts) = self.clipboard.take_in(input, clipboard::read)
            && self.session.set_clipboard(&parts).is_ok()
        {
            self.window.model_changed();
        }
    }

    /// Runs before every frame, and also while the window is minimised: agents go on working then.
    fn logic(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        self.check_device();
        crash::lives();
        self.keep_to_limit(ctx, frame);
        if let Some(handoff) = &mut self.handoff {
            let result = match &mut self.recovery {
                Some(recovery) => handoff.poll(
                    Instant::now(),
                    recovery,
                    &mut self.session,
                    &Note::of_this_run(self.card.clone()),
                ),
                None => Err(Message::new(
                    "Cannot open the recovery folder.",
                    "Der Ordner mit den Sicherungskopien lässt sich nicht öffnen.",
                )),
            };
            match result {
                Ok(false) => {
                    ctx.request_repaint_after(Duration::from_millis(100));
                    return;
                }
                Ok(true) => self.window.model_changed(),
                Err(message) => self.window.error(message),
            }
            self.handoff = None;
            self.offer_copies();
        }
        let language = self.window.settings().language;
        self.session.speak(language);
        if self.told_in != language {
            // What the bar shows of the settings has words in it.
            self.told_in = language;
            tell_plans(&self.session, &mut self.window);
        }
        if self.window.is_decided_to_close() {
            self.agents.refuse();
        } else {
            self.agents.serve(&mut self.session);
        }
        self.session.poll();
        if self.profile.may_write()
            && let Some(recovery) = &mut self.recovery
        {
            let state = self.session.document();
            let now = Instant::now();
            recovery.tick(&self.session, &state, now);
            if state.modified {
                ctx.request_repaint_after(recovery.next_look(now));
            }
        }
        if self.session.busy() {
            ctx.request_repaint_after(Duration::from_millis(30));
        }
        let progress = self.session.progress();
        let since = progress.map(|_| *self.working_since.get_or_insert_with(Instant::now));
        self.working_since = since;
        let is_long = since.is_some_and(|since| since.elapsed() >= LONG_WORK);
        self.window.set_progress(progress.filter(|_| is_long));
    }

    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        self.check_device();
        if self.handoff.is_some() {
            ui.centered_and_justified(|ui| {
                ui.label(
                    Text::new(
                        "Waiting for the recovery copy…",
                        "Warte auf die Sicherungskopie…",
                    )
                    .get(self.window.settings().language),
                );
            });
            return;
        }
        let ctx = ui.ctx().clone();
        let mut marks = self.window.marks();
        let is_new = self.shown != Some(self.session.scene_revision());
        if is_new {
            self.hanging.leave(&mut self.scene);
            self.turned.leave(&mut self.scene);
            self.drawn.show(None, &mut self.scene);
            // Another drawing: what was cut open and where one stood belongs to the old one.
            let is_other =
                std::mem::take(&mut self.opened) || self.session.drawing() != self.drawing;
            self.loading |= is_other;
            let first = is_other || scene::is_blank(&self.scene);
            self.materials_for_drawing();
            self.drawing = self.session.drawing();
            let drawn = self.session.scene();
            let shown = self.content.replace(drawn.content);
            let is_painted = scene::carry(&drawn, shown, &mut self.scene);
            if is_painted && !self.loading && !self.viewport.display.has_colours() {
                self.signs.say_colour(ctx.input(|input| input.time));
            }
            self.loading &= drawn.pending > 0;
            if first {
                self.scene.set_section(None);
            }
            let is_gone = |id: &ItemId| self.scene.entry(*id).is_none();
            if is_other || self.measured.iter().any(is_gone) {
                self.measure.forget();
                self.measured.clear();
            }
            self.angles.look_again();
            self.turn_axis.look_again();
            if is_other {
                // Its numbers may mean other elements now.
                self.viewport.clear_active();
                self.window.set_active_point(None);
                self.looks.forget();
            }
            self.shown = Some(self.session.scene_revision());
            // A mere choice the window sees by itself, and asks for less then.
            let doc = self.session.document();
            let previous = self.told.replace((doc.revision, doc.content));
            if previous.map(|(_, content)| content) != Some(doc.content) {
                // The window sees the new drawing later in this frame. Newly arrived
                // meshes alone can take their preview mark immediately.
                if previous.is_none_or(|(revision, _)| revision != doc.revision)
                    && marks.preview.take().is_some()
                {
                    ctx.request_repaint();
                }
                self.window.model_changed();
                self.angles.forget();
                self.measure.forget();
                self.measured.clear();
                self.window.end_foam();
            }
            if is_other {
                self.window.end_foam();
            }
            if first && !scene::is_blank(&self.scene) {
                let is_plan = scene::is_plan_only(&self.session, &drawn);
                views::arrive(&mut self.viewport, is_plan, &mut self.on_plan);
                self.arriving = true;
            }
            let new = self.arrivals.take(&self.session, &drawn, &self.scene);
            if self.arriving {
                self.viewport.refit();
                self.arriving = drawn.pending > 0;
                self.arrivals.forget();
            } else if drawn.pending == 0 && !scene::is_blank(&self.scene) {
                self.viewport.follow(&self.scene, &new);
            }
        }
        if is_new || marks != self.marks {
            scene::mark(&marks, &self.session.scene(), &mut self.scene);
            self.marks = marks;
        }

        self.open_dropped(&ctx);
        let theme = Theme::of(self.window.settings().shade);
        let language = self.window.settings().language;
        let colours = view_theme(&theme).with_axes(self.stored.axes.colours());
        let shows_axes = self.stored.axes.of_part;
        let meant = shows_axes.then(|| self.window.part_of_axes()).flatten();
        let at = meant.and_then(|part| frato_viewport::part_with_axes(&self.scene, Some(part)));
        let letters = match language {
            Language::German => ["L", "B", "H"],
            Language::English => ["L", "W", "H"],
        };
        self.viewport.part_axes = at.map(|item| PartAxes { item, letters });
        if self.window.running().is_some() {
            // A command that was begun after it.
            self.end_measuring();
            self.viewport.stop_zoom_box();
        }
        self.hold_can(&ctx);
        self.window.set_activity(self.activity());
        let square = self.viewport.input.plane.map(|plane| plane.normal);
        self.window.set_square(square);
        self.viewport.covered = self.window.covered().into();
        let running = self.window.running();
        let from = running.as_ref().and_then(start_of);
        let from = self.measure.from().or(from);
        self.viewport.input.from = from;
        let kinds = snaps::kinds(&self.stored.snaps);
        self.viewport.input.snap_kinds = if self.angles.is_on() {
            self.angles.snap_kinds(kinds)
        } else if self.window.asks_turn_axis() {
            TurnAxis::snap_kinds(kinds)
        } else {
            kinds
        };
        // Whoever draws wants the axes also under a part, but whoever measures means the part.
        self.viewport.input.aids_behind = !self.measures();
        let mut switched = snaps::switched_on(&self.stored.snaps);
        let seen = views::switched_on(&self.viewport, &self.scene, self.plane_from);
        switched.extend(seen);
        switched.extend(shows_axes.then_some(axes::OF_PART.id));
        switched.extend(self.agents.is_on().then_some(agents::COMMAND.id));
        self.window.set_switched(&switched);
        let lock = running.as_ref().and_then(|running| running.lock);
        self.viewport.input.lock = lock.and_then(|axis| {
            Some(match axis {
                Axis::X => LockDirection::X,
                Axis::Y => LockDirection::Y,
                Axis::Z => LockDirection::Z,
                Axis::Square => LockDirection::Edge {
                    a: DVec3::ZERO,
                    b: square?,
                },
            })
        });
        // The width and the height of a timber are measured along their own direction.
        let measures = running.as_ref().and_then(|running| running.measures);
        self.viewport.input.measures = measures.is_some();
        if let Some(way) = measures {
            self.viewport.input.lock = Some(LockDirection::Edge {
                a: DVec3::ZERO,
                b: way,
            });
        }
        let typed = running.as_ref().and_then(typed_target);
        let pointed = || self.pointed().map(|found| found.point);
        // What is written goes before where the pointer is.
        let written = running.as_ref().and_then(|running| running.target);
        let place = written.or_else(pointed);
        let (session, scene) = (&self.session, &mut self.scene);
        if self.hanging.show(session, running.as_ref(), place, scene) {
            ctx.request_repaint_after(Duration::from_millis(30));
        }
        // The timber as it will lie, also while its line is typed.
        let ahead = self.window.ahead();
        // Its length, its width or its height, once a number says it.
        let told = running.as_ref().zip(ahead.as_ref());
        let told = self.window.wall_direction_line().or_else(|| {
            told.and_then(|(running, (_, params, asked))| told_ends(running, params, *asked))
        });
        let ahead = ahead.and_then(|(id, mut params, asked)| {
            if let (Some("end"), Some(end)) = (asked, place) {
                let params = params.as_object_mut()?;
                params.insert("end".to_owned(), serde_json::json!(end.to_array()));
            }
            self.session.would_lie(id, &params)
        });
        self.drawn.show(ahead, &mut self.scene);
        let turns = self.window.turns_ahead(self.turn_axis.ends);
        // While it is asked where something turns to, the line goes there from the axis and says the angle.
        let turned = turns.as_ref().filter(|_| {
            let asked = running.as_ref().and_then(|running| running.asked);
            asked == Some("towards")
        });
        let asks_angle = turns.is_some()
            && running
                .as_ref()
                .is_some_and(|own| matches!(own.asked, Some("angle" | "facing")));
        let turned = turned.and_then(|(id, params)| self.session.turns_by(id, params));
        self.turned.show(&self.session, turns, &mut self.scene);
        if let Some(gpu) = frame.wgpu_render_state() {
            self.try_patterns(&ctx, gpu);
            self.check_device();
        }
        let looks = self.window.shows_catalog() && self.profile.may_write();
        if self.portraits.go_on(&mut self.session, looks) {
            ctx.request_repaint_after(Duration::from_millis(30));
        }
        self.viewport.asks_point =
            self.measures() || matches!(self.window.wanted(), Wanted::Point | Wanted::Direction);
        let hint = if self.viewport.can().is_some() {
            can::mouse_hint()
        } else {
            mouse_hint(&self.viewport.mouse_scheme)
        };
        self.viewport.hides_mark = self.turn_axis.ends.is_some();
        self.window.set_mouse_hint(Some(hint));
        let groups = self.window.detail_groups();
        let around = preferences::Around {
            card: &self.card,
            folder: self.profile.folder(),
            catalog: self.session.catalog_folder(),
            usual_catalog: self.profile.catalog_folder(),
            has_licences: self.licences.is_some(),
            groups: &groups,
        };
        let mut rows = preferences::rows(&self.stored, self.viewport.shading, around);
        rows.extend(self.files.as_ref().map(file_type::row));
        self.window.set_setting_rows(rows);
        self.window.set_dragging(self.viewport.is_dragging());
        self.window.set_covered(self.agents.is_open());
        let kept = Kept::of(&self.viewport, &self.scene);
        if self.kept.as_ref() != Some(&kept) {
            // Nothing is kept rather than something wrong.
            let view = serde_json::to_value(&kept).unwrap_or_default();
            self.window.set_view(view);
            let look = kept::look(&self.viewport, &self.scene);
            self.window.set_look(look);
            self.kept = Some(kept);
        }
        let measured = self.measure;
        let angles = &self.angles;
        let turn_axis = &self.turn_axis;
        let mut pointer_at = None;
        let signs = &mut self.signs;
        signs.keys = signs::ENDS.map(|id| self.window.key_of(id));
        // The key of the mode itself, else the one that goes round all of them.
        let to_colours = ["view.colour", "view.display"];
        signs.colour_key = to_colours.iter().find_map(|id| self.window.key_of(id));
        let camera = &self.viewport.camera;
        // Foam takes time of its own and is soon gone, but the simple look would stay.
        let has_can = self.viewport.can().is_some();
        let asks = |pace: &mut Pace| !has_can && pace.asks(camera);
        self.viewport.timing = self.pace.as_mut().is_some_and(asks);
        let mut took = None;
        let (viewport, scene) = (&mut self.viewport, &mut self.scene);
        let is_drawn = &mut self.is_drawn;
        let mut events = Vec::new();
        let mut clicked = None;
        let mut axis = None;
        let had_active = viewport.active().is_some();
        // The points of a new work plane need not lie in the present one, which rests until they are there.
        let asks_plane = |running: &Running| running.command == views::PLANE_POINTS.id;
        let is_asked = running.as_ref().is_some_and(asks_plane);
        let resting = viewport.input.plane.take_if(|_| is_asked);
        let output = self.window.show(ui, &mut self.session, |ui| {
            let Some(gpu) = frame.wgpu_render_state() else {
                ui.label("Direct3D 12 / Vulkan: –");
                return;
            };
            let shown = frato_viewport::show(ui, viewport, scene, &colours, gpu);
            *is_drawn = true;
            events = shown.events;
            clicked = shown.clicked;
            axis = shown.axis;
            took = shown.took;
            let rect = shown.response.rect;
            let hover = shown
                .response
                .hover_pos()
                .filter(|_| !viewport.is_dragging());
            let vector = |at: egui::Vec2| DVec2::new(at.x.into(), at.y.into());
            pointer_at = hover.map(|at| (vector(at - rect.min), vector(rect.size())));
            let can = viewport.can();
            if can.is_none() {
                section::handle(ui, rect, viewport, scene, &theme, language);
            }
            let pointer = viewport
                .resolved_point()
                .filter(|found| !found.is_blind && !found.unfinished);
            let pointer = pointer.map(|found| found.point);
            let start = turned.map(|(centre, _)| centre).or(from);
            let ends = told.or(start.zip(typed.or(pointer)));
            // Where an edge is meant or an angle asked for, no distance to a point counts.
            let is_measured = !measured.is_on() && !asks_angle && turn_axis.ends.is_none();
            let ends = ends.filter(|_| is_measured);
            let found = measured.shown().map(|found| (found.ends, found.how));
            if let Some(found) = found.or(ends.map(|ends| (ends, How::Points))) {
                // A result stays as it is, wherever the pointer goes next.
                let follows = !measured.is_on() || measured.goes_back();
                let held = viewport.held_colour(found.0, &colours);
                let held = held.filter(|_| follows && found.1 == How::Points);
                let text = measure::told(found, turned.map(|(_, angle)| angle), language);
                measure::draw(ui, rect, viewport, found.0, (text, held), &theme);
            }
            angles.draw(ui, rect, &viewport.camera, hover, &theme, language);
            turn_axis.draw(ui, rect, &viewport.camera, &theme);
            signs.draw(ui, rect, (&*viewport, &*scene), &theme, language);
            if let Some(can) = can {
                can::draw(
                    &ui.painter_at(rect),
                    rect,
                    can,
                    ui.input(|input| input.time),
                );
            }
        });
        self.pointer = pointer_at;
        let place = self.measure.goes_back().then(|| self.place()).flatten();
        if self.measure.look(place, &mut self.session) {
            ctx.request_repaint();
        }
        // A place that is typed goes before the pointer.
        let asks_axis = self.window.asks_turn_axis() && typed.is_none();
        let place = pointer_at.filter(|_| asks_axis);
        let marked = self.viewport.resolved_point().and_then(|found| found.snap);
        let turning = match place {
            Some(_) => self.turning(),
            None => Vec::new(),
        };
        let view = (&self.viewport, &self.scene);
        if (self.turn_axis).look(&mut self.session, view, place, marked, &turning) {
            ctx.request_repaint();
        }
        if self.angles.is_on() {
            let before = self.angles.hovered.clone();
            let view = (&self.viewport, &self.scene);
            self.angles.look(&mut self.session, view, pointer_at);
            self.angles.follow(&mut self.session, &self.viewport.camera);
            if self.angles.hovered != before {
                ctx.request_repaint();
            }
        }
        if self.window.foams() != self.viewport.can().is_some() {
            ctx.request_repaint();
        }
        if resting.is_some() {
            self.viewport.set_work_plane(resting);
        }
        let time = ctx.input(|input| input.time);
        let is_flying = self.viewport.is_flying();
        self.looks.see(&self.viewport.camera, is_flying, time);
        // The view turns by itself only while parts of a drawing come in.
        if !is_flying && !self.viewport.is_dragging() {
            let looks = [self.viewport.camera.yaw, self.viewport.camera.pitch];
            if self.window.view_rests(looks, self.arriving) {
                ctx.request_repaint();
            }
        }
        if let (Some(pace), Some(took)) = (&mut self.pace, took)
            && pace.is_too_slow(took)
        {
            self.simplify();
        }
        if had_active && self.viewport.active().is_none() {
            // Its element is gone, and no command starts from there.
            self.window.set_active_point(None);
        }
        if let Some(point) = output.point {
            if self.angles.is_on() {
                let camera = &self.viewport.camera;
                self.angles.type_point(point, &mut self.session, camera);
            } else {
                self.measure.take(Place::Open(point), &mut self.session);
            }
            ctx.request_repaint();
        }
        match output.chosen {
            Some((angles::WHAT, answer)) => self.begin_measuring(answer == 1),
            Some((angles::PLANE, plane)) => {
                let camera = &self.viewport.camera;
                self.angles.choose_plane(plane, &mut self.session, camera);
            }
            _ => {}
        }
        if output.taken_back {
            self.measure.take_back();
            self.angles
                .take_back(&mut self.session, &self.viewport.camera);
            ctx.request_repaint();
        }
        if output.ended {
            if self.viewport.asks_zoom_box() {
                self.viewport.stop_zoom_box();
            } else {
                self.end_measuring();
            }
            ctx.request_repaint();
        }
        for (id, params) in output.invoked {
            if id == look::COMMAND.id {
                let look = look::changed(self.viewport.shading, &params);
                self.stored.look = Some(look);
                self.pace = None;
                self.show_look(look);
                ctx.request_repaint();
            } else if id == axes::COLOURS.id {
                match self.stored.axes.changed(&params) {
                    Ok(axes) => self.stored.axes = axes,
                    Err(message) => self.window.error(message),
                }
                self.offer_axes();
                ctx.request_repaint();
            } else if id == axes::OF_PART.id {
                self.stored.axes.of_part ^= true;
                ctx.request_repaint();
            } else if id == agents::COMMAND.id {
                self.agents.open();
            } else if id == manual::COMMAND.id {
                if let Err(message) = manual::open(self.window.settings().language) {
                    self.window.error(message);
                }
            } else if id == graphics::COMMAND.id {
                let interface = Interface::of(&params).unwrap_or_default();
                let was_off = self.profile.trial_folder().is_some_and(trial::forget);
                if interface != self.stored.graphics {
                    self.stored.graphics = interface;
                    self.window.remark(preferences::about_next_start());
                } else if was_off {
                    self.window.remark(trial::tried_again());
                }
            } else if id == truss::COMMAND.id {
                let template = self.stored.template.clone();
                if let Err(error) = truss::open(&mut self.session, template) {
                    self.window.error(reason(error));
                }
                self.opened = true;
                ctx.request_repaint();
            } else if id == frato_ui::LESSONS {
                let template = self.stored.template.clone();
                if let Err(error) = truss::open_empty(&mut self.session, template) {
                    self.window.error(reason(error));
                }
                self.opened = true;
                ctx.request_repaint();
            } else if id == views::TURN.id {
                if let Err(message) = views::turn(&params, &mut self.viewport) {
                    self.window.error(message);
                }
                ctx.request_repaint();
            } else if id == views::PLANE_POINTS.id {
                match views::plane_of(&params) {
                    Ok(plane) => {
                        self.viewport.set_work_plane(Some(plane));
                        self.plane_from = id;
                    }
                    Err(message) => self.window.error(message),
                }
                ctx.request_repaint();
            } else if section_at::is_one(id) {
                let aids = self.session.aids();
                let done = section_at::run(id, &params, &aids, &self.viewport, &mut self.scene);
                if let Err(message) = done {
                    self.window.error(message);
                }
                ctx.request_repaint();
            } else if [looks::BEFORE.id, looks::AFTER.id].contains(&id) {
                let is_flying = self.viewport.is_flying();
                match self.looks.go(id, &self.viewport.camera, is_flying) {
                    Ok(camera) => self.viewport.restore(camera),
                    Err(message) => self.window.remark(message),
                }
                ctx.request_repaint();
            } else if id == looks::NEAR.id {
                if !self.viewport.step_closer(&self.scene) {
                    self.window.remark(Message::new(
                        "Select something first.",
                        "Zuerst etwas auswählen.",
                    ));
                }
                ctx.request_repaint();
            } else if id == preferences::SIDES.id {
                let is_parallel = preferences::sides_of(&params);
                self.stored.sides_parallel = is_parallel;
                self.viewport.sides_parallel = is_parallel;
            } else if crate::walk::is_own(id) {
                if let Err(message) = crate::walk::run(id, &params, &mut self.viewport) {
                    self.window.error(message);
                }
                ctx.request_repaint();
            } else if id == preferences::ALONG.id {
                let takes_along = preferences::along_of(&params);
                self.stored.takes_along = takes_along;
                self.session.set_usual_along(takes_along);
            } else if id == preferences::JOISTS.id {
                let joint = preferences::joist_joint_of(&params);
                self.stored.joist_joint = joint;
                self.session.set_usual_joist_joint(joint);
            } else if id == preferences::ABOUT.id {
                let notes = self.profile.note_folder().map(crash::read);
                let notice = crash::about(&self.card, &notes.unwrap_or_default());
                self.window.show_notice(notice);
                ctx.request_repaint();
            } else if id == updates::DAILY.id {
                self.stored.looks_for_versions = updates::daily_of(&params);
            } else if id == updates::LOOK.id {
                self.updates.look(&ctx);
            } else if id == updates::NEWS.id {
                let page = self.updates.page(&params);
                if let Err(message) = page.and_then(|page| manual::browse(&page)) {
                    self.window.error(message);
                }
            } else if id == updates::SKIP.id {
                match self.updates.skip(&mut self.window, &params) {
                    Ok(version) => {
                        self.stored.skipped_version =
                            self.stored.skipped_version.max(Some(version));
                    }
                    Err(message) => self.window.error(message),
                }
            } else if id == updates::LOAD.id {
                if let Err(message) = self.updates.load(&mut self.window, &params, &ctx) {
                    self.window.error(message);
                }
            } else if id == updates::STOP.id {
                if let Err(message) = self.updates.stop(&mut self.window, &params) {
                    self.window.error(message);
                }
            } else if id == updates::INSTALL.id {
                if let Err(message) = self.updates.install(&mut self.window, &params, &ctx) {
                    self.window.error(message);
                }
            } else if let Some(all) = usual::changed(&self.stored.usual, id, &params) {
                self.set_usual(all);
            } else if let Some(done) = preferences::run(id, &params, &self.stored.window.keys) {
                self.prefer(done);
                ctx.request_repaint();
            } else if id == file_type::COMMAND.id {
                let said = self.enter_file_type(file_type::enters(&params));
                match said {
                    Ok(message) => self.window.remark(message),
                    Err(message) => self.window.error(message),
                }
                ctx.request_repaint();
            } else if id == crate::cutaway::COMMAND.id {
                let chosen = self.session.selection();
                let done = crate::cutaway::run(&params, &chosen, &self.viewport, &mut self.scene);
                if let Err(message) = done {
                    self.window.error(message);
                }
                ctx.request_repaint();
            } else if id == measure::COMMAND.id {
                self.begin_measuring(false);
                ctx.request_repaint();
            } else if id == angles::COMMAND {
                self.begin_measuring(true);
                ctx.request_repaint();
            } else if id == snaps::MOUSE.id {
                self.stored.mouse = snaps::next_mouse(&self.stored.mouse).to_owned();
                self.viewport.mouse_scheme = snaps::mouse(&self.stored.mouse);
            } else if snaps::toggle(id, &mut self.stored.snaps) {
                ctx.request_repaint();
            } else if let Err(message) = views::run(id, &mut self.viewport, &mut self.scene) {
                self.window.error(message);
            } else {
                if views::shows_mode(id) {
                    self.signs.say_mode(ctx.input(|input| input.time));
                }
                if matches!(id, "view.plane_face" | "view.plane_view") {
                    self.plane_from = id;
                }
                ctx.request_repaint();
            }
        }
        self.window.set_activity(self.activity());
        self.opened |= output.opened;
        match output.active {
            Some(ActivePoint::At(element, point)) => self.viewport.place_active(element, point),
            Some(ActivePoint::Gone) => self.viewport.clear_active(),
            None => {}
        }
        let is_camera = output.camera.is_some();
        if let Some(view) = output.camera.or(output.view) {
            let kept: Option<Kept> = serde_json::from_value(view).ok();
            let is_there = kept.is_some_and(|kept| {
                if is_camera {
                    kept.apply_camera(&mut self.viewport)
                } else {
                    kept.apply(&mut self.viewport, &mut self.scene)
                }
            });
            if !is_there {
                self.window.remark(Message::new(
                    "The saved view holds no position that could be shown.",
                    "Zu dieser Ansicht ist kein brauchbarer Standpunkt gemerkt.",
                ));
            }
            // The view may dash hidden edges; the settings stay.
            self.show_look(self.viewport.shading);
            ctx.request_repaint();
        }
        if let Some(what) = output.look_at {
            self.look_at(&what, output.viewport);
            ctx.request_repaint();
        }
        self.agents.show(&ctx, &self.session, &theme, language);
        // Before a click is looked at, which can come in the same picture as the way there.
        let found = self.pointed();
        self.window.set_pointer(found.map(|found| found.point));
        self.window
            .set_hold(found.map_or(Hold::Nothing, |found| hold_of(&found, measures.is_some())));
        for event in events {
            let acts = matches!(
                event,
                ViewportEvent::Clicked { .. }
                    | ViewportEvent::ClickedEmpty { .. }
                    | ViewportEvent::Lasso { .. }
            );
            // An arm of the axis cross says the direction, if the command wants one.
            let picked = axis.filter(|_| {
                matches!(
                    event,
                    ViewportEvent::Clicked { .. } | ViewportEvent::ClickedEmpty { .. }
                )
            });
            let picked = picked.and_then(|axis| match axis {
                LockDirection::X => Some(Axis::X),
                LockDirection::Y => Some(Axis::Y),
                LockDirection::Z => Some(Axis::Z),
                LockDirection::Edge { .. } => None,
            });
            let is_taken =
                picked.is_some_and(|axis| self.window.pick(&mut self.session, Pick::Axis(axis)));
            if !is_taken {
                self.handle(event);
            }
            if acts {
                ctx.request_repaint();
            }
        }
        if let Some(click) = clicked {
            self.handle_target(click);
            ctx.request_repaint();
        }
        // The last click for a command marks a point, too: from there it goes on when the command is done.
        if self.window.running().is_none() {
            self.window.set_active_point(self.viewport.active_point());
        }
        self.answer_recovery();
        self.look_for_versions(&ctx);
        self.save_settings(&ctx);
        self.clipboard.give_out(&ctx);
        self.check_device();
        // A list or a check of this frame may have waited for the solids. Nobody else asks for the
        // frame that shows them.
        if self.shown != Some(self.session.scene_revision()) {
            ctx.request_repaint();
        } else if self.session.busy() {
            ctx.request_repaint_after(Duration::from_millis(30));
        }
    }

    /// The renderer can still fail after this callback. Leave recovery to the caller.
    fn on_exit(&mut self) {
        self.updates.leave();
        self.check_device();
        if self.profile.may_write() {
            self.flush_settings();
        }
        if let (Some(trial), Some(device)) = (&mut self.trial, &self.device) {
            trial.end(device);
            self.check_device();
        }
    }
}

/// Where the point that is asked for starts from: the first of two points, or the last one given.
fn start_of(running: &Running) -> Option<DVec3> {
    matches!(running.wanted, Wanted::Point | Wanted::Direction)
        .then(|| running.anchor.or(running.reference))
        .flatten()
}

/// The answer to a click that asks for a point of a part that is shown without its cuts.
fn unfinished() -> Message {
    Message::new(
        "This part is still being worked out and gives no point yet",
        "Dieses Holz wird noch ausgearbeitet und gibt noch keinen Punkt",
    )
}

/// What the pointer has hold of. A point that is held to a line is another one than the one it was caught at, unless it
/// only `measures` how far along that line it is.
fn hold_of(found: &ResolvedPoint, measures: bool) -> Hold {
    if found.is_blind {
        return Hold::Blind;
    }
    let is_there = found.locked_to.is_none() || measures;
    match found.snap.filter(|_| is_there).map(|snap| snap.kind) {
        Some(SnapKind::Origin) => Hold::Origin,
        Some(kind) if kind.is_point() => Hold::Point,
        _ => Hold::Nothing,
    }
}

/// The two ends of what is asked for of a timber, if what is typed says it: `params` has it, and `asked` is what comes
/// after it.
fn told_ends(running: &Running, params: &Value, asked: Option<&str>) -> Option<(DVec3, DVec3)> {
    let own = running.asked.filter(|own| asked != Some(*own))?;
    if own == "end" {
        let point = |name: &str| {
            let point: Option<[f64; 3]> = serde_json::from_value(params.get(name)?.clone()).ok();
            point.map(DVec3::from_array)
        };
        return point("start").zip(point("end"));
    }
    let (start, way) = running.reference.zip(running.measures)?;
    Some((start, start + way * params.get(own)?.as_f64()?))
}

/// The point at a typed distance; a click takes it, wherever the pointer is.
fn typed_target(running: &Running) -> Option<DVec3> {
    running.distance.and(running.target)
}

/// The 3D view in the colours of the window: blue is what is selected, yellow what is asked for.
fn view_theme(theme: &Theme) -> frato_viewport::Theme {
    let light = theme.shade == frato_ui::theme::Shade::Light;
    let base = if light {
        frato_viewport::Theme::light()
    } else {
        frato_viewport::Theme::dark()
    };
    let rgb = |colour: egui::Color32| [colour.r(), colour.g(), colour.b()];
    frato_viewport::Theme {
        background_top: rgb(theme.viewport_top),
        background_bottom: rgb(theme.viewport_bottom),
        selection: rgb(theme.selection_mark),
        hover: rgb(theme.rule_ink),
        ..base
    }
}

fn mouse_hint(scheme: &MouseScheme) -> Message {
    let line = |language: frato_viewport::Language| {
        let buttons = [Button::Left, Button::Middle, Button::Right];
        let mut parts: Vec<String> = buttons
            .iter()
            .map(|button| scheme.idle_hint(*button, language))
            .collect();
        parts.push(MouseScheme::wheel_hint(language).to_owned());
        parts.join("   ·   ")
    };
    Message::new(
        line(frato_viewport::Language::English),
        line(frato_viewport::Language::German),
    )
}

fn corners(bounds: &Aabb) -> [DVec3; 8] {
    let Aabb { min, max } = *bounds;
    std::array::from_fn(|bits| {
        let pick = |bit: usize, min: f64, max: f64| if bits & bit == 0 { min } else { max };
        DVec3::new(
            pick(1, min.x, max.x),
            pick(2, min.y, max.y),
            pick(4, min.z, max.z),
        )
    })
}

fn distance(bounds: &Aabb, point: DVec3) -> f64 {
    (point - point.clamp(bounds.min, bounds.max)).length()
}

pub(crate) fn reason(error: CommandError) -> Message {
    match error {
        CommandError::Unknown(id) => Message::new(
            format!("There is no command {id}."),
            format!("Den Befehl {id} gibt es nicht."),
        ),
        CommandError::BadParameter { message, .. }
        | CommandError::NotAvailable(message)
        | CommandError::Refused(message) => message,
    }
}

#[cfg(test)]
mod tests {
    use frato_viewport::Snap;

    use super::*;

    #[test]
    #[allow(clippy::unwrap_used)]
    fn a_profile_write_does_not_change_the_weight_in_the_open_drawing() {
        for (keep, expected) in [(Some(610), 610.), (Some(700), 700.), (None, 900.)] {
            profile_write(keep, expected);
        }
    }

    fn profile_write(keep: Option<u32>, expected: f64) {
        let folder = tempfile::tempdir_in(".").unwrap();
        let options = Options {
            profile_folder: Some(folder.path().to_owned()),
            ..Options::default()
        };
        let profile = options.profile();
        let change = |density| {
            let rows = json!({"materials":[{"name":"Larch","density":density}]});
            std::fs::write(folder.path().join("settings.json"), rows.to_string()).unwrap();
        };
        change(610);
        let stored = settings::load(&profile);
        let context = eframe::CreationContext::_new_kittest(egui::Context::default());
        let mut app = App::new(&context, options, profile, stored, None);
        // 4 m x 0.5 m x 0.5 m = one cubic metre, so the weight equals the density.
        let beam =
            json!({"start":[0,0,0],"end":[4000,0,0],"width":500,"height":500,"material":"Larch"});
        app.session.execute("beam.create", &beam).unwrap();
        let weight = |app: &mut App| {
            let list = app.session.list("production", None).unwrap();
            let at = list
                .columns
                .iter()
                .position(|c| c.key == "weight_each")
                .unwrap();
            list.rows.first().unwrap().cells.get(at).unwrap().clone()
        };
        let before = weight(&mut app);
        change(900);
        app.stored.sides_parallel = !app.stored.sides_parallel;
        app.flush_settings();
        assert_eq!(weight(&mut app), before);
        let path = folder.path().join("beam.csv");
        app.session
            .execute("list.export", &json!({"layout":"production","path":path}))
            .unwrap();
        assert!(std::fs::read_to_string(path).unwrap().contains(";610,000;"));
        let shelf = folder.path().join("Materialien");
        std::fs::create_dir_all(&shelf).unwrap();
        std::fs::write(shelf.join("Shop.csv"), "Name (en),Density\nBoard,550\n").unwrap();
        let session = &mut app.session;
        session.set_catalog_folder(Some(folder.path().to_owned()));
        let mut run = |id, args: Value| session.execute(id, &args).unwrap();
        if let Some(density) = keep {
            run("material.set", json!({"name":"Larch","density":density}));
            run("material.keep", json!({"name":"Larch"}));
        }
        run("catalog.get_materials", json!({"name":"Shop"}));
        let disk = settings::load(&app.profile).materials;
        assert!(disk.iter().map(|m| m.density).eq([expected, 550.]));
        app.session
            .execute("file.new", &json!({"discard":true}))
            .unwrap();
        app.materials_for_drawing();
        app.session.execute("beam.create", &beam).unwrap();
        assert!(
            matches!(weight(&mut app), frato_command::Cell::Number {value, ..} if (value - expected).abs() < 1e-8)
        );
    }

    #[test]
    #[allow(clippy::unwrap_used, clippy::panic)]
    fn a_failed_frame_keeps_the_latest_work_without_saving_over_the_drawing() {
        use eframe::App as _;
        use std::fs;

        // One beam on disk, two in a periodic copy, three at the failed frame.
        for (periodic, block_publication, expected) in
            [(false, false, 3), (true, false, 3), (true, true, 2)]
        {
            let folder = tempfile::tempdir_in(".").unwrap();
            let original = folder.path().join("beam.frato");
            let options = Options {
                profile_folder: Some(folder.path().to_owned()),
                recovery_seconds: Some(1),
                ..Options::default()
            };
            let profile = options.profile();
            let copies = profile.recovery_folder().unwrap().to_owned();
            let context = eframe::CreationContext::_new_kittest(egui::Context::default());
            let mut app = App::new(&context, options, profile, Stored::default(), None);
            let add = |app: &mut App, y: i32| {
                app.session
                    .execute(
                        "beam.create",
                        &json!({
                            "start":[0,y,0], "end":[1000,y,0], "width":60, "height":240
                        }),
                    )
                    .unwrap();
            };
            add(&mut app, 0);
            app.session
                .execute("file.save", &json!({"path": original}))
                .unwrap();
            let before = fs::read(&original).unwrap();
            add(&mut app, 100);
            if periodic {
                let recovery = app.recovery.as_mut().unwrap();
                let now = Instant::now();
                let state = app.session.document();
                recovery.tick(&app.session, &state, now);
                recovery.tick(&app.session, &state, now + recovery::INTERVAL);
                if block_publication {
                    recovery.settle();
                    let meta = fs::read_dir(&copies)
                        .unwrap()
                        .flatten()
                        .map(|e| e.path())
                        .find(|p| p.extension().is_some_and(|s| s == "json"))
                        .unwrap();
                    let mut permissions = fs::metadata(&meta).unwrap().permissions();
                    permissions.set_readonly(true);
                    fs::set_permissions(meta, permissions).unwrap();
                }
            }
            let failure = std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || {
                add(&mut app, 200);
                (&mut app).on_exit();
                panic!("last frame");
            }));
            assert!(failure.is_err());
            assert_eq!(fs::read(&original).unwrap(), before);
            let mut restart =
                Recovery::start(&copies, recovery::INTERVAL, &Note::default()).unwrap();
            let found = restart.found();
            let [copy] = found.as_slice() else {
                panic!("expected one copy")
            };
            assert_eq!(copy.original.as_ref(), Some(&original));
            let mut session = Session::new(Arc::new(KernelGeometry));
            let run = Note {
                process: 42,
                ..Note::default()
            };
            // A second window cannot take a copy already offered in the first.
            let mut next = Recovery::start(&copies, recovery::INTERVAL, &run).unwrap();
            let mut handoff = crate::restart::Handoff::reserve(&copies, copy.id.clone()).unwrap();
            let start = Instant::now();
            assert!(!handoff.poll(start, &mut next, &mut session, &run).unwrap());
            if block_publication {
                assert!(
                    handoff
                        .poll(
                            start + Duration::from_secs(6),
                            &mut next,
                            &mut session,
                            &run
                        )
                        .is_err()
                );
                drop(handoff);
                restart.keep(&copy.id);
                assert_eq!(restart.found().len(), 1);
                handoff = crate::restart::Handoff::reserve(&copies, copy.id.clone()).unwrap();
            }
            restart.keep(&copy.id);
            assert!(restart.found().is_empty(), "reserved for the new process");
            assert!(
                handoff
                    .poll(
                        start + Duration::from_secs(2),
                        &mut next,
                        &mut session,
                        &run
                    )
                    .unwrap()
            );
            drop(handoff);
            assert!(restart.found().is_empty());
            drop(next);
            assert_eq!(restart.ended(), [run]);
            assert_eq!(session.elements().len(), expected);
            assert!(session.document().modified);
        }
    }

    /// A length goes towards a certain point only. Where the point is held to a line it is not the one it was caught at,
    /// but for a width it says how far that line goes.
    #[test]
    fn only_a_certain_point_counts_as_caught() {
        let line = Some((DVec3::ZERO, DVec3::Z));
        let hold = |kind: Option<SnapKind>, locked_to, measures| {
            let snap = kind.map(|kind| Snap {
                kind,
                item: None,
                aid: None,
                point: DVec3::ONE,
            });
            let found = ResolvedPoint {
                point: DVec3::ONE,
                snap,
                locked_to,
                typed: false,
                is_blind: false,
                unfinished: false,
            };
            hold_of(&found, measures)
        };
        for kind in SnapKind::PRIORITY {
            let expected = match kind {
                SnapKind::Origin => Hold::Origin,
                SnapKind::OnEdge | SnapKind::AxisLine | SnapKind::Face => Hold::Nothing,
                _ => Hold::Point,
            };
            assert_eq!(hold(Some(kind), None, false), expected, "{kind:?}");
            assert_eq!(hold(Some(kind), line, true), expected, "{kind:?}");
            assert_eq!(hold(Some(kind), line, false), Hold::Nothing, "{kind:?}");
        }
        assert_eq!(hold(None, None, false), Hold::Nothing);
    }
}
