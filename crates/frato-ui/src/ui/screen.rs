//! One frame of the window: the areas around the drawing, their edges and what lies over it.

use egui::{Context, CursorIcon, Id, Rect, Sense, Stroke, UiBuilder};
use frato_command::{CommandHost, Language, Message};
use serde_json::Value;

use super::files::open_task;
use super::keyboard::{drop_letters_of_alt, is_alone, is_key};
use super::running::{Source, Task, from};
use super::{MATERIALS, Output, Ui};
use crate::bar;
use crate::comfort::RecentPick;
use crate::defaults;
use crate::drawing::Around;
use crate::keys::Order;
use crate::layout::{Area, Content, Edge, Layout, Side, ToolGroup};
use crate::lessons::Told;
use crate::lists::{CUTTING, Desk};
use crate::notices::Level;
use crate::prompt::Request;
use crate::settings::World;
use crate::theme::{self, Theme, stroke};
use crate::tools::Tools;
use crate::{arrange, fit, sheets, start, status, texts, title, view_tabs, widgets, window};

/// egui treats a still press as the start of a drag after 0.8 s. A click-only control has no
/// such second meaning, whether it takes keyboard focus (button) or not (list row).
/// Keep egui's distance limit and let it decide the click on release.
/// Both canvases take drags; touch has its own long press for the context menu.
fn button_press(ctx: &Context) {
    let mouse = ctx.input(|input| {
        let pointer = &input.pointer;
        input.focused
            && !input.any_touches()
            && pointer.primary_down()
            && !pointer.secondary_down()
            && !pointer.middle_down()
    });
    let on_button = mouse
        && ctx
            .interaction_snapshot(|hits| hits.hovered.clone())
            .iter()
            .any(|id| {
                ctx.read_response(*id).is_some_and(|r| {
                    r.enabled()
                        && r.sense.senses_click()
                        && !r.sense.senses_drag()
                        && r.is_pointer_button_down_on()
                })
            });
    // The option is read at the beginning of the next pass, before the widgets run.
    ctx.memory_mut(|memory| {
        let key = Id::unique("frato button press");
        let duration = &mut memory.options.input_options.max_click_duration;
        if on_button {
            if duration.is_finite() {
                memory.data.insert_temp(key, *duration);
                *duration = f64::INFINITY;
            }
        } else if let Some(previous) = memory.data.remove_temp::<f64>(key) {
            *duration = previous;
        }
    });
}

