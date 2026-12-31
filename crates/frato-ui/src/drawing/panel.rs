//! What the properties say while a plan is open: about what is chosen on it, or about the plan itself.

use egui::{ScrollArea, Ui, vec2};
use frato_command::{DrawingView, DrawnThing, Language, Text};
use serde_json::json;

use super::fasteners::is_fastener;
use super::hit::outwards;
use super::{Act, Around, Board};
use crate::format;
use crate::icons::Icon;
use crate::inspector::{fact, head, note, section};
use crate::prompt::Request;
use crate::theme::{size, space};
use crate::widgets;

const THINGS: Text = Text::new("things on the plan", "Dinge auf dem Plan");
const BELONGS: Text = Text::new("Belongs to", "Gehört zu");
const MOVED: Text = Text::new("Moved", "Verschoben");
const BY_HAND: Text = Text::new("by hand", "von Hand");
const TO_RIGHT: Text = Text::new("mm to the right", "mm nach rechts");
const TO_LEFT: Text = Text::new("mm to the left", "mm nach links");
const UP: Text = Text::new("mm up", "mm nach oben");
const DOWN: Text = Text::new("mm down", "mm nach unten");
const HIDE: Text = Text::new("Hide on this plan", "Auf diesem Plan ausblenden");
const BRING_BACK: Text = Text::new("Bring back", "Wieder zeigen");
const PUT_BACK: Text = Text::new("Put back to its own place", "Zurück an den eigenen Platz");
const IS_HIDDEN: Text = Text::new(
    "Hidden on this plan. The dashed frame shows its place.",
    "Auf diesem Plan ausgeblendet. Der gestrichelte Rahmen zeigt den Platz.",
);
const STAYS: Text = Text::new(
    "It stays where it is: it shows the model.",
    "Bleibt, wo es ist: Es zeigt das Modell.",
);
const NUMBER: Text = Text::new("Number", "Nummer");
const PAPER: Text = Text::new("Paper", "Papier");
const SCALE: Text = Text::new("Scale", "Maßstab");
const WAY: Text = Text::new("Orientation", "Ausrichtung");
const ACROSS: Text = Text::new("landscape", "quer");
const UPRIGHT: Text = Text::new("portrait", "hoch");
const CHANGE: Text = Text::new("Change the sheet …", "Blatt ändern …");
const HIDDEN: Text = Text::new("Hidden on this plan", "Auf diesem Plan ausgeblendet");
const NOTHING_HIDDEN: Text = Text::new(
    "Nothing. Choose something on the plan and press Del to hide it.",
    "Nichts. Zum Ausblenden etwas auf dem Plan anklicken und Entf drücken.",
);
const ALL_BACK: Text = Text::new("Bring all back", "Alles wieder zeigen");
/// Rows of hidden things before the others are only counted.
const MOST_ROWS: usize = 200;

/// `1:20`, and `1:7,5` with the comma of the language.
pub(crate) fn scale(value: f64, language: Language) -> String {
    let digits = usize::from((value - value.round()).abs() > 1e-6);
    format!("1:{}", format::decimal(value, digits, language))
}

