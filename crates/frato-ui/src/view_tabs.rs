//! What can stand in the place of the model, as tabs in a row below it: the model, the plans of the drawing, and the
//! saved views, which show the model again as it was.

use std::borrow::Cow;

use egui::{
    Align2, CursorIcon, Key, Modifiers, Popup, PopupCloseBehavior, Rect, Response, Role, Sense,
    SetOpenCommand, Stroke, Ui, Vec2, WidgetInfo, pos2, vec2,
};
use frato_command::{DrawingView, Language, PlanSetView, SavedViewView, Text};

use crate::{
    icons::{self, Icon},
    texts,
    theme::{self, Theme, size, space},
    widgets::{self, CORNER, cut_text, focus_frame, text_in},
};

/// The height of the row.
const HEIGHT: f32 = size::BUTTON + 2.0 * space::HAIR;
/// The model keeps at least this height, or a row with nothing but views stays away.
const LEAST_MODEL: f32 = 160.0;
/// The widest name.
const WIDEST: f32 = 200.0;
/// How much room the count of the others needs.
const COUNT: f32 = 56.0;
/// The sign before the name of a plan.
const SIGN: f32 = 16.0;

pub(crate) const MODEL: Text = Text::new("Model", "Modell");
const NEW_PLAN: Text = Text::new("New plan …", "Neuer Plan …");
const OTHERS: Text = Text::new(
    "All plans and saved views in the list",
    "Alle Pläne und gemerkten Ansichten in der Liste",
);
pub(crate) const NAME: Text = Text::new("Name of the plan", "Name des Plans");
const RENAME: Text = Text::new("Rename", "Umbenennen");
const WRITE_FIRST: Text = Text::new(
    "Write another name above first.",
    "Erst oben einen anderen Namen schreiben.",
);
pub(crate) const COPY: Text = Text::new("Copy", "Kopieren");
pub(crate) const PRINT: Text = Text::new("Print …", "Drucken …");
const PRINT_SHEET: Text = Text::new("Print this sheet …", "Dieses Blatt drucken …");
const PRINT_SET: Text = Text::new("Print plan set …", "Plansatz drucken …");
const DELETE: Text = Text::new("Delete", "Löschen");
const KEEP_AGAIN: Text = Text::new("Save as it is now", "Neu merken");
const CLOSE: Text = Text::new("Close the tab", "Reiter schließen");

/// What was clicked.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Clicked {
    Model,
    Plan(u64),
    NewPlan,
    Rename(u64, String),
    /// The id of a command that only needs to know which plan.
    Do(&'static str, u64),
    PrintSet(u64),
    /// Takes the tab of a sheet of a plan set away. The sheet stays.
    Close(u64),
    View(String),
    RenameView(String, String),
    /// The id of a command that only needs to know which view.
    DoView(&'static str, String),
    /// The count of those without room. Plans are among them.
    Others(bool),
}

/// What there is to go to.
#[derive(Clone, Copy)]
pub(crate) struct Tabs<'a> {
    /// Those that have a tab, in the order of the tabs.
    pub plans: &'a [&'a DrawingView],
    pub sets: &'a [PlanSetView],
    /// The plan that is open.
    pub open: Option<u64>,
    pub views: &'a [SavedViewView],
    /// The view that was restored or saved last.
    pub here: &'a str,
}

/// One tab as it will stand in the row.
struct Tab<'a> {
    what: Clicked,
    name: Cow<'a, str>,
    /// The commands of its menu are about it.
    plan: Option<&'a DrawingView>,
    set: Option<u64>,
    is_here: bool,
}

impl<'a> Tabs<'a> {
    fn all(self, language: Language) -> Vec<Tab<'a>> {
        let has_plans = !self.plans.is_empty();
        let here = self.here.to_lowercase();
        let is_view =
            |view: &SavedViewView| self.open.is_none() && view.name.to_lowercase() == here;
        let model = has_plans.then(|| Tab {
            what: Clicked::Model,
            name: MODEL.get(language).into(),
            plan: None,
            set: None,
            is_here: self.open.is_none() && !self.views.iter().any(is_view),
        });
        let plans = self.plans.iter().map(|plan| Tab {
            what: Clicked::Plan(plan.id),
            name: name_of(plan),
            plan: Some(plan),
            set: self
                .sets
                .iter()
                .find(|set| set.plans.contains(&plan.id))
                .map(|set| set.id),
            is_here: self.open == Some(plan.id),
        });
        let views = self.views.iter().map(|view| Tab {
            what: Clicked::View(view.name.clone()),
            name: view.name.as_str().into(),
            plan: None,
            set: None,
            is_here: is_view(view),
        });
        model.into_iter().chain(plans).chain(views).collect()
    }
}

