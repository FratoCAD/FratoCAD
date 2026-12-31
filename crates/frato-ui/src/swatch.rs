//! A field that shows a colour. It opens the usual colours, a free choice, and the way back to none.

use egui::{
    Align2, Color32, CursorIcon, Id, Popup, PopupCloseBehavior, Rect, RectAlign, Response, Role,
    Sense, Stroke, StrokeKind, Ui, WidgetInfo, ecolor::Hsva, epaint::Mesh, pos2, vec2,
};
use frato_command::{Language, colour};

use crate::{
    format, texts,
    theme::{self, Theme, size, space, stroke},
    widgets,
};

/// How many colours stand side by side.
const IN_A_ROW: usize = 7;
const SIDE: f32 = 26.0;

/// What the field shows.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Shown<'a> {
    /// For screen readers.
    pub name: &'a str,
    /// `#rrggbb`, or empty for none.
    pub colour: &'a str,
    /// Shown while there is none.
    pub hint: &'a str,
}

/// `Some` if another colour was chosen, as text for a command; the empty one takes it away.
pub(crate) fn field(
    ui: &mut Ui,
    shown: Shown<'_>,
    width: f32,
    theme: &Theme,
    language: Language,
) -> (Response, Option<String>) {
    let (rect, response) = ui.allocate_exact_size(vec2(width, size::FIELD), Sense::click());
    let painter = ui.painter();
    painter.rect_filled(rect, widgets::CORNER, theme.field);
    let edge = if response.hovered() {
        theme.ink
    } else {
        theme.outline
    };
    let edge = Stroke::new(stroke::LINE, edge);
    painter.rect_stroke(rect, widgets::CORNER, edge, StrokeKind::Inside);
    if response.has_focus() {
        widgets::focus_frame(painter, rect, theme);
    }
    let square =
        Rect::from_center_size(pos2(rect.left() + 13.0, rect.center().y), vec2(14.0, 14.0));
    let present = colour::from_hex(shown.colour);
    paint(painter, square, present, theme);
    let words = rect
        .with_min_x(square.right() + space::S)
        .with_max_x(rect.right() - space::S);
    let (text, ink) = match present {
        Some(_) => (format::colour(shown.colour, language), theme.ink),
        None => (shown.hint.to_owned(), theme.ink_quiet),
    };
    let align = Align2::LEFT_CENTER;
    widgets::text_in(painter, words, align, &text, theme::body(), ink);
    let label = format!("{}: {text}", shown.name);
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, &label));
    let response = response.on_hover_cursor(CursorIcon::PointingHand);

    let mut chosen = None;
    let draft = response.id.with("free colour");
    let menu = Popup::menu(&response)
        .align(RectAlign::BOTTOM_START)
        .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
        .show(|ui| {
            chosen = choices(ui, present, draft, theme, language);
            if chosen.is_some() {
                ui.close();
            }
        });
    if menu.is_none() || chosen.is_some() {
        // What was not taken is no colour for the elements that are chosen next.
        ui.data_mut(|data| data.remove_temp::<Hsva>(draft));
    }
    (response, chosen)
}

/// A square of the colour; one with a stroke across it for none.
fn paint(painter: &egui::Painter, square: Rect, rgb: Option<[u8; 3]>, theme: &Theme) {
    let line = Stroke::new(stroke::LINE, theme.outline);
    if let Some([r, g, b]) = rgb {
        painter.rect_filled(square, widgets::CORNER, Color32::from_rgb(r, g, b));
    } else {
        let across = [square.left_bottom(), square.right_top()];
        painter.line_segment(across, line);
    }
    painter.rect_stroke(square, widgets::CORNER, line, StrokeKind::Inside);
}

