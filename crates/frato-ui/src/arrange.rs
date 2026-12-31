//! The dialog in which the areas of the window are moved, shown and hidden.

use egui::{
    Align, Context, CursorIcon, Rect, Role, ScrollArea, Sense, Stroke, StrokeKind, Ui, WidgetInfo,
    vec2,
};
use frato_command::Language;

use crate::{
    dialogs, fit,
    icons::Icon,
    layout::{Area, Content, Layout, Side},
    texts,
    theme::{self, Theme, size, space, stroke},
    widgets,
};

/// What somebody did to one area.
enum Change {
    Toggle,
    Put(Side),
    /// Nearer to the edge of the window, or to the model.
    Swap(usize),
    /// Into the column of the area before it, or out of it.
    Share,
}

/// Every change is applied at once, so that it can be seen behind the dialog. Returns false when
/// the dialog is done. `shown` are the areas that have something to show.
pub(crate) fn show(
    ctx: &Context,
    layout: &mut Layout,
    shown: &[usize],
    theme: &Theme,
    language: Language,
) -> bool {
    let mut open = true;
    // The window stays bright, because it is what changes.
    let modal =
        dialogs::modal("frato arrange", theme).backdrop_color(egui::Color32::from_black_alpha(30));
    let response = modal.show(ctx, |ui| {
        let window = ctx.content_rect();
        ui.set_width(fit::up_to(500.0, window.width() - 60.0));
        let title = egui::RichText::new(texts::ARRANGE.get(language))
            .font(theme::strong(theme::text::INPUT))
            .color(theme.ink);
        ui.label(title);
        let hint = egui::RichText::new(texts::ARRANGE_HINT.get(language)).color(theme.ink_quiet);
        ui.add(egui::Label::new(hint).wrap());
        ui.add_space(space::M);

        let mut change = None;
        ScrollArea::vertical()
            .max_height((window.height() - 260.0).max(90.0))
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = space::HAIR;
                for (order, index) in shown.iter().enumerate() {
                    let Some(area) = layout.areas.get(*index) else {
                        continue;
                    };
                    let mate = layout.column_mate(*index);
                    let mate = mate.filter(|mate| shown.contains(mate));
                    let neighbours = Neighbours {
                        before: order.checked_sub(1).and_then(|at| shown.get(at)).copied(),
                        after: shown.get(order + 1).copied(),
                        mate: mate.and_then(|mate| layout.areas.get(mate)),
                    };
                    let row = ui.push_id(index, |ui| row(ui, area, neighbours, theme, language));
                    if let Some(wanted) = row.inner {
                        change = Some((*index, wanted));
                    }
                }
            });
        match change {
            Some((index, Change::Swap(other))) => layout.swap(index, other),
            Some((index, change)) => {
                if let Some(area) = layout.areas.get_mut(index) {
                    match change {
                        Change::Toggle => {
                            area.visible = !area.visible || !area.content.can_hide();
                        }
                        Change::Put(side) => area.put(side),
                        Change::Share => area.below = !area.below,
                        Change::Swap(_) => {}
                    }
                }
            }
            None => {}
        }

        ui.add_space(space::XL);
        ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
            let done = texts::DONE.get(language);
            let done = widgets::text_button(ui, theme, done, Some("Enter"), true);
            if ctx.memory(|memory| memory.focused()).is_none() {
                done.request_focus();
            }
            open = !done.clicked();
            let reset = texts::RESET.get(language);
            if widgets::text_button(ui, theme, reset, None, false).clicked() {
                *layout = Layout::default();
            }
        });
    });
    open && !response.should_close()
}

struct Neighbours<'a> {
    before: Option<usize>,
    after: Option<usize>,
    /// The area whose column this one could share.
    mate: Option<&'a Area>,
}

