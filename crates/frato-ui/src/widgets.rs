//! Small controls shared by all areas.

use std::sync::Arc;

use egui::{
    Align2, Color32, CornerRadius, CursorIcon, FontId, Galley, Key, Painter, Popup, Pos2, Rect,
    Response, Role, Sense, Stroke, StrokeKind, Ui, WidgetInfo, pos2,
    text::{LayoutJob, TextFormat, TextWrapping},
    vec2,
};
use frato_command::{CommandSpec, Language, Message};

use crate::{
    fit,
    icons::{self, Icon},
    snapshot::Snapshot,
    texts,
    theme::{self, Theme, size, space, stroke},
};

pub(crate) const CORNER: CornerRadius = CornerRadius::same(size::CORNER);

/// One line of text, cut with `…` where the width ends.
pub(crate) fn cut_text(
    painter: &Painter,
    text: &str,
    font: FontId,
    color: Color32,
    width: f32,
) -> Arc<Galley> {
    let line: String = text
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    let mut job = LayoutJob::single_section(line, TextFormat::simple(font, color));
    job.wrap = TextWrapping {
        max_width: width.max(0.0),
        max_rows: 1,
        break_anywhere: true,
        ..TextWrapping::default()
    };
    painter.layout_job(job)
}

/// Draws one line of text inside a rectangle and returns the space it takes.
pub(crate) fn text_in(
    painter: &Painter,
    rect: Rect,
    align: Align2,
    text: &str,
    font: FontId,
    color: Color32,
) -> Rect {
    let galley = cut_text(painter, text, font, color, rect.width());
    let place = align.align_size_within_rect(galley.size(), rect);
    painter.galley(place.min, galley, color);
    place
}

/// The frame around what has the keyboard.
pub(crate) fn focus_frame(painter: &Painter, rect: Rect, theme: &Theme) {
    painter.rect_stroke(
        rect,
        CORNER,
        Stroke::new(stroke::FOCUS, theme.rule_ink),
        StrokeKind::Inside,
    );
}

/// The ground of a selected row: tinted, with a bar at its edge.
pub(crate) fn selected_ground(painter: &Painter, rect: Rect, theme: &Theme) {
    painter.rect_filled(rect, 0, theme.selection);
    let bar = rect.with_max_x(rect.left() + 3.0);
    painter.rect_filled(bar, 0, theme.selection_mark);
}

/// The ground of a button in its present state.
fn button_ground(ui: &Ui, response: &Response, theme: &Theme, fill: Color32) {
    let painter = ui.painter();
    if response.is_pointer_button_down_on() {
        painter.rect_filled(response.rect, CORNER, theme.line);
    } else if response.hovered() {
        painter.rect_filled(response.rect, CORNER, theme.raised);
    } else {
        painter.rect_filled(response.rect, CORNER, fill);
    }
    if response.has_focus() {
        focus_frame(painter, response.rect, theme);
    }
}

pub(crate) fn icon_button(
    ui: &mut Ui,
    theme: &Theme,
    icon: Icon,
    label: &str,
    side: f32,
) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(side, side), Sense::click());
    button_ground(ui, &response, theme, Color32::TRANSPARENT);
    let edge = size::ICON.min(side - space::M);
    icons::paint(
        ui.painter(),
        Rect::from_center_size(rect.center(), vec2(edge, edge)),
        icon,
        theme.ink,
    );
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, label));
    response.on_hover_cursor(CursorIcon::PointingHand)
}