/// What the tab of a plan says: a sheet of a set has its place in it before its name.
fn name_of(plan: &DrawingView) -> Cow<'_, str> {
    match plan.place {
        Some([at, count]) => format!("{at}/{count} {}", plan.name).into(),
        None => plan.name.as_str().into(),
    }
}

/// Whether it is a sheet of a plan set. These have a tab only while they are open.
pub(crate) fn is_in_set(plan: &DrawingView) -> bool {
    plan.place.is_some() || plan.asleep.is_some()
}

/// The place of the model and that of the row below it, if there is anything to show in it.
pub(crate) fn split(whole: Rect, tabs: Tabs<'_>) -> (Rect, Option<Rect>) {
    let least = match (tabs.plans.is_empty(), tabs.views.is_empty()) {
        // Whoever has a plan open finds no other way back.
        (false, _) => 2.0 * HEIGHT,
        (true, false) => LEAST_MODEL + HEIGHT,
        (true, true) => f32::INFINITY,
    };
    if whole.height() < least {
        return (whole, None);
    }
    let (model, row) = whole.split_top_bottom_at_y(whole.bottom() - HEIGHT);
    (model, Some(row))
}

/// Which tabs have room: those from the left as long as there is some, and always the one that is shown.
fn fitting(widths: &[f32], shown: Option<usize>, room: f32) -> Vec<bool> {
    let whole: f32 = widths.iter().sum();
    if whole <= room {
        return vec![true; widths.len()];
    }
    let room = room - COUNT;
    let own = shown.and_then(|shown| widths.get(shown)).copied();
    let mut left = room - own.unwrap_or_default();
    let mut is_full = false;
    let fits = widths.iter().enumerate().map(|(index, width)| {
        if shown == Some(index) {
            return true;
        }
        is_full |= *width > left;
        if !is_full {
            left -= width;
        }
        !is_full
    });
    fits.collect()
}

/// Draws the row.
pub(crate) fn show(
    ui: &mut Ui,
    row: Rect,
    tabs: Tabs<'_>,
    theme: &Theme,
    language: Language,
) -> Option<Clicked> {
    ui.painter().rect_filled(row, 0, theme.panel);
    ui.painter()
        .hline(row.x_range(), row.top() + 0.5, Stroke::new(1.0, theme.line));
    let all = tabs.all(language);
    let words = all.iter().map(|tab| {
        let (font, ink) = if tab.is_here {
            (theme::strong(theme::text::BODY), theme.ink)
        } else {
            (theme::body(), theme.ink_quiet)
        };
        (cut_text(ui.painter(), &tab.name, font, ink, WIDEST), ink)
    });
    let words: Vec<_> = words.collect();
    let widths = all.iter().zip(&words).map(|(tab, (words, _))| {
        let sign = if tab.plan.is_some() {
            SIGN + space::S
        } else {
            0.0
        };
        words.size().x + sign + 2.0 * space::L + space::HAIR
    });
    let widths: Vec<f32> = widths.collect();
    let last_plan = all.iter().rposition(|tab| tab.plan.is_some());
    let plus = if last_plan.is_some() {
        size::BUTTON + space::S
    } else {
        0.0
    };
    let room = row.width() - 2.0 * space::S - plus;
    let shown = all.iter().position(|tab| tab.is_here);
    let fits = fitting(&widths, shown, room);

    let mut clicked = None;
    let mut left = row.left() + space::S;
    let place = |left: f32, width: f32| {
        Rect::from_min_size(
            pos2(left, row.top() + space::HAIR),
            vec2(width, size::BUTTON),
        )
    };
    let (mut others, mut has_plans) = (0, false);
    let tabs = all.iter().zip(words).zip(widths.iter().zip(fits));
    for (index, ((tab, (words, ink)), (width, fits))) in tabs.enumerate() {
        if fits {
            let place = place(left, width - space::HAIR);
            left += width;
            let is_cut = words.elided;
            let response = button(ui, place, index, tab.is_here, theme);
            let mut from = place.left() + space::L;
            if tab.plan.is_some() {
                let centre = pos2(from + SIGN / 2.0, place.center().y);
                let square = Rect::from_center_size(centre, Vec2::splat(SIGN));
                icons::paint(ui.painter(), square, Icon::Drawing, ink);
                from += SIGN + space::S;
            }
            let top = place.center().y - words.size().y / 2.0;
            ui.painter().galley(pos2(from, top), words, ink);
            response.widget_info(|| {
                WidgetInfo::selected(Role::RadioButton, true, tab.is_here, &tab.name)
            });
            if response.clicked() {
                clicked = Some(tab.what.clone());
            }
            if tab.plan.is_some_and(is_in_set) && response.middle_clicked() {
                clicked = tab.plan.map(|plan| Clicked::Close(plan.id));
            }
            clicked = menu(&response, tab, theme, language).or(clicked);
            if is_cut {
                response.on_hover_text(tab.name.as_ref());
            }
        } else {
            others += 1;
            has_plans |= tab.plan.is_some();
        }
        if Some(index) == last_plan {
            let place = place(left, size::BUTTON);
            left += size::BUTTON + space::S;
            let response = button(ui, place, all.len() + 1, false, theme);
            let label = NEW_PLAN.get(language);
            let align = Align2::CENTER_CENTER;
            text_in(
                ui.painter(),
                place,
                align,
                "+",
                theme::strong(15.0),
                theme.ink_quiet,
            );
            response.widget_info(|| WidgetInfo::labeled(Role::Button, true, label));
            if response.clicked() {
                clicked = Some(Clicked::NewPlan);
            }
            response.on_hover_text(label);
        }
    }
    if others > 0 {
        let place = place(left, COUNT - space::S);
        let response = button(ui, place, all.len(), false, theme);
        let label = format!("+ {others}");
        let (align, font) = (Align2::CENTER_CENTER, theme::body());
        text_in(ui.painter(), place, align, &label, font, theme.ink_quiet);
        let hint = if last_plan.is_some() {
            OTHERS
        } else {
            texts::MORE_VIEWS
        };
        let hint = hint.get(language);
        response.widget_info(|| WidgetInfo::labeled(Role::Button, true, hint));
        if response.clicked() {
            clicked = Some(Clicked::Others(has_plans));
        }
        response.on_hover_text(hint);
    }
    clicked
}

