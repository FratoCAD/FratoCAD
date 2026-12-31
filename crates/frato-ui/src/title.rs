use std::path::Path;

use egui::{Align, Align2, CursorIcon, Layout, Rect, Role, Sense, Ui, WidgetInfo, pos2, vec2};
use frato_command::{CommandSpec, Language, Text};

use crate::{
    comfort::{self, RecentPick},
    icons::{self, Icon},
    layout::Content,
    snapshot::Snapshot,
    texts,
    theme::{self, Theme, size, space},
    tools,
    ui::Settings,
    widgets, window,
};

const HELP: Text = Text::new("Help", "Hilfe");
const AGENTS: Text = Text::new("Agents may work here", "Agenten dürfen hier arbeiten");
/// What stands behind the button for help. What only an offered version needs is on its message.
const HELPS: [&str; 7] = [
    window::MANUAL,
    window::LESSONS,
    window::EXAMPLE,
    window::AGENTS,
    "help.versions",
    "help.news",
    "help.about",
];

/// What the drawing is called without folder and ending. One that has no file yet is called after the
/// file it came from.
pub(crate) fn drawing_name(snapshot: &Snapshot, language: Language) -> String {
    let path = snapshot.document.path.as_ref().or(snapshot.origin.as_ref());
    path.and_then(|path| path.file_stem()).map_or_else(
        || texts::UNTITLED.get(language).to_owned(),
        |name| name.to_string_lossy().into_owned(),
    )
}

/// The name of the drawing's file, or what the drawing is called if it has none.
pub(crate) fn file_name(snapshot: &Snapshot, language: Language) -> String {
    let path = snapshot.document.path.as_deref();
    path.and_then(|path| path.file_name()).map_or_else(
        || drawing_name(snapshot, language),
        |name| name.to_string_lossy().into_owned(),
    )
}

/// What stands in the title: the file, or the drawing's name and the file it came from.
pub(crate) fn full_name(snapshot: &Snapshot, language: Language) -> String {
    let name = file_name(snapshot, language);
    let origin = snapshot.origin.as_deref().and_then(Path::file_name);
    match origin.filter(|_| snapshot.document.path.is_none()) {
        Some(origin) => format!(
            "{name} · {} {}",
            texts::COMES_FROM.get(language),
            origin.to_string_lossy()
        ),
        None => name,
    }
}

/// File commands, the file's name, and what belongs to the window. Returns the command clicked.
pub(crate) fn show(
    ui: &mut Ui,
    snapshot: &Snapshot,
    settings: &Settings,
    commands: &[String],
    switched: &[&'static str],
    theme: &Theme,
    recent: &mut Option<RecentPick>,
) -> Option<CommandSpec> {
    let language = settings.language;
    let mut chosen = None;
    ui.spacing_mut().item_spacing.x = space::HAIR;
    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
        ui.add_space(space::S);
        let mut last_group = None;
        for spec in commands.iter().filter_map(|id| snapshot.spec(id)) {
            if last_group.is_some_and(|group| group != spec.group) {
                divider(ui, theme);
            }
            last_group = Some(spec.group);
            chosen = command_button(ui, snapshot, spec, theme, language).or(chosen);
            if spec.id == "file.open" {
                let list = comfort::recent_menu(ui, theme, &settings.recent, language);
                *recent = list.or(recent.take());
            }
        }
        divider(ui, theme);

        let rest = ui.available_rect_before_wrap();
        let builder = egui::UiBuilder::new()
            .max_rect(rest)
            .layout(Layout::right_to_left(Align::Center));
        let right = ui.scope_builder(builder, |ui| {
            right_side(ui, snapshot, settings, switched, theme)
        });
        chosen = right.inner.or(chosen);
        let left_over = rest.with_max_x(right.response.rect.left().max(rest.left()));
        name(ui, left_over, snapshot, theme, language);
    });
    chosen
}