/// A button that stays pressed. The state also shows as a bar below the icon.
pub(crate) fn toggle_button(
    ui: &mut Ui,
    theme: &Theme,
    icon: Icon,
    label: &str,
    on: bool,
) -> Response {
    let side = size::BUTTON;
    let (rect, response) = ui.allocate_exact_size(vec2(side, side), Sense::click());
    button_ground(ui, &response, theme, Color32::TRANSPARENT);
    let color = if on { theme.ink } else { theme.ink_quiet };
    icons::paint(
        ui.painter(),
        Rect::from_center_size(rect.center(), vec2(18.0, 18.0)),
        icon,
        color,
    );
    if on {
        let bar = Rect::from_min_max(
            pos2(rect.left() + 5.0, rect.bottom() - 2.0),
            pos2(rect.right() - 5.0, rect.bottom()),
        );
        ui.painter().rect_filled(bar, 0, theme.ink);
    }
    response.widget_info(|| WidgetInfo::selected(Role::Button, true, on, label));
    response.on_hover_cursor(CursorIcon::PointingHand)
}

/// Small underlined words to click. The name is what is read out, the tip what the pointer shows.
pub(crate) fn link(
    ui: &mut Ui,
    text: &str,
    (name, tip): (&str, &str),
    height: f32,
    theme: &Theme,
) -> bool {
    let words = cut_text(
        ui.painter(),
        text,
        theme::small(),
        theme.ink_quiet,
        f32::INFINITY,
    );
    let desired = vec2(words.size().x + 8.0, height);
    let (rect, response) = ui.allocate_exact_size(desired, Sense::click());
    let place = rect.center() - words.size() / 2.0;
    let line = Stroke::new(stroke::LINE, theme.ink_quiet);
    let below = place.y + words.size().y;
    let across = place.x..=place.x + words.size().x;
    ui.painter().hline(across, below, line);
    ui.painter().galley(place, words, theme.ink_quiet);
    if response.has_focus() {
        focus_frame(ui.painter(), rect, theme);
    }
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, name));
    let response = response.on_hover_cursor(CursorIcon::PointingHand);
    response.on_hover_text(tip).clicked()
}

/// A button with words. The one that Enter presses is filled with the rule's yellow.
pub(crate) fn text_button(
    ui: &mut Ui,
    theme: &Theme,
    label: &str,
    keys: Option<&str>,
    primary: bool,
) -> Response {
    let (fill, ink) = if primary {
        (theme.rule, theme.on_rule)
    } else {
        (theme.raised, theme.ink)
    };
    let font = if primary {
        theme::strong(theme::text::BODY)
    } else {
        theme::body()
    };
    let words = cut_text(ui.painter(), label, font, ink, f32::INFINITY);
    let keys = keys.map(|keys| {
        let color = if primary {
            theme.on_rule
        } else {
            theme.ink_quiet
        };
        cut_text(ui.painter(), keys, theme::small(), color, f32::INFINITY)
    });
    let extra = keys.as_ref().map_or(0.0, |keys| keys.size().x + space::M);
    let desired = vec2(words.size().x + extra + 2.0 * space::L, size::BUTTON);
    let (rect, response) = ui.allocate_exact_size(desired, Sense::click());
    let painter = ui.painter();
    painter.rect_filled(rect, CORNER, fill);
    let edge = if response.hovered() {
        theme.ink
    } else if primary {
        theme.rule
    } else {
        theme.outline
    };
    painter.rect_stroke(
        rect,
        CORNER,
        Stroke::new(stroke::LINE, edge),
        StrokeKind::Inside,
    );
    if response.has_focus() {
        painter.rect_stroke(
            rect.expand(3.0),
            CORNER,
            Stroke::new(stroke::FOCUS, theme.rule_ink),
            StrokeKind::Inside,
        );
    }
    let left = rect.left() + space::L;
    let below_words = left + words.size().x + space::M;
    painter.galley(
        pos2(left, rect.center().y - words.size().y / 2.0),
        words,
        ink,
    );
    if let Some(keys) = keys {
        let top = rect.center().y - keys.size().y / 2.0;
        painter.galley(pos2(below_words, top), keys, ink);
    }
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, label));
    response.on_hover_cursor(CursorIcon::PointingHand)
}