impl Ui {
    /// Draws the window for one frame and runs what was started in it.
    pub fn show(
        &mut self,
        root: &mut egui::Ui,
        host: &mut dyn CommandHost,
        viewport: impl FnOnce(&mut egui::Ui),
    ) -> Output {
        let ctx = root.ctx().clone();
        button_press(&ctx);
        self.settings.follow_shade(ctx.system_theme());
        if !self.has_fonts {
            // They are there from the next pass on, and nothing can be drawn without them.
            theme::install_fonts(&ctx);
            theme::apply(&ctx, &Theme::of(self.settings.shade));
            self.has_fonts = true;
            ctx.request_discard("the typeface is loaded");
            ctx.request_repaint();
            return Output {
                invoked: Vec::new(),
                viewport: Rect::NOTHING,
                look_at: None,
                view: None,
                camera: None,
                opened: false,
                ended: false,
                taken_back: false,
                point: None,
                chosen: None,
                active: None,
            };
        }
        let theme = Theme::of(self.settings.shade);
        if self.applied != Some(self.settings.shade) {
            theme::apply(&ctx, &theme);
            self.applied = Some(self.settings.shade);
        }
        ctx.input_mut(drop_letters_of_alt);
        if std::mem::take(&mut self.activity_begins) {
            ctx.memory_mut(|memory| memory.request_focus(bar::id()));
        }
        let keys = if self.dragging {
            ctx.input_mut(|input| input.events.extract_if(.., |event| is_key(event)).collect())
        } else {
            Vec::new()
        };
        self.look_at_catalog(&ctx, host);
        self.snapshot.refresh(host, &self.own_commands);
        let settled = (self.trail).settle(self.prompt.active_point(), &self.snapshot, host);
        self.take_along(settled);
        self.look_at_point(host);
        self.notices.look_up(&self.snapshot);
        self.follow_drawing();
        self.note_file();
        self.follow_lesson(host);
        self.chosen.follow(&self.snapshot);
        let open = self.board.open();
        let (document, plans) = (&self.snapshot.document, &self.snapshot.drawings);
        self.board.look(host, document, plans);
        self.note_plan();
        self.wait(&ctx, host, &theme);
        self.look_beside(host);
        self.ask_about_recovery(&ctx, &theme);
        let is_begun = |event: &egui::Event| is_key(event) && !is_alone(event);
        self.is_untouched &= !ctx.input(|input| input.events.iter().any(is_begun));
        self.bar.give_back(&ctx);
        self.attribute_keys(&ctx, host);
        self.snapshot.previewing = self.attribute_preview().is_some();
        let mut tasks = self.clipboard(&ctx, host);
        tasks.extend(self.keys(&ctx));
        self.letters_to_bar(&ctx);
        if self.prompt.asks_for_part() {
            self.snapshot.catalog(host);
        }

        let has_content = |content: &Content| self.has_content(content);
        // An area whose content was not drawn yet gets the size of a guess for one frame.
        let height = |index: usize, room: f32| {
            let wishes = self.tool_heights.get(&index).map_or(&[][..], Vec::as_slice);
            let fitting = wishes.iter().find(|wish| **wish <= room);
            fitting.or(wishes.last()).copied().unwrap_or(380.0)
        };
        let layout = &self.settings.layout;
        let mut split = layout.split(root.max_rect(), has_content, height);
        let has_tabs = !self.settings.hides_view_tabs;
        // Whoever has a plan needs the way to it and back, whatever is said about the views.
        let plans = self.plans_with_tabs();
        let tabs = view_tabs::Tabs {
            plans: &plans,
            sets: &self.snapshot.plan_sets,
            open: self.board.open(),
            views: if has_tabs {
                self.snapshot.views.as_slice()
            } else {
                &[]
            },
            here: &self.snapshot.view_here,
        };
        let (model, row_of_tabs) = view_tabs::split(split.viewport, tabs);
        split.viewport = model;
        if let Some(task) = self.choose_by_attribute(root, host, &mut split.viewport, &theme) {
            tasks.push(task);
        }
        self.snapshot.previewing = self.attribute_preview().is_some();
        // The model sees to its own right button, a plan leaves a click with it to the command line.
        let own = if self.board.open().is_some() {
            Rect::NOTHING
        } else {
            split.viewport
        };
        self.step_back(&ctx, own);
        for (index, rect) in &split.areas {
            let area = self.settings.layout.areas.get(*index).cloned();
            if let Some(area) = area {
                self.area(
                    root,
                    host,
                    &area,
                    (*index, *rect),
                    split.viewport,
                    &mut tasks,
                );
            }
        }
        if let Some(row) = row_of_tabs {
            self.tabs(root, row, has_tabs, &theme, &mut tasks);
        }
        ctx.input_mut(|input| input.events.extend(keys));
        self.leave_plan_if_needed();
        if self.board.open().is_some() {
            tasks.extend(self.plan(root, host, split.viewport, &theme));
        } else {
            let builder = UiBuilder::new()
                .id_salt("viewport")
                .max_rect(split.viewport);
            root.scope_builder(builder, |ui| {
                ui.set_clip_rect(split.viewport);
                viewport(ui);
            });
        }
        for edge in &split.edges {
            self.edge(root, edge, &theme);
        }

        self.overlays(&ctx, host, split.viewport, &theme, &mut tasks);
        let click = self.show_lessons(&ctx, split.viewport, &theme);
        // While it asks for a file, only that question is there.
        if self.waiting.is_none() {
            let requests = self.sheets.show(&ctx, host, &theme, self.settings.language);
            self.energy.show(&ctx, host, self.settings.language);
            tasks.extend(
                requests
                    .into_iter()
                    .map(|request| from(request, Source::Other)),
            );
        }
        // Esc belongs to what lies over the window, also if the bar has seen it first.
        let steps_out = std::mem::take(&mut self.bar.steps_out) && !self.is_busy();
        if std::mem::take(&mut self.bar.cancelled) {
            self.last = Some(texts::COMMAND_CANCELLED.into());
        }
        if steps_out || std::mem::take(&mut self.lists.findings.is_ended) {
            self.stop_check(host);
        }
        self.wrote_elsewhere =
            ctx.text_edit_focused() && ctx.memory(|memory| memory.focused()) != Some(bar::id());
        self.keep_focus(&ctx);
        for task in tasks {
            self.start(host, task);
            ctx.request_repaint();
        }
        if let Some(click) = click {
            self.follow_click(&ctx, host, click);
            ctx.request_repaint();
        }
        if let Some(parts) = self.copied.take() {
            ctx.copy_text(parts);
        }
        if std::mem::take(&mut self.goes_on) {
            self.next_area(&ctx);
        }
        if self.settings.defaults != self.prompt.defaults {
            self.settings.defaults = self.prompt.defaults.clone();
        }
        self.leave_plan_if_needed();
        if self.board.open() != open {
            // What stands there instead has not been drawn yet.
            ctx.request_repaint();
        }
        if self.beside.is_some() || self.board.is_working() {
            ctx.request_repaint_after_secs(0.05);
        }
        self.closing_time(&ctx, host);
        if self.is_busy() {
            self.end_foam();
        }
        self.name_window(&ctx);
        Output {
            invoked: std::mem::take(&mut self.invoked),
            viewport: split.viewport,
            look_at: self.look_at.take(),
            view: self.restored.take(),
            camera: self.restored_camera.take(),
            opened: std::mem::take(&mut self.opened),
            ended: std::mem::take(&mut self.bar.ended),
            taken_back: std::mem::take(&mut self.bar.taken_back),
            point: self.bar.point.take(),
            chosen: self.bar.chosen.take(),
            active: self.carried.take(),
        }
    }