/// What a right click on the tab of a plan or a saved view offers.
fn menu(tab: &Response, of: &Tab<'_>, theme: &Theme, language: Language) -> Option<Clicked> {
    let look = (theme, language);
    let word = |label: Text| label.get(language).to_owned();
    let Some(plan) = of.plan else {
        let Clicked::View(name) = &of.what else {
            return None;
        };
        let ways = [(KEEP_AGAIN, "view.save"), (DELETE, "view.delete")];
        let ways = ways.map(|(label, id)| (word(label), Clicked::DoView(id, name.clone())));
        let rename = |new| Clicked::RenameView(name.clone(), new);
        return name_menu(tab, (texts::NAME_OF_VIEW, name), rename, &ways, look);
    };
    let print = if of.set.is_some() { PRINT_SHEET } else { PRINT };
    let mut ways = vec![
        (word(COPY), Clicked::Do("drawing.copy", plan.id)),
        (word(print), Clicked::Do("drawing.print", plan.id)),
    ];
    if let Some(set) = of.set {
        ways.push((word(PRINT_SET), Clicked::PrintSet(set)));
    }
    ways.push((word(DELETE), Clicked::Do("drawing.delete", plan.id)));
    if is_in_set(plan) {
        ways.push((word(CLOSE), Clicked::Close(plan.id)));
    }
    let rename = |name| Clicked::Rename(plan.id, name);
    name_menu(tab, (NAME, plan.name.as_str()), rename, &ways, look)
}

/// How wide it is.
const MENU: f32 = 260.0;