/// A key as a small outlined cap. Returns its right edge.
pub(crate) fn key_cap(
    painter: &Painter,
    left_centre: Pos2,
    keys: &str,
    theme: &Theme,
    ink: Color32,
) -> f32 {
    let galley = cut_text(painter, keys, theme::small(), ink, f32::INFINITY);
    let cap = Rect::from_min_size(
        pos2(left_centre.x, left_centre.y - 9.0),
        vec2(galley.size().x + 10.0, 18.0),
    );
    painter.rect_stroke(
        cap,
        CORNER,
        Stroke::new(stroke::LINE, theme.outline),
        StrokeKind::Inside,
    );
    painter.galley(
        pos2(cap.left() + 5.0, cap.center().y - galley.size().y / 2.0),
        galley,
        ink,
    );
    cap.right()
}

/// Name and keys of a command, for short tooltips.
pub(crate) fn tip_text(spec: &CommandSpec, snapshot: &Snapshot, language: Language) -> String {
    let label = spec.label.get(language);
    match snapshot.shortcut(spec, language) {
        Some(keys) => format!("{label} ({keys})"),
        None => label.to_owned(),
    }
}

/// What stands in the tooltip of a command: name, keys, help, its word, and why it is off.
pub(crate) fn command_tip(
    ui: &mut Ui,
    spec: &CommandSpec,
    title: &str,
    snapshot: &Snapshot,
    blocked: Option<&Message>,
    theme: &Theme,
    language: Language,
) {
    ui.set_max_width(280.0);
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new(title)
                .font(theme::strong(theme::text::BODY))
                .color(theme.ink),
        );
        if let Some(keys) = snapshot.shortcut(spec, language) {
            ui.label(egui::RichText::new(keys).color(theme.ink_quiet));
        }
    });
    ui.label(
        egui::RichText::new(texts::in_quotes(spec.help.get(language), language)).color(theme.ink),
    );
    ui.label(
        egui::RichText::new(format!(
            "{}: {}",
            texts::WORD.get(language),
            spec.word.get(language)
        ))
        .color(theme.ink_quiet),
    );
    if let Some(reason) = blocked {
        ui.add_space(space::HAIR);
        ui.label(
            egui::RichText::new(format!(
                "{} {}",
                texts::NOT_NOW.get(language),
                reason.get(language)
            ))
            .color(theme.error),
        );
    }
}

/// A long list of rows of equal height, of which only the visible ones are drawn.
#[derive(Debug, Default)]
pub(crate) struct Rows {
    offset: f32,
    height: f32,
    reveal: Option<usize>,
}

impl Rows {
    /// Moves the list so far that this row can be seen.
    pub fn reveal(&mut self, row: usize) {
        self.reveal = Some(row);
    }

    /// How many rows fit into the view.
    pub fn page(&self, row_height: f32) -> usize {
        // Positive and small.
        #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let rows = (self.height / row_height).floor().clamp(1.0, 1000.0) as usize;
        rows
    }

    pub fn show(
        &mut self,
        ui: &mut Ui,
        id: &str,
        row_height: f32,
        count: usize,
        mut row: impl FnMut(&mut Ui, usize),
    ) {
        ui.spacing_mut().item_spacing.y = 0.0;
        let mut area = egui::ScrollArea::vertical()
            .id_salt(id)
            .auto_shrink([false, false]);
        if self.height > 0.0
            && let Some(wanted) = self.reveal.take()
        {
            let top = f32::from(u16::try_from(wanted.min(count)).unwrap_or(u16::MAX)) * row_height;
            let least = top + row_height - self.height;
            // Not `clamp`: the view may be lower than one row.
            area = area.vertical_scroll_offset(self.offset.max(least).min(top));
        }
        let shown = area.show_rows(ui, row_height, count, |ui, range| {
            range.for_each(|index| row(ui, index));
        });
        self.offset = shown.state.clamped_offset().y;
        self.height = shown.inner_rect.height();
        if self.reveal.is_some() {
            ui.ctx().request_repaint();
        }
    }
}