    fn tabs(
        &mut self,
        root: &mut egui::Ui,
        row: Rect,
        has_views: bool,
        theme: &Theme,
        tasks: &mut Vec<Task>,
    ) {
        let plans = self.plans_with_tabs();
        let tabs = view_tabs::Tabs {
            plans: &plans,
            sets: &self.snapshot.plan_sets,
            open: self.board.open(),
            views: if has_views { &self.snapshot.views } else { &[] },
            here: &self.snapshot.view_here,
        };
        let language = self.settings.language;
        let builder = UiBuilder::new().id_salt("tabs of views").max_rect(row);
        let show = |ui: &mut egui::Ui| view_tabs::show(ui, row, tabs, theme, language);
        let clicked = root.scope_builder(builder, show).inner;
        tasks.extend(clicked.into_iter().flat_map(|tab| self.follow_tab(tab)));
    }

    /// An area whose commands do not exist takes no room.
    fn has_content(&self, content: &Content) -> bool {
        match content {
            Content::Tools { groups } => {
                let mut present = self.snapshot.specs.iter().filter_map(ToolGroup::of);
                present.any(|group| groups.contains(&group))
            }
            Content::Defaults => !self.snapshot.has_plan && defaults::has_content(&self.snapshot),
            _ => true,
        }
    }