fn row(
    ui: &mut Ui,
    area: &Area,
    neighbours: Neighbours<'_>,
    theme: &Theme,
    language: Language,
) -> Option<Change> {
    let mut change = None;
    ui.horizontal(|ui| {
        let title = area.content.title().get(language);
        let groups = match &area.content {
            Content::Tools { groups } => {
                let titles = groups.iter().map(|group| group.title().get(language));
                titles.collect::<Vec<_>>().join(", ")
            }
            _ => String::new(),
        };
        ui.scope(|ui| {
            ui.set_width((ui.available_width() - 250.0).max(110.0));
            let can_hide = area.content.can_hide();
            let check = widgets::checkbox(ui, theme, title, Some(area.visible), can_hide);
            if check.clicked() {
                change = Some(Change::Toggle);
            }
            if !groups.is_empty() {
                check.on_hover_text(groups);
            }
        });
        ui.spacing_mut().item_spacing.x = 3.0;
        for side in Side::ALL {
            let possible = area.content.sides().contains(&side);
            let name = format!("{title}: {}", side.title().get(language));
            let look = Miniature {
                part: side_part(side),
                here: area.side == side,
                role: Role::RadioButton,
            };
            if miniature_button(ui, look, possible, &name, theme) {
                change = Some(Change::Put(side));
            }
        }
        ui.add_space(space::S);
        let name = neighbours.mate.map_or_else(String::new, |mate| {
            let mate = mate.content.title().get(language);
            format!("{title}: {} {mate}", texts::BELOW.get(language))
        });
        let look = Miniature {
            part: |window| window.with_min_y(window.center().y + 1.0),
            here: area.below,
            role: Role::CheckBox,
        };
        if miniature_button(ui, look, neighbours.mate.is_some(), &name, theme) {
            change = Some(Change::Share);
        }
        ui.add_space(space::S);
        for (icon, text, other) in [
            (Icon::Up, texts::FURTHER_OUT, neighbours.before),
            (Icon::Down, texts::FURTHER_IN, neighbours.after),
        ] {
            let name = format!("{title}: {}", text.get(language));
            let Some(other) = other else {
                ui.add_space(26.0 + 3.0);
                continue;
            };
            let button = widgets::icon_button(ui, theme, icon, &name, 26.0);
            if button.on_hover_text(text.get(language)).clicked() {
                change = Some(Change::Swap(other));
            }
        }
    });
    change
}

/// A small window, or a small column, with one part filled.
struct Miniature {
    part: fn(Rect) -> Rect,
    here: bool,
    role: Role,
}

fn side_part(side: Side) -> fn(Rect) -> Rect {
    match side {
        Side::Left => |window| window.with_max_x(window.left() + 6.0),
        Side::Right => |window| window.with_min_x(window.right() - 6.0),
        Side::Top => |window| window.with_max_y(window.top() + 5.0),
        Side::Bottom => |window| window.with_min_y(window.bottom() - 5.0),
    }
}

fn miniature_button(
    ui: &mut Ui,
    look: Miniature,
    possible: bool,
    name: &str,
    theme: &Theme,
) -> bool {
    let sense = if possible {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(vec2(30.0, size::BUTTON), sense);
    if !possible {
        return false;
    }
    let painter = ui.painter();
    if look.here {
        painter.rect_filled(rect, widgets::CORNER, theme.selection);
        let bar = rect.with_min_y(rect.bottom() - 2.0);
        painter.rect_filled(bar, 0, theme.selection_mark);
    } else if response.hovered() {
        painter.rect_filled(rect, widgets::CORNER, theme.raised);
    }
    if response.has_focus() {
        widgets::focus_frame(painter, rect, theme);
    }
    let shape = if look.role == Role::CheckBox {
        vec2(9.0, 16.0)
    } else {
        vec2(18.0, 13.0)
    };
    let window = Rect::from_center_size(rect.center(), shape);
    let ink = if look.here {
        theme.ink
    } else {
        theme.ink_quiet
    };
    painter.rect_filled((look.part)(window), 0, ink);
    let outline = Stroke::new(stroke::LINE, ink);
    painter.rect_stroke(window, 1, outline, StrokeKind::Inside);
    response.widget_info(|| WidgetInfo::selected(look.role, true, look.here, name));
    response
        .on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text(name)
        .clicked()
}