/// Text over as many lines as it needs, `left` points in from the edge, with a sign before it.
pub(crate) fn paragraph(
    ui: &mut Ui,
    sign: Option<(Icon, Color32)>,
    text: &str,
    ink: Color32,
    left: f32,
) {
    let width = ui.available_width();
    let indent = left + sign.map_or(0.0, |_| 22.0);
    let galley = wrapped(ui, text, ink, indent);
    let height = galley.size().y.max(16.0);
    let (rect, response) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    if let Some((icon, color)) = sign {
        let square = Rect::from_min_size(rect.min + vec2(left, 0.5), vec2(16.0, 16.0));
        icons::paint(ui.painter(), square, icon, color);
    }
    let place = rect.min + vec2(indent, 0.0);
    ui.painter().galley(place, galley, ink);
    response.widget_info(|| WidgetInfo::labeled(Role::Label, true, text));
}

/// Lines that are not too long to be read.
fn wrapped(ui: &Ui, text: &str, ink: Color32, indent: f32) -> std::sync::Arc<egui::Galley> {
    let room = fit::within(ui.available_width() - indent - space::L, 40.0, 480.0);
    let painter = ui.painter();
    painter.layout(text.to_owned(), theme::body(), ink, room)
}

/// How high [`paragraph`] will be without a sign.
pub(crate) fn paragraph_height(ui: &Ui, text: &str, left: f32) -> f32 {
    let galley = wrapped(ui, text, Color32::PLACEHOLDER, left);
    galley.size().y.max(16.0)
}

/// A plain sentence in an empty area.
pub(crate) fn empty_state(ui: &mut Ui, text: &str, theme: &Theme) {
    ui.add_space(space::L);
    paragraph(ui, None, text, theme.ink_quiet, space::L);
}

/// A box to tick; `None` stands for several different states. Returns true if it was clicked.
/// The square of a checkbox; `None` stands for some on and some off.
pub(crate) fn check(
    painter: &Painter,
    square: Rect,
    state: Option<bool>,
    edge: Color32,
    theme: &Theme,
) {
    painter.rect_filled(square, CORNER, theme.field);
    let edge = Stroke::new(stroke::LINE, edge);
    painter.rect_stroke(square, CORNER, edge, StrokeKind::Inside);
    match state {
        Some(true) => icons::paint(painter, square.shrink(1.0), Icon::Check, theme.ink),
        Some(false) => {}
        None => {
            let dash = Rect::from_center_size(square.center(), vec2(8.0, 2.0));
            painter.rect_filled(dash, 0, theme.ink);
        }
    }
}

pub(crate) fn checkbox(
    ui: &mut Ui,
    theme: &Theme,
    label: &str,
    state: Option<bool>,
    can_change: bool,
) -> Response {
    let (font, ink) = (theme::body(), theme.ink);
    let room = ui.available_width() - 24.0;
    let words = cut_text(ui.painter(), label, font, ink, room);
    let desired = vec2(24.0 + words.size().x, 24.0);
    let sense = if can_change {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(desired, sense);
    let painter = ui.painter();
    let square = Rect::from_center_size(pos2(rect.left() + 8.0, rect.center().y), vec2(16.0, 16.0));
    let ink = if can_change { ink } else { theme.ink_quiet };
    let edge = if response.hovered() && can_change {
        theme.ink
    } else {
        theme.outline
    };
    check(painter, square, state, edge, theme);
    if response.has_focus() {
        focus_frame(painter, rect.expand2(vec2(3.0, 0.0)), theme);
    }
    let place = pos2(
        square.right() + space::M,
        rect.center().y - words.size().y / 2.0,
    );
    painter.galley(place, words, ink);
    response.widget_info(|| {
        let mut info = WidgetInfo::labeled(Role::CheckBox, can_change, label);
        info.selected = state;
        info
    });
    if can_change {
        response.on_hover_cursor(CursorIcon::PointingHand)
    } else {
        response
    }
}

/// What a text field says besides its text.
#[derive(Clone, Copy, Default)]
pub(crate) struct FieldLook<'a> {
    /// For screen readers.
    pub name: &'a str,
    /// Shown while the field is empty.
    pub hint: &'a str,
    pub unit: &'a str,
    pub failed: bool,
}