    fn area(
        &mut self,
        root: &mut egui::Ui,
        host: &dyn CommandHost,
        area: &Area,
        (index, rect): (usize, Rect),
        viewport: Rect,
        tasks: &mut Vec<Task>,
    ) {
        // The system can make the window so small that nothing of it could be read.
        const LEAST: egui::Vec2 = egui::vec2(90.0, 8.0);
        if rect.width() < LEAST.x || rect.height() < LEAST.y {
            return;
        }
        let theme = Theme::of(self.settings.shade);
        let language = self.settings.language;
        let column = area.side.is_column();
        let name = match &area.content {
            // Several tool areas may exist.
            Content::Tools { .. } => format!("tools {index}"),
            other => other.title().en.to_owned(),
        };
        let builder = UiBuilder::new().id_salt(name).max_rect(rect);
        root.scope_builder(builder, |ui| {
            ui.set_clip_rect(rect.intersect(ui.clip_rect()));
            let ground = match area.content {
                Content::Title { .. } | Content::Status => theme.ground,
                _ => theme.panel,
            };
            ui.painter().rect_filled(rect, 0, ground);
            match &area.content {
                Content::Title { commands } => {
                    let mut recent = None;
                    let chosen = title::show(
                        ui,
                        &self.snapshot,
                        &self.settings,
                        commands,
                        &self.switched,
                        &theme,
                        &mut recent,
                    );
                    tasks.extend(chosen.into_iter().flat_map(|spec| self.begin(spec)));
                    match recent {
                        Some(RecentPick::Open(path)) => tasks.push(open_task("file.open", path)),
                        Some(RecentPick::Clear) => self.settings.recent.clear(),
                        None => {}
                    }
                }
                Content::Tools { groups } => {
                    let run = self.prompt.run.as_ref().map(|run| run.spec.id);
                    let activity = self.activity.as_ref().map(|activity| activity.command);
                    let tools = Tools {
                        snapshot: &self.snapshot,
                        groups,
                        area: self.settings.work_area,
                        running: run.or(activity),
                        switched: &self.switched,
                        buttons: self.settings.buttons,
                        theme: &theme,
                        language,
                    };
                    let (chosen, heights) = tools.show(ui, column);
                    tasks.extend(chosen.into_iter().flat_map(|spec| self.begin_button(spec)));
                    if self.tool_heights.get(&index) != Some(&heights) {
                        self.tool_heights.insert(index, heights);
                        ui.request_discard("the tools have another height");
                        // A second pass uses up a repaint that somebody asked for before the first.
                        ui.ctx().request_repaint();
                    }
                }
                Content::Defaults => {
                    let prompt = &mut self.prompt;
                    self.defaults
                        .show(ui, prompt, &self.snapshot, &theme, language);
                }
                Content::CommandBar => {
                    self.prompt.list_below = area.side == Side::Top;
                    let on_plan = self.mouse_on_plan();
                    let view = bar::View {
                        snapshot: &self.snapshot,
                        viewport,
                        activity: self.activity.as_ref(),
                        mouse: on_plan.as_ref().or(self.mouse_hint.as_ref()),
                        strokes: &self.strokes,
                        theme: &theme,
                        language,
                    };
                    let request = self.bar.show(ui, &mut self.prompt, view);
                    tasks.extend(request.map(|request| from(request, Source::Bar)));
                    if let Some(number) = self.bar.copied.take() {
                        let said = |copied: &str| format!("{copied}: {number}");
                        let [en, de] = [Language::English, Language::German]
                            .map(|language| said(crate::texts::COPIED.get(language)));
                        self.last = Some(Message::new(en, de));
                        ui.ctx().copy_text(number);
                    }
                    let run = self.prompt.run.as_ref().map(|run| run.spec.id);
                    if run.is_some() && run == self.lessons.pointed() {
                        // The button was found; now the questions are answered here.
                        widgets::focus_frame(ui.painter(), rect, &theme);
                    }
                    // The word alone opens the dialog or the list, as the button does.
                    let run = self.prompt.run.as_ref().map(|run| run.spec.id);
                    let run = run.filter(|id| {
                        sheets::Tab::of(id).is_some()
                            || *id == MATERIALS
                            || self.taken_over.contains(id)
                    });
                    if let Some(id) = run.filter(|_| self.prompt.is_bare()) {
                        self.prompt.clear();
                        let params = Value::Object(serde_json::Map::new());
                        tasks.push(from(Request { id, params }, Source::Other));
                    }
                    if let Some((job, keys)) =
                        bar::key_list(ui.ctx(), rect, area.side == Side::Top, view)
                    {
                        self.strokes.close();
                        let is_certain = true;
                        let order = Order {
                            job,
                            keys,
                            is_certain,
                        };
                        tasks.extend(self.begin_by_key(order));
                    }
                }
                Content::Inspector if let Some(open) = self.board.open() => {
                    let plans = &self.snapshot.drawings;
                    let plan = plans.iter().find(|plan| plan.id == open);
                    let around = Around {
                        theme: &theme,
                        language,
                    };
                    let acts = self.board.panel(ui, plan, around);
                    tasks.extend(acts.into_iter().flat_map(|act| self.act(act)));
                }
                Content::Inspector => {
                    let inspector = &mut self.inspector;
                    let (snapshot, chosen) = (&self.snapshot, &self.chosen);
                    let changing = &mut self.settings.changing;
                    let held = self.held.as_ref();
                    let changes = inspector.show(
                        ui,
                        (snapshot, held),
                        chosen,
                        changing,
                        column,
                        (&theme, language),
                    );
                    for reason in inspector.missed.drain(..) {
                        self.notices.add(Level::Error, reason);
                    }
                    if let Some(key) = inspector.linked_construction.take() {
                        self.open_construction_form(key);
                    }
                    tasks.extend(changes.into_iter().map(|change| {
                        let source = Source::Inspector(change.edit.map(Box::new));
                        from(change.request, source)
                    }));
                }
                Content::Lists => {
                    let desk = Desk {
                        tab: &mut self.settings.list_tab,
                        choice: &mut self.settings.lists,
                        chosen: &mut self.chosen,
                        usual_stock: self.prompt.usual(CUTTING, "stock"),
                        messages: self.notices.said(),
                    };
                    let lists = &mut self.lists;
                    let done = lists.show(ui, &mut self.snapshot, host, desk, &theme, language);
                    // Also if it was in front before the lesson asks for it.
                    let opened = Told::Opened(self.settings.list_tab);
                    if self.lessons.waits_for(opened) {
                        self.lessons.tell(opened);
                        ui.ctx().request_repaint();
                    }
                    let begun = done.begins.and_then(|id| self.snapshot.spec(id)).copied();
                    let requests = done.requests.into_iter();
                    tasks.extend(requests.map(|request| from(request, Source::Other)));
                    self.look_at = done.look_at.or(self.look_at.take());
                    if let Some(reason) = lists.missed.take() {
                        self.notices.add(Level::Remark, reason);
                    }
                    tasks.extend(begun.into_iter().flat_map(|spec| self.begin(spec)));
                }
                Content::Status => {
                    let view = status::Status {
                        snapshot: &self.snapshot,
                        progress: self.progress,
                        last: self
                            .foam_hint
                            .as_ref()
                            .or(self.last.as_ref())
                            .map(|last| last.get(language)),
                        pointer: self.prompt.pointer,
                        plan: self.board.open().map(|_| self.board.pointer()),
                        switched: &self.switched,
                        theme: &theme,
                        language,
                    };
                    let chosen = view.show(ui);
                    tasks.extend(chosen.into_iter().flat_map(|spec| self.begin(spec)));
                }
            }
        });
    }