fn choices(
    ui: &mut Ui,
    present: Option<[u8; 3]>,
    draft: Id,
    theme: &Theme,
    language: Language,
) -> Option<String> {
    let mut chosen = None;
    ui.spacing_mut().item_spacing = vec2(space::S, space::S);
    for row in colour::COLOURS.chunks(IN_A_ROW) {
        ui.horizontal(|ui| {
            for entry in row {
                let (rect, response) = ui.allocate_exact_size(vec2(SIDE, SIDE), Sense::click());
                paint(ui.painter(), rect.shrink(3.0), Some(entry.rgb), theme);
                if response.hovered() || response.has_focus() || present == Some(entry.rgb) {
                    widgets::focus_frame(ui.painter(), rect, theme);
                }
                let name = entry.name.get(language);
                response.widget_info(|| WidgetInfo::labeled(Role::Button, true, name));
                let response = response.on_hover_cursor(CursorIcon::PointingHand);
                if response.on_hover_text(name).clicked() {
                    chosen = Some(colour::to_hex(entry.rgb));
                }
            }
        });
    }
    let none = texts::NO_COLOUR.get(language);
    if widgets::text_button(ui, theme, none, None, false).clicked() {
        chosen = Some(String::new());
    }
    ui.separator();
    // The free choice is kept here until it is taken: a command for each step of the mouse would fill the
    // list of what can be undone.
    let from = present.unwrap_or([0xa0, 0x52, 0x2d]);
    let free = ui.data(|data| data.get_temp(draft));
    let free = pick(ui, free.unwrap_or(Hsva::from_srgb(from)), theme, language);
    ui.data_mut(|data| data.insert_temp(draft, free));
    let take = texts::TAKE_COLOUR.get(language);
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(vec2(SIDE, SIDE), Sense::hover());
        paint(ui.painter(), rect.shrink(3.0), Some(free.to_srgb()), theme);
        if widgets::text_button(ui, theme, take, None, true).clicked() {
            chosen = Some(colour::to_hex(free.to_srgb()));
        }
    });
    chosen
}

/// A strip with all hues and an area with the paler and darker ones of the hue.
fn pick(ui: &mut Ui, from: Hsva, theme: &Theme, language: Language) -> Hsva {
    let wide = IN_A_ROW as f32 * (SIDE + space::S) - space::S;
    let of = |h: f32, s: f32, v: f32| Hsva { h, s, v, a: 1.0 };
    let mut colour = from;
    let label = texts::HUE.get(language);
    let hues = |x: f32, _: f32| of(x, 1.0, 1.0);
    if let Some((x, _)) = plane(ui, vec2(wide, 16.0), (from.h, 0.5), hues, label, theme) {
        // The last hue is the first one again.
        colour.h = x.min(0.999);
    }
    let label = texts::SHADE_OF_HUE.get(language);
    // The numbers follow the light, the eye sees half of it as three quarters.
    let shades = |x: f32, y: f32| of(colour.h, x, (1.0 - y).powi(2));
    let here = (from.s, 1.0 - from.v.max(0.0).sqrt());
    if let Some((x, y)) = plane(ui, vec2(wide, 110.0), here, shades, label, theme) {
        (colour.s, colour.v) = (x, (1.0 - y).powi(2));
    }
    colour
}

/// A rectangle of colours with a ring at the present place, both from 0 to 1 to the right and down. The place
/// that is pressed or dragged to.
fn plane(
    ui: &mut Ui,
    size: egui::Vec2,
    here: (f32, f32),
    colour_at: impl Fn(f32, f32) -> Hsva,
    label: &str,
    theme: &Theme,
) -> Option<(f32, f32)> {
    const STEPS: u16 = 24;
    let (rect, response) = ui.allocate_exact_size(size, Sense::click_and_drag());
    response.widget_info(|| WidgetInfo::labeled(Role::Slider, true, label));
    let part = |step: u16| f32::from(step) / f32::from(STEPS);
    let mut mesh = Mesh::default();
    for row in 0..=STEPS {
        for column in 0..=STEPS {
            let (x, y) = (part(column), part(row));
            let place = rect.lerp_inside(vec2(x, y));
            mesh.colored_vertex(place, Color32::from(colour_at(x, y)));
            if row < STEPS && column < STEPS {
                let wide = u32::from(STEPS) + 1;
                let first = u32::from(row) * wide + u32::from(column);
                mesh.add_triangle(first, first + 1, first + wide);
                mesh.add_triangle(first + 1, first + wide, first + wide + 1);
            }
        }
    }
    let painter = ui.painter_at(rect);
    painter.add(mesh);
    let ring = rect.lerp_inside(vec2(here.0, here.1));
    painter.circle_stroke(ring, 5.0, Stroke::new(3.0, Color32::BLACK));
    painter.circle_stroke(ring, 5.0, Stroke::new(1.0, Color32::WHITE));
    let line = Stroke::new(stroke::LINE, theme.outline);
    painter.rect_stroke(rect, 0, line, StrokeKind::Inside);
    let place = response.interact_pointer_pos()?;
    let inside = (place - rect.min) / rect.size();
    let inside = inside.clamp(egui::Vec2::ZERO, egui::Vec2::splat(1.0));
    Some((inside.x, inside.y))
}