impl Board {
    /// Draws the properties. `plan` is what the drawing says about the plan that is open.
    pub fn panel(
        &mut self,
        ui: &mut Ui,
        plan: Option<&DrawingView>,
        around: Around<'_>,
    ) -> Vec<Act> {
        ui.spacing_mut().item_spacing = vec2(space::M, space::S);
        let mut acts = Vec::new();
        ScrollArea::vertical()
            .id_salt("properties of a plan")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                if self.chosen_things().next().is_some() {
                    self.about_chosen(ui, around, &mut acts);
                    self.about_view(ui, around, &mut acts);
                    self.about_dimensions(ui, around, &mut acts);
                    if !self.is_of_part() {
                        self.about_fasteners(ui, around, &mut acts);
                    }
                } else if let Some(plan) = plan {
                    self.about_plan(ui, plan, around, &mut acts);
                }
                ui.add_space(space::XL);
            });
        acts
    }

    /// Whether the open plan is the sheet of a single part. What such a one shows the program says.
    pub(super) fn is_of_part(&self) -> bool {
        let sheet = self.sheet();
        sheet.is_some_and(|sheet| sheet.views.iter().any(|view| view.shows.is_part))
    }

    fn request(&self, id: &'static str, keys: &[&str]) -> Act {
        let params = json!({ "drawing": self.open, "things": keys });
        Act::Run(Request { id, params })
    }

    fn about_chosen(&self, ui: &mut Ui, around: Around<'_>, acts: &mut Vec<Act>) {
        let Around { theme, language } = around;
        let things: Vec<&DrawnThing> = self.chosen_things().collect();
        let sheet = self.sheet();
        if let [thing] = things.as_slice() {
            head(ui, thing.name.get(language), None, theme);
            let within = thing.within.and_then(|at| usize::try_from(at).ok());
            let within = within.and_then(|at| sheet?.things.get(at));
            if let Some(within) = within {
                let name = within.name.get(language);
                fact(ui, BELONGS.get(language), name, theme);
            }
            let ways = way(thing.moved, language);
            for (index, way) in ways.iter().enumerate() {
                let label = if index == 0 { MOVED.get(language) } else { "" };
                fact(ui, label, way, theme);
            }
            if thing.is_moved && ways.is_empty() {
                fact(ui, MOVED.get(language), BY_HAND.get(language), theme);
            }
            if thing.is_hidden {
                note(ui, IS_HIDDEN.get(language), theme);
            } else if !thing.can_move {
                note(ui, STAYS.get(language), theme);
            }
        } else {
            let title = format!("{} {}", things.len(), THINGS.get(language));
            head(ui, &title, None, theme);
        }
        ui.add_space(space::S);
        let mut offer = |label: Text, id: &'static str, fits: &dyn Fn(&DrawnThing) -> bool| {
            let fitting = things.iter().filter(|thing| fits(thing));
            let keys: Vec<&str> = fitting.map(|thing| thing.key.as_str()).collect();
            if keys.is_empty() {
                return;
            }
            ui.horizontal(|ui| {
                ui.add_space(space::L - ui.spacing().item_spacing.x);
                if widgets::text_button(ui, theme, label.get(language), None, false).clicked() {
                    acts.push(self.request(id, &keys));
                }
            });
        };
        offer(HIDE, "drawing.hide", &|thing| {
            thing.can_hide && !thing.is_hidden && !Self::is_own(&thing.key)
        });
        offer(BRING_BACK, "drawing.show", &|thing| thing.is_hidden);
        offer(PUT_BACK, "drawing.reset", &|thing| thing.is_moved);
    }

    fn about_plan(
        &mut self,
        ui: &mut Ui,
        plan: &DrawingView,
        around: Around<'_>,
        acts: &mut Vec<Act>,
    ) {
        let Around { theme, language } = around;
        head(ui, &plan.name, Some(Icon::SheetPlan), theme);
        // First, so that nobody has to look for them, also in a low window.
        self.put_dimensions(ui, around, acts);
        ui.add_space(space::S);
        if !plan.number.is_empty() {
            fact(ui, NUMBER.get(language), &plan.number, theme);
        }
        fact(ui, PAPER.get(language), &plan.paper, theme);
        let sheet = self.sheet().cloned();
        if let Some([width, height]) = sheet.as_ref().map(|sheet| sheet.size) {
            let way = if width >= height { ACROSS } else { UPRIGHT };
            fact(ui, WAY.get(language), way.get(language), theme);
        }
        if plan.scale > 0.0 {
            let scale = scale(plan.scale, language);
            fact(ui, SCALE.get(language), &scale, theme);
        }
        ui.add_space(space::S);
        ui.horizontal(|ui| {
            ui.add_space(space::L - ui.spacing().item_spacing.x);
            if widgets::text_button(ui, theme, CHANGE.get(language), None, false).clicked() {
                acts.push(Act::Begin("drawing.edit"));
            }
        });
        let is_of_part = self.is_of_part();
        if !is_of_part {
            self.about_fasteners(ui, around, acts);
        }
        self.about_copy(ui, around, acts);
        self.about_views(ui, around);
        if !is_of_part {
            self.about_lengths(ui, around, acts);
        }
        section(ui, HIDDEN.get(language), theme);
        let things = sheet.as_ref().map_or(&[][..], |sheet| &sheet.things);
        // Where the plan shows no fasteners at all, it says so above, and not once more for each joint.
        let has_none = self.about.look.as_deref() == Some("none");
        let is_hidden = |at: usize| {
            let thing = things.get(at).filter(|thing| thing.is_hidden);
            thing.is_some_and(|thing| !(has_none && is_fastener(&thing.key)))
        };
        // What belongs to a hidden view comes back with that and not by itself.
        let hidden = (0..things.len()).filter(|at| {
            let mut around = outwards(things, *at).skip(1);
            is_hidden(*at) && !around.any(is_hidden)
        });
        let hidden = hidden.filter_map(|at| {
            let of = outwards(things, at).skip(1).last();
            Some((things.get(at)?, of.and_then(|of| things.get(of))))
        });
        let hidden: Vec<(&DrawnThing, Option<&DrawnThing>)> = hidden.collect();
        if hidden.is_empty() {
            note(ui, NOTHING_HIDDEN.get(language), theme);
            return;
        }
        for (index, (thing, of)) in hidden.iter().take(MOST_ROWS).enumerate() {
            let name = thing.name.get(language);
            let named = of.map(|of| format!("{name} · {}", of.name.get(language)));
            let name = named.as_deref().unwrap_or(name);
            ui.push_id(index, |ui| {
                ui.horizontal(|ui| {
                    ui.add_space(space::L - ui.spacing().item_spacing.x);
                    let says = format!("{}: {name}", BRING_BACK.get(language));
                    if widgets::icon_button(ui, theme, Icon::EyeOff, &says, size::BUTTON).clicked()
                    {
                        acts.push(self.request("drawing.show", &[&thing.key]));
                    }
                    let ink = theme.ink;
                    let room = ui.available_width() - space::L;
                    let words =
                        widgets::cut_text(ui.painter(), name, crate::theme::body(), ink, room);
                    let wanted = vec2(room.max(1.0), ui.spacing().interact_size.y);
                    let (rect, row) = ui.allocate_exact_size(wanted, egui::Sense::click());
                    let top = rect.center().y - words.size().y / 2.0;
                    ui.painter()
                        .galley(egui::pos2(rect.left(), top), words, ink);
                    row.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name));
                    if row
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .clicked()
                    {
                        self.choose(vec![thing.key.clone()]);
                    }
                });
            });
        }
        ui.horizontal(|ui| {
            ui.add_space(space::L - ui.spacing().item_spacing.x);
            let label = ALL_BACK.get(language);
            if widgets::text_button(ui, theme, label, None, false).clicked() {
                let params = json!({ "drawing": self.open });
                let id = "drawing.show";
                acts.push(Act::Run(Request { id, params }));
            }
        });
    }
}

/// `12,5 mm nach rechts` and `3 mm nach unten`.
fn way([right, up]: [f64; 2], language: Language) -> Vec<String> {
    let says = |value: f64, ahead: Text, back: Text| {
        // What rounds to nothing was not moved.
        let is_there = value.abs() >= 0.05;
        let word = if value > 0.0 { ahead } else { back };
        let digits = usize::from((value - value.round()).abs() >= 0.05);
        let number = format::decimal(value.abs(), digits, language);
        is_there.then(|| format!("{number} {}", word.get(language)))
    };
    let both = [says(right, TO_RIGHT, TO_LEFT), says(up, UP, DOWN)];
    both.into_iter().flatten().collect()
}