    /// The line between an area and what lies further in. Dragging it changes the area's size, a
    /// double click brings back the usual one.
    fn edge(&mut self, ui: &egui::Ui, edge: &Edge, theme: &Theme) {
        let Some(area) = self.settings.layout.areas.get_mut(edge.area) else {
            return;
        };
        let rect = edge.rect;
        let line = match edge.side {
            Side::Left => [rect.right_top(), rect.right_bottom()],
            Side::Right => [rect.left_top(), rect.left_bottom()],
            Side::Top => [rect.left_bottom(), rect.right_bottom()],
            Side::Bottom => [rect.left_top(), rect.right_top()],
        };
        let painter = ui.painter();
        painter.line_segment(line, Stroke::new(stroke::LINE, theme.line));
        let [least, most] = edge.range;
        if least >= most {
            return;
        }
        let grip = Rect::from_two_pos(line[0], line[1]).expand(3.0);
        let id = Id::unique(("frato edge", edge.area, edge.inside));
        let response = ui.interact(grip, id, Sense::DRAG | Sense::CLICK);
        if response.hovered() || response.dragged() {
            painter.line_segment(line, Stroke::new(3.0, theme.outline));
            ui.set_cursor_icon(if edge.side.is_column() {
                CursorIcon::ResizeHorizontal
            } else {
                CursorIcon::ResizeVertical
            });
        }
        let size = if edge.inside {
            &mut area.height
        } else {
            &mut area.size
        };
        if response.double_clicked() {
            let usual = Layout::usual(&area.content, area.side);
            *size = if edge.inside {
                usual.height
            } else {
                usual.size
            };
        } else if response.dragged()
            && let Some(at) = response.interact_pointer_pos()
        {
            let wanted = match edge.side {
                Side::Left => at.x - rect.left(),
                Side::Right => rect.right() - at.x,
                Side::Top => at.y - rect.top(),
                Side::Bottom => rect.bottom() - at.y,
            };
            *size = fit::within(wanted, least, most);
        }
    }