pub(crate) fn mark_all(ui: &Ui, field: egui::Id, text: &str) {
    if let Some(mut state) = egui::TextEdit::load_state(ui.ctx(), field) {
        let end = egui::text::CCursor::new(text.chars().count());
        let all = egui::text::CCursorRange::two(egui::text::CCursor::new(0), end);
        state.cursor.set_char_range(Some(all));
        state.store(ui.ctx(), field);
    }
}

/// Marks the whole value with the click that goes into the field, so that a number typed then takes its place. The next
/// click sets the cursor, and who drags marks a part.
pub(crate) fn mark_on_click(ui: &Ui, field: &Response, text: &str) {
    let fresh = field.id.with("fresh");
    if field.gained_focus() {
        let by_pointer = ui.input(|input| input.pointer.any_pressed());
        ui.data_mut(|data| data.insert_temp(fresh, by_pointer));
    }
    if field.clicked() || field.drag_stopped() {
        let was_fresh = ui.data_mut(|data| data.remove_temp::<bool>(fresh));
        if field.clicked() && was_fresh == Some(true) {
            mark_all(ui, field.id, text);
        }
    }
}

/// Text that cannot be changed, a `&mut &str`, can still be marked and copied.
pub(crate) fn text_field(
    ui: &mut Ui,
    text: &mut dyn egui::TextBuffer,
    width: f32,
    look: FieldLook<'_>,
    theme: &Theme,
) -> Response {
    // The frame and the unit belong to the field for whoever clicks. No stop for Tab.
    let (rect, frame) = ui.allocate_exact_size(vec2(width, size::FIELD), Sense::CLICK);
    ui.painter().rect_filled(rect, CORNER, theme.field);
    let mut inside = rect.shrink2(vec2(7.0, 2.0));
    if !look.unit.is_empty() {
        let (font, color) = (theme::small(), theme.ink_quiet);
        let align = Align2::RIGHT_CENTER;
        let unit = text_in(ui.painter(), inside, align, look.unit, font, color);
        inside.max.x = unit.left() - space::S;
    }
    let hint = egui::RichText::new(look.hint).color(theme.ink_quiet);
    let edit = egui::TextEdit::singleline(text)
        .id(ui.scope_id().with("field"))
        .text_color(theme.ink)
        .hint_text(hint)
        .frame(egui::Frame::NONE)
        .margin(egui::Margin::ZERO)
        .min_size(inside.size())
        .align(Align2::LEFT_CENTER)
        .char_limit(400)
        .desired_width(f32::INFINITY);
    let builder = egui::UiBuilder::new().max_rect(inside);
    // Not a scope of `ui`: what stands beside the field would begin behind the text and not behind the frame.
    let mut within = ui.new_child(builder);
    // Otherwise the field is as high as a button and its text sits too low.
    within.spacing_mut().interact_size.y = inside.height();
    let response = within.add(edit).accessible_name(look.name);
    if frame.clicked() {
        response.request_focus();
        mark_all(ui, response.id, text.as_str());
    }
    // Who comes with Tab types the next value over the old one, as after a double click.
    // Whoever simply began to type goes on after the first letter.
    let by_key = !ui.input(|input| {
        let is_text = |event: &egui::Event| matches!(event, egui::Event::Text(_));
        input.pointer.any_pressed()
            || input.pointer.any_released()
            || input.events.iter().any(is_text)
    });
    if response.gained_focus() && by_key {
        mark_all(ui, response.id, text.as_str());
    }
    let (width, color) = if response.has_focus() {
        (stroke::FOCUS, theme.rule_ink)
    } else if look.failed {
        (stroke::LINE, theme.error)
    } else {
        (stroke::LINE, theme.outline)
    };
    let line = Stroke::new(width, color);
    ui.painter()
        .rect_stroke(rect, CORNER, line, egui::StrokeKind::Inside);
    response
}