fn name(ui: &Ui, space: Rect, snapshot: &Snapshot, theme: &Theme, language: Language) {
    let name = full_name(snapshot, language);
    let modified = snapshot.document.modified;
    let mark = if modified {
        texts::UNSAVED.get(language)
    } else {
        ""
    };
    let space = space.with_min_x((space.left() + space::S).min(space.right()));
    let painter = ui.painter_at(space);
    let mark_width = if modified { 116.0 } else { 0.0 };
    let place = widgets::text_in(
        &painter,
        space.with_max_x((space.right() - mark_width).max(space.left())),
        Align2::LEFT_CENTER,
        &name,
        theme::strong(theme::text::TITLE),
        theme.ink,
    );
    if modified {
        let dot = pos2(place.right() + 14.0, space.center().y + 0.5);
        let edge = egui::Stroke::new(theme::stroke::LINE, theme.rule_ink);
        painter.circle(dot, 4.0, theme.rule, edge);
        widgets::text_in(
            &painter,
            space.with_min_x(dot.x + 9.0),
            Align2::LEFT_CENTER,
            mark,
            theme::body(),
            theme.ink_quiet,
        );
    }
    let response = ui.interact(space, ui.scope_id().with("file name"), Sense::hover());
    let spoken = if modified {
        format!("{name}, {mark}")
    } else {
        name
    };
    response.widget_info(|| WidgetInfo::labeled(Role::Label, true, &spoken));
    if let Some(path) = snapshot.document.path.as_ref().or(snapshot.origin.as_ref()) {
        response.on_hover_text(path.display().to_string());
    }
}

fn right_side(
    ui: &mut Ui,
    snapshot: &Snapshot,
    settings: &Settings,
    switched: &[&'static str],
    theme: &Theme,
) -> Option<CommandSpec> {
    let language = settings.language;
    let switch = |ui: &mut Ui, id: &str, icon: Icon, label: Text, on: bool| {
        let spec = snapshot.spec(id)?;
        let label = label.get(language);
        let response = widgets::toggle_button(ui, theme, icon, label, on);
        let response = response.on_hover_text(widgets::tip_text(spec, snapshot, language));
        response.clicked().then_some(*spec)
    };
    let sees = |content| settings.layout.is_visible(&content);
    let mut chosen = None;
    // From the right to the left.
    ui.add_space(space::S);
    if let Some(spec) = snapshot.spec(window::SETTINGS) {
        chosen = command_button(ui, snapshot, spec, theme, language);
    }
    let (icon, on) = (Icon::SidePanel, sees(Content::Inspector));
    chosen = switch(ui, window::INSPECTOR, icon, texts::PROPERTIES, on).or(chosen);
    let (icon, on) = (Icon::LowerPanel, sees(Content::Lists));
    chosen = switch(ui, window::LISTS, icon, texts::LISTS, on).or(chosen);
    chosen = help_menu(ui, snapshot, theme, language).or(chosen);
    // Whoever lets agents work here has to see it.
    if switched.contains(&window::AGENTS) {
        chosen = switch(ui, window::AGENTS, Icon::Agents, AGENTS, true).or(chosen);
    }
    ui.add_space(space::M);
    chosen = find_field(ui, snapshot, theme, language).or(chosen);
    ui.add_space(space::M);
    chosen
}

/// The manual, the lessons, the example, the access for agents and what the program says about itself.
fn help_menu(
    ui: &mut Ui,
    snapshot: &Snapshot,
    theme: &Theme,
    language: Language,
) -> Option<CommandSpec> {
    let own = HELPS.iter().filter_map(|id| snapshot.spec(id));
    let own: Vec<&CommandSpec> = own.collect();
    let is_pointed = own.iter().any(|spec| snapshot.pointed == Some(spec.id));
    let label = HELP.get(language);
    let response = comfort::chevron(ui, theme, Some(Icon::Manual), label);
    if is_pointed {
        widgets::focus_frame(ui.painter(), response.rect, theme);
    }
    let mut chosen = None;
    egui::Popup::menu(&response)
        .align(egui::RectAlign::BOTTOM_END)
        .show(|ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            for spec in own {
                if tools::entry(ui, spec, snapshot, theme, language) {
                    chosen = Some(*spec);
                }
            }
        });
    chosen
}