    /// Everything that lies above the areas.
    fn overlays(
        &mut self,
        ctx: &Context,
        host: &dyn CommandHost,
        viewport: Rect,
        theme: &Theme,
        tasks: &mut Vec<Task>,
    ) {
        let language = self.settings.language;
        let bar_on_top = self.settings.layout.side_of(&Content::CommandBar) == Some(Side::Top);
        // The settings say themselves what comes of a change; the message would cover them.
        if let Some(message) = self.dialog.told.take() {
            self.notices.close(&message);
        }
        let answer = self.snapshot.spec(window::ANSWER);
        let keys = answer.and_then(|spec| self.snapshot.shortcut(spec, language));
        let messages = self.snapshot.spec(window::MESSAGES);
        let messages = messages.and_then(|spec| self.snapshot.shortcut(spec, language));
        let place = (!bar_on_top, keys.as_deref(), messages.as_deref());
        let wanted = if self.dialog.open.is_some() {
            None
        } else {
            self.notices.show(ctx, viewport, place, theme, language)
        };
        tasks.extend(wanted.into_iter().flat_map(|act| self.follow(act)));
        // Commands that come from elsewhere end it as well.
        self.is_untouched &= self.snapshot.is_blank() && self.prompt.run.is_none();
        if self.is_untouched
            && self.board.open().is_none()
            && !self.is_busy()
            && !self.lessons.is_running()
            && self.activity.is_none()
            && let Some(spec) = start::show(ctx, viewport, &self.snapshot, theme, language)
        {
            // Whoever changes the language still wants to begin.
            self.is_untouched = spec.id == window::LANGUAGE;
            tasks.extend(self.begin(spec));
        }
        if self.arranging {
            // What is not there cannot be arranged.
            let areas = self.settings.layout.areas.iter().enumerate();
            let shown = areas.filter(|(_, area)| self.has_content(&area.content));
            let shown: Vec<usize> = shown.map(|(index, _)| index).collect();
            let layout = &mut self.settings.layout;
            self.arranging = arrange::show(ctx, layout, &shown, theme, language);
        }
        if self.dialog.open.is_some() {
            let world = World {
                settings: &mut self.settings,
                snapshot: &mut self.snapshot,
                prompt: &mut self.prompt,
                rows: &self.setting_rows,
                host,
                said: self.notices.said().last(),
            };
            let requests = self.dialog.show(ctx, world, theme).into_iter();
            tasks.extend(requests.map(|request| from(request, Source::Other)));
        }
        let palette = &mut self.palette;
        if let Some(hit) = palette.show(ctx, &self.snapshot, theme, language) {
            tasks.extend(self.begin_with(hit.spec, hit.word));
            ctx.memory_mut(|memory| memory.request_focus(bar::id()));
        }
    }
}