/// How wide [`switch`] is.
pub(crate) const SWITCH: f32 = 72.0;

/// A switch with its state in words beside it. The caller turns it over when it was clicked.
pub(crate) fn switch(
    ui: &mut Ui,
    theme: &Theme,
    name: &str,
    on: bool,
    language: Language,
) -> Response {
    const TRACK: egui::Vec2 = vec2(36.0, 18.0);
    let (rect, response) = ui.allocate_exact_size(vec2(SWITCH, size::FIELD), Sense::click());
    let painter = ui.painter();
    let place = pos2(rect.right() - TRACK.x / 2.0 - 3.0, rect.center().y);
    let track = Rect::from_center_size(place, TRACK);
    let word = if on { texts::ON } else { texts::OFF };
    let words = rect.with_max_x(track.left() - space::S);
    let (align, ink) = (Align2::RIGHT_CENTER, theme.ink_quiet);
    let word = word.get(language);
    text_in(painter, words, align, word, theme::small(), ink);
    let (fill, knob) = if on {
        (theme.selection_mark, theme.panel)
    } else {
        (theme.field, theme.ink_quiet)
    };
    painter.rect_filled(track, 9, fill);
    let edge = match (response.hovered(), on) {
        (true, _) => theme.ink,
        (false, true) => theme.selection_mark,
        (false, false) => theme.outline,
    };
    let edge = Stroke::new(stroke::LINE, edge);
    painter.rect_stroke(track, 9, edge, StrokeKind::Inside);
    let side = if on { 9.0 } else { -9.0 };
    painter.circle_filled(track.center() + vec2(side, 0.0), 6.0, knob);
    if response.has_focus() {
        let edge = Stroke::new(stroke::FOCUS, theme.rule_ink);
        painter.rect_stroke(track.expand(3.0), 12, edge, StrokeKind::Inside);
    }
    response.widget_info(|| WidgetInfo::selected(Role::Switch, true, on, name));
    response.on_hover_cursor(CursorIcon::PointingHand)
}

fn segment(ui: &Ui, label: &str, is_on: bool, theme: &Theme) -> Arc<Galley> {
    let (font, ink) = if is_on {
        (theme::strong(theme::text::BODY), theme.ink)
    } else {
        (theme::body(), theme.ink_quiet)
    };
    cut_text(ui.painter(), label, font, ink, f32::INFINITY)
}

/// How wide [`segments`] will be.
pub(crate) fn segments_width(ui: &Ui, labels: &[&str], theme: &Theme) -> f32 {
    let one = |label: &&str| segment(ui, label, true, theme).size().x + 2.0 * space::L;
    labels.iter().map(one).sum()
}