/// Looks like a field, opens the palette.
fn find_field(
    ui: &mut Ui,
    snapshot: &Snapshot,
    theme: &Theme,
    language: Language,
) -> Option<CommandSpec> {
    let spec = snapshot.spec(window::PALETTE)?;
    let roomy = ui.available_width() > 500.0;
    let width = if roomy { 208.0 } else { size::BUTTON };
    let (rect, response) = ui.allocate_exact_size(vec2(width, size::BUTTON - 2.0), Sense::click());
    let painter = ui.painter();
    let label = spec.label.get(language);
    painter.rect_filled(rect, widgets::CORNER, theme.field);
    let edge = if response.hovered() {
        theme.ink
    } else {
        theme.outline
    };
    painter.rect_stroke(
        rect,
        widgets::CORNER,
        egui::Stroke::new(theme::stroke::LINE, edge),
        egui::StrokeKind::Inside,
    );
    if response.has_focus() {
        widgets::focus_frame(painter, rect, theme);
    }
    let lens = Rect::from_center_size(pos2(rect.left() + 13.0, rect.center().y), vec2(14.0, 14.0));
    icons::paint(painter, lens, Icon::Search, theme.ink_quiet);
    if roomy {
        let inside = rect
            .with_min_x(lens.right() + space::M)
            .with_max_x(rect.right() - space::M);
        widgets::text_in(
            painter,
            inside,
            Align2::LEFT_CENTER,
            label,
            theme::body(),
            theme.ink_quiet,
        );
        if let Some(keys) = snapshot.shortcut(spec, language) {
            widgets::text_in(
                painter,
                inside,
                Align2::RIGHT_CENTER,
                &keys,
                theme::small(),
                theme.ink_quiet,
            );
        }
    }
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, label));
    let clicked = response
        .on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text(widgets::tip_text(spec, snapshot, language))
        .clicked();
    clicked.then_some(*spec)
}

fn divider(ui: &mut Ui, theme: &Theme) {
    let (rect, _) = ui.allocate_exact_size(vec2(13.0, size::BUTTON), Sense::hover());
    ui.painter().vline(
        rect.center().x,
        rect.shrink2(vec2(0.0, 5.0)).y_range(),
        egui::Stroke::new(theme::stroke::LINE, theme.line),
    );
}

fn command_button(
    ui: &mut Ui,
    snapshot: &Snapshot,
    spec: &CommandSpec,
    theme: &Theme,
    language: Language,
) -> Option<CommandSpec> {
    let blocked = snapshot.blocked(spec);
    let step = match spec.id {
        "edit.undo" => snapshot.document.undo.as_ref(),
        "edit.redo" => snapshot.document.redo.as_ref(),
        _ => None,
    };
    let label = texts::step(spec.label, step, language);
    let icon = Icon::of(spec.id, spec.word.get(language));
    let (rect, response) =
        ui.allocate_exact_size(vec2(size::BUTTON + 2.0, size::BUTTON), Sense::click());
    let painter = ui.painter();
    if response.hovered() && blocked.is_none() {
        painter.rect_filled(rect, widgets::CORNER, theme.raised);
    }
    if response.has_focus() || snapshot.pointed == Some(spec.id) {
        widgets::focus_frame(painter, rect, theme);
    }
    let color = if blocked.is_some() {
        theme.ink_quiet.gamma_multiply(0.6)
    } else {
        theme.ink
    };
    let square = Rect::from_center_size(rect.center(), vec2(18.0, 18.0));
    icons::paint(painter, square, icon, color);
    response.widget_info(|| WidgetInfo::labeled(Role::Button, blocked.is_none(), &label));
    let clicked = response.clicked() && blocked.is_none();
    response.on_hover_ui(|ui| {
        widgets::command_tip(ui, spec, &label, snapshot, blocked, theme, language);
    });
    clicked.then_some(*spec)
}