/// A menu that begins with a name to write anew, and has other ways below it.
pub(crate) fn name_menu<T: Clone>(
    of: &Response,
    (label, old): (Text, &str),
    rename: impl Fn(String) -> T,
    ways: &[(String, T)],
    (theme, language): (&Theme, Language),
) -> Option<T> {
    // Another row can stand in this place, now or while the menu is open.
    let typed = of.id.with(("name", old));
    let key_open = of.has_focus()
        && of.ctx.input_mut(|input| {
            input.consume_key(Modifiers::NONE, Key::Menu)
                || input.consume_key(Modifiers::SHIFT, Key::F10)
        });
    let keyboard = of.id.with("keyboard context menu");
    if of.secondary_clicked() || key_open {
        of.ctx.data_mut(|data| data.remove::<String>(typed));
        of.ctx.data_mut(|data| data.insert_temp(keyboard, key_open));
    }
    let mut menu = Popup::context_menu(of).close_behavior(PopupCloseBehavior::CloseOnClickOutside);
    if of
        .ctx
        .data(|data| data.get_temp::<bool>(keyboard).unwrap_or(false))
    {
        menu = menu.anchor(of.rect);
    }
    if key_open {
        menu = menu.open_memory(SetOpenCommand::Bool(true));
    }
    let was_open = menu.is_open();
    let answer = menu.show(|ui| {
        ui.set_width(MENU);
        let mut done = None;
        let kept = ui.data(|data| data.get_temp::<String>(typed));
        let is_first = kept.is_none();
        let mut name = kept.unwrap_or_else(|| old.to_owned());
        let label = label.get(language);
        let look = widgets::FieldLook {
            name: label,
            hint: label,
            unit: "",
            failed: false,
        };
        let width = ui.available_width();
        let field = widgets::text_field(ui, &mut name, width, look, theme);
        if is_first {
            field.request_focus();
            // The new name takes the place of the old one.
            widgets::mark_all(ui, field.id, &name);
        }
        let is_entered = field.lost_focus() && ui.input(|input| input.key_pressed(Key::Enter));
        let (new, is_new) = (name.trim().to_owned(), name.trim() != old);
        ui.data_mut(|data| data.insert_temp(typed, name));
        let is_named = is_new && !new.is_empty();
        let why = (!is_named).then(|| WRITE_FIRST.get(language));
        if entry(ui, RENAME.get(language), why, theme) || is_entered {
            // Enter on the name as it was only closes the menu.
            done = is_named.then(|| rename(new));
            ui.close();
        }
        for (label, way) in ways {
            if entry(ui, label, None, theme) {
                done = Some(way.clone());
                ui.close();
            }
        }
        done
    });
    if was_open && answer.is_none() {
        of.ctx.data_mut(|data| data.remove::<String>(typed));
    }
    let done = answer?.inner?;
    of.ctx.data_mut(|data| data.remove::<String>(typed));
    Some(done)
}

/// A line of the menu, or why it cannot be clicked yet. Returns true if it was clicked.
pub(crate) fn entry(ui: &mut Ui, label: &str, why: Option<&str>, theme: &Theme) -> bool {
    let is_on = why.is_none();
    let wanted = vec2(ui.available_width(), size::BUTTON);
    let sense = if is_on {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(wanted, sense);
    let painter = ui.painter();
    if is_on && response.hovered() {
        painter.rect_filled(rect, CORNER, theme.raised);
    }
    if response.has_focus() {
        focus_frame(painter, rect, theme);
    }
    let ink = if is_on { theme.ink } else { theme.ink_quiet };
    let inside = rect.shrink2(vec2(space::M, 0.0));
    text_in(
        painter,
        inside,
        Align2::LEFT_CENTER,
        label,
        theme::body(),
        ink,
    );
    response.widget_info(|| WidgetInfo::labeled(Role::Button, is_on, label));
    let response = match why {
        Some(why) => response.on_hover_text(why),
        None => response.on_hover_cursor(CursorIcon::PointingHand),
    };
    response.clicked()
}

fn button(ui: &Ui, place: Rect, index: usize, is_here: bool, theme: &Theme) -> Response {
    let response = ui.interact(place, ui.scope_id().with(("view", index)), Sense::click());
    let painter = ui.painter();
    if is_here {
        painter.rect_filled(place, CORNER, theme.selection);
        painter.rect_filled(place.with_max_y(place.top() + 2.0), 0, theme.selection_mark);
    } else if response.hovered() {
        painter.rect_filled(place, CORNER, theme.raised);
    }
    if response.has_focus() {
        focus_frame(painter, place, theme);
    }
    response.on_hover_cursor(CursorIcon::PointingHand)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Five tabs of 100 points and 56 for the count.
    #[test]
    fn the_shown_tab_always_has_room() {
        let widths = [100.0; 5];
        for (room, shown, wanted) in [
            (500.0, None, [true; 5]),
            // 499 - 56 = 443, so four.
            (499.0, None, [true, true, true, true, false]),
            // 260 - 56 = 204: the shown one takes 100 of it, one more fits.
            (260.0, Some(4), [true, false, false, false, true]),
            (260.0, Some(0), [true, true, false, false, false]),
            (50.0, Some(3), [false, false, false, true, false]),
        ] {
            assert_eq!(fitting(&widths, shown, room), wanted, "{room} {shown:?}");
        }
    }
}