/// Two or three answers side by side in one frame, of which one counts. Returns the one that was clicked.
pub(crate) fn segments(
    ui: &mut Ui,
    theme: &Theme,
    name: &str,
    labels: &[&str],
    on: Option<usize>,
) -> Option<usize> {
    let mut clicked = None;
    let whole = ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        for (index, label) in labels.iter().enumerate() {
            let is_on = on == Some(index);
            let words = segment(ui, label, is_on, theme);
            let widest = segment(ui, label, true, theme).size().x;
            let wanted = vec2(widest + 2.0 * space::L, size::FIELD);
            let (rect, response) = ui.allocate_exact_size(wanted, Sense::click());
            let painter = ui.painter();
            if is_on {
                painter.rect_filled(rect, CORNER, theme.selection);
                let bar = rect.with_min_y(rect.bottom() - 2.0);
                painter.rect_filled(bar, 0, theme.selection_mark);
            } else if response.hovered() {
                painter.rect_filled(rect, CORNER, theme.raised);
            }
            if index > 0 {
                let line = Stroke::new(stroke::LINE, theme.outline);
                painter.vline(rect.left(), rect.y_range(), line);
            }
            let ink = if is_on { theme.ink } else { theme.ink_quiet };
            painter.galley(rect.center() - words.size() / 2.0, words, ink);
            if response.has_focus() {
                focus_frame(painter, rect, theme);
            }
            let says = format!("{name}: {label}");
            response.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, is_on, &says));
            shown_to_keyboard(ui, &response);
            if response.on_hover_cursor(CursorIcon::PointingHand).clicked() && !is_on {
                clicked = Some(index);
            }
        }
    });
    let edge = Stroke::new(stroke::LINE, theme.outline);
    let rect = whole.response.rect;
    ui.painter()
        .rect_stroke(rect, CORNER, edge, StrokeKind::Inside);
    clicked
}

/// Scrolls to what somebody has reached with Tab or an arrow.
pub(crate) fn shown_to_keyboard(ui: &Ui, response: &Response) {
    let by_key = !ui.input(|input| input.pointer.any_pressed() || input.pointer.any_released());
    if response.gained_focus() && by_key {
        response.scroll_to_me(None);
    }
}

/// A field that opens a list, for more answers than stand side by side. Returns the one that was clicked.
pub(crate) fn dropdown(
    ui: &mut Ui,
    theme: &Theme,
    name: &str,
    labels: &[&str],
    on: Option<usize>,
    width: f32,
) -> Option<usize> {
    let (rect, response) = ui.allocate_exact_size(vec2(width, size::FIELD), Sense::click());
    let is_open = Popup::is_id_open(ui.ctx(), Popup::default_response_id(&response));
    let painter = ui.painter();
    let is_lit = response.hovered() || is_open;
    let (fill, edge) = if is_lit {
        (theme.raised, theme.ink)
    } else {
        (theme.field, theme.outline)
    };
    painter.rect_filled(rect, CORNER, fill);
    let edge = Stroke::new(stroke::LINE, edge);
    painter.rect_stroke(rect, CORNER, edge, StrokeKind::Inside);
    if response.has_focus() {
        focus_frame(painter, rect, theme);
    }
    let sign = pos2(rect.right() - 13.0, rect.center().y);
    let sign = Rect::from_center_size(sign, vec2(12.0, 12.0));
    icons::paint(painter, sign, Icon::Down, theme.ink);
    let label = on.and_then(|on| labels.get(on)).copied().unwrap_or("–");
    let words = rect
        .with_min_x(rect.left() + space::M)
        .with_max_x(sign.left() - space::S);
    let align = Align2::LEFT_CENTER;
    text_in(painter, words, align, label, theme::body(), theme.ink);
    let says = format!("{name}: {label}");
    response.widget_info(|| WidgetInfo::labeled(Role::ComboBox, true, &says));
    shown_to_keyboard(ui, &response);
    let response = response.on_hover_cursor(CursorIcon::PointingHand);
    let mut clicked = None;
    Popup::menu(&response).show(|ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        for (index, label) in labels.iter().enumerate() {
            let is_on = on == Some(index);
            let wanted = vec2(width - 12.0, size::BUTTON);
            let (rect, response) = ui.allocate_exact_size(wanted, Sense::click());
            let painter = ui.painter();
            if is_on {
                selected_ground(painter, rect, theme);
            } else if response.hovered() {
                painter.rect_filled(rect, CORNER, theme.raised);
            }
            if response.has_focus() {
                focus_frame(painter, rect, theme);
            }
            let words = rect.shrink2(vec2(space::M, 0.0));
            text_in(painter, words, align, label, theme::body(), theme.ink);
            response.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, is_on, *label));
            if response.clicked() {
                clicked = Some(index);
                ui.close();
            }
        }
    });
    clicked.filter(|index| on != Some(*index))
}

/// A slider in whole steps. The arrows move it as well. Returns the new value.
pub(crate) fn slider(
    ui: &mut Ui,
    theme: &Theme,
    name: &str,
    value: f64,
    (low, high, step): (f64, f64, f64),
    width: f32,
) -> Option<f64> {
    const KNOB: f32 = 7.0;
    let sense = Sense::click_and_drag();
    let (rect, response) = ui.allocate_exact_size(vec2(width, size::FIELD), sense);
    let span = (high - low).max(f64::EPSILON);
    let track = rect.shrink2(vec2(KNOB + 2.0, 0.0));
    let mut wanted = value;
    if let Some(at) = response.interact_pointer_pos() {
        let share = f64::from((at.x - track.left()) / track.width().max(1.0));
        wanted = low + share * span;
    }
    if response.has_focus() {
        let filter = egui::EventFilter {
            horizontal_arrows: true,
            ..egui::EventFilter::default()
        };
        ui.memory_mut(|memory| memory.set_focus_lock_filter(response.id, filter));
        let presses = |key| ui.input(|input| input.num_presses(key));
        for _ in 0..presses(Key::ArrowRight) {
            wanted += step;
        }
        for _ in 0..presses(Key::ArrowLeft) {
            wanted -= step;
        }
    }
    let wanted = wanted.round().max(low).min(high);
    let share = ((wanted - low) / span) as f32;
    let knob = pos2(track.left() + share * track.width(), rect.center().y);
    let painter = ui.painter();
    let line = |from: f32, to: f32, color| {
        let bar = Rect::from_min_max(pos2(from, knob.y - 2.0), pos2(to, knob.y + 2.0));
        painter.rect_filled(bar, 2, color);
    };
    line(track.left(), track.right(), theme.outline);
    line(track.left(), knob.x, theme.selection_mark);
    painter.circle_filled(knob, KNOB, theme.panel);
    let edge = if response.hovered() || response.dragged() {
        theme.ink
    } else {
        theme.selection_mark
    };
    painter.circle_stroke(knob, KNOB, Stroke::new(stroke::FOCUS, edge));
    if response.has_focus() {
        focus_frame(painter, rect, theme);
    }
    response.widget_info(|| WidgetInfo::slider(true, wanted, name));
    shown_to_keyboard(ui, &response);
    response.on_hover_cursor(CursorIcon::PointingHand);
    ((wanted - value).abs() > 0.5 * step.min(1.0)).then_some(wanted)
}

/// One of several answers. Returns true if it was clicked.
pub(crate) fn choice(ui: &mut Ui, label: &str, is_on: bool, role: Role, theme: &Theme) -> bool {
    let font = if is_on {
        theme::strong(theme::text::BODY)
    } else {
        theme::body()
    };
    let ink = if is_on { theme.ink } else { theme.ink_quiet };
    let words = cut_text(ui.painter(), label, font, ink, f32::INFINITY);
    let wanted = vec2(words.size().x + 2.0 * space::L, size::BUTTON);
    let (rect, response) = ui.allocate_exact_size(wanted, Sense::click());
    let painter = ui.painter();
    if is_on {
        painter.rect_filled(rect, CORNER, theme.selection);
        let bar = rect.with_min_y(rect.bottom() - 2.0);
        painter.rect_filled(bar, 0, theme.selection_mark);
    } else if response.hovered() {
        painter.rect_filled(rect, CORNER, theme.raised);
    }
    if response.has_focus() {
        focus_frame(painter, rect, theme);
    }
    let place = pos2(
        rect.left() + space::L,
        rect.center().y - words.size().y / 2.0,
    );
    painter.galley(place, words, ink);
    response.widget_info(|| WidgetInfo::selected(role, true, is_on, label));
    response.on_hover_cursor(CursorIcon::PointingHand).clicked() && !is_on
}
