//! What the properties say about the views of a plan: how the chosen one is shown, and which there are.

use egui::{Key, Ui, vec2};
use frato_command::{DrawnView, Language, Text, plural};
use serde_json::{Value, json};

use super::panel::scale;
use super::{Act, Around, Board};
use crate::inspector::{fact, labelled, section};
use crate::theme::{self, Theme, size, space};
use crate::widgets;

const VIEW: Text = Text::new("How it is shown", "Wie sie gezeigt wird");
const VIEWS: Text = Text::new("Views", "Ansichten");
const NAME: Text = Text::new("Name", "Name");
const NO_NAME: Text = Text::new("the usual one", "der übliche");
const SCALE: Text = Text::new("Scale", "Maßstab");
const MEASURED: Text = Text::new("Dimensions", "Maße");
const LAYERS: Text = Text::new("Walls", "Wände");
const HIDDEN: Text = Text::new("Hidden edges", "Verdeckte Kanten");
const NUMBERS: Text = Text::new("Part numbers", "Nummern");
const HATCHING: Text = Text::new("Hatching", "Schraffur");
const LEFT_OUT: Text = Text::new("Left out", "Weggelassen");
const IN_LINE: Text = Text::new("In line with", "In Flucht mit");
const WHOLE: Text = Text::new("Show the whole view", "Die ganze Ansicht zeigen");
const ALL_PARTS: Text = Text::new("Show all parts here", "Hier alle Teile zeigen");
const UNTIE: Text = Text::new("Take it out of line", "Aus der Flucht lösen");
const TIE: Text = Text::new("Put it in line", "In Flucht stellen");
const AWAY: Text = Text::new("Take off the plan", "Vom Plan nehmen");
const LEAVE_OUT: Text = Text::new("Leave out in this view", "In dieser Ansicht weglassen");
const ONLY: Text = Text::new(
    "Show only this in the view",
    "In der Ansicht nur das zeigen",
);

/// Any other one can be typed.
const SCALES: [f64; 9] = [1.0, 2.0, 5.0, 10.0, 20.0, 25.0, 50.0, 100.0, 200.0];
const MEASURES: [(&str, Text); 3] = [
    ("all", Text::new("all", "alle")),
    ("overall", Text::new("overall", "gesamt")),
    ("none", Text::new("none", "keine")),
];
const OF_WALLS: [(&str, Text); 4] = [
    (
        "all",
        Text::new("framing and layers", "Ständerwerk und Schichten"),
    ),
    ("framing", Text::new("framing only", "nur Ständerwerk")),
    (
        "outside",
        Text::new("outer layers only", "nur äußere Schichten"),
    ),
    (
        "inside",
        Text::new("inner layers only", "nur innere Schichten"),
    ),
];

/// `3 Teile`.
fn parts(count: usize, language: Language) -> String {
    match language {
        Language::English => format!("{count} {}", plural(count, "part", "parts")),
        Language::German => format!("{count} {}", plural(count, "Teil", "Teile")),
    }
}

fn button(ui: &mut Ui, label: Text, around: Around<'_>) -> bool {
    ui.horizontal(|ui| {
        ui.add_space(space::L - ui.spacing().item_spacing.x);
        let label = label.get(around.language);
        widgets::text_button(ui, around.theme, label, None, false).clicked()
    })
    .inner
}

/// One of these answers under its name. Returns the key of the one that was clicked.
fn one_of(
    ui: &mut Ui,
    label: Text,
    answers: &[(&'static str, Text)],
    now: &str,
    around: Around<'_>,
) -> Option<&'static str> {
    let Around { theme, language } = around;
    let name = label.get(language);
    let labels: Vec<&str> = answers.iter().map(|(_, text)| text.get(language)).collect();
    let on = answers.iter().position(|(key, _)| *key == now);
    let clicked = labelled(ui, name, theme, |ui| {
        let width = ui.available_width() - space::L;
        if widgets::segments_width(ui, &labels, theme) <= width {
            widgets::segments(ui, theme, name, &labels, on)
        } else {
            widgets::dropdown(ui, theme, name, &labels, on, width.max(80.0))
        }
    });
    clicked
        .and_then(|at| answers.get(at))
        .map(|(answer, _)| *answer)
}

impl Board {
    /// How the view is shown that is chosen, or in which view the chosen parts are.
    pub(super) fn about_view(&mut self, ui: &mut Ui, around: Around<'_>, acts: &mut Vec<Act>) {
        let Some(view) = self.view_of_chosen().cloned() else {
            return;
        };
        let parts = self.chosen_parts();
        if !parts.is_empty() && !view.shows.is_part {
            for (label, how) in [(LEAVE_OUT, "hide"), (ONLY, "only")] {
                if button(ui, label, around) {
                    let params = json!({ "view": view.key, "parts": how, "elements": parts });
                    acts.extend(self.asks("drawing.view_edit", params));
                }
            }
            return;
        }
        let mut chosen = self.chosen().iter();
        if chosen.next() != Some(&view.key) || chosen.next().is_some() {
            return;
        }
        if view.shows.is_part {
            let Around { theme, language } = around;
            section(ui, VIEW.get(language), theme);
            fact(ui, SCALE.get(language), &scale(view.scale, language), theme);
            return;
        }
        if let Some((name, value)) = self.settings_of(ui, &view, around) {
            let mut params = json!({ "view": view.key });
            if let Some(params) = params.as_object_mut() {
                params.insert(name.to_owned(), value);
            }
            acts.extend(self.asks("drawing.view_edit", params));
        }
        ui.add_space(space::S);
        if button(ui, AWAY, around) {
            acts.extend(self.asks("drawing.view_delete", json!({ "view": view.key })));
        }
    }

    /// Draws what can be set for a view. Returns the parameter that somebody gave another value.
    fn settings_of(
        &mut self,
        ui: &mut Ui,
        view: &DrawnView,
        around: Around<'_>,
    ) -> Option<(&'static str, Value)> {
        let Around { theme, language } = around;
        let shows = &view.shows;
        let mut changed = None;
        let mut change = |name: &'static str, value: Value| changed = Some((name, value));
        section(ui, VIEW.get(language), theme);
        if let Some(name) = self.name_field(ui, view, around) {
            change("name", json!(name));
        }
        let mut scales = SCALES.to_vec();
        let is_same = |own: &f64| (own - view.scale).abs() < 1e-6;
        if !scales.iter().any(is_same) {
            scales.push(view.scale);
            scales.sort_by(f64::total_cmp);
        }
        let labels: Vec<String> = scales.iter().map(|own| scale(*own, language)).collect();
        let labels: Vec<&str> = labels.iter().map(String::as_str).collect();
        let on = scales.iter().position(is_same);
        let name = SCALE.get(language);
        let clicked = labelled(ui, name, theme, |ui| {
            widgets::dropdown(ui, theme, name, &labels, on, 90.0)
        });
        if let Some(own) = clicked.and_then(|at| scales.get(at)) {
            change("scale", json!(own));
        }
        if shows.is_flat
            && let Some(own) = one_of(ui, MEASURED, &MEASURES, shows.dimensions, around)
        {
            change("dimensions", json!(own));
        }
        if !shows.layers.is_empty()
            && let Some(own) = one_of(ui, LAYERS, &OF_WALLS, shows.layers, around)
        {
            change("layers", json!(own));
        }
        let switches = [
            (HIDDEN, "hidden", shows.hidden, true),
            (NUMBERS, "numbers", shows.numbers, true),
            (HATCHING, "hatching", shows.hatching, shows.is_cut),
        ];
        for (label, name, is_on, _) in switches.iter().filter(|(.., is_there)| *is_there) {
            let label = label.get(language);
            let is_clicked = labelled(ui, label, theme, |ui| {
                widgets::switch(ui, theme, label, *is_on, language).clicked()
            });
            if is_clicked {
                change(name, json!(!is_on));
            }
        }
        if shows.left_out > 0 {
            let count = parts(shows.left_out, language);
            fact(ui, LEFT_OUT.get(language), &count, theme);
            if button(ui, ALL_PARTS, around) {
                change("parts", json!("all"));
            }
        }
        if shows.is_piece && !shows.is_detail && button(ui, WHOLE, around) {
            change("whole", json!(true));
        }
        let views = self.sheet().map_or(&[][..], |sheet| &sheet.views);
        let mut names: Vec<&str> = Vec::new();
        for own in shows.held_by.iter().flatten() {
            let other = views.iter().find(|view| view.key == *own);
            names.extend(other.map(|other| other.name.as_str()));
        }
        names.dedup();
        let is_leader = views.iter().any(|own| {
            let mut held_by = own.shows.held_by.iter().flatten();
            held_by.any(|own| *own == view.key)
        });
        if !names.is_empty() {
            fact(ui, IN_LINE.get(language), &names.join(", "), theme);
            if button(ui, UNTIE, around) {
                change("in_line", json!(false));
            }
        } else if shows.is_flat
            && !shows.is_detail
            && !is_leader
            && views.len() > 1
            && button(ui, TIE, around)
        {
            change("in_line", json!(true));
        }
        changed
    }

    /// The name that stands over a view. Without one it gets the usual name back.
    fn name_field(&mut self, ui: &mut Ui, view: &DrawnView, around: Around<'_>) -> Option<String> {
        let Around { theme, language } = around;
        let label = NAME.get(language);
        let typed = self.naming.take().filter(|(key, _)| *key == view.key);
        let mut name = typed.map_or_else(|| view.name.clone(), |(_, name)| name);
        let look = widgets::FieldLook {
            name: label,
            hint: NO_NAME.get(language),
            unit: "",
            failed: false,
        };
        let field = labelled(ui, label, theme, |ui| {
            let width = (ui.available_width() - space::L).max(80.0);
            widgets::text_field(ui, &mut name, width, look, theme)
        });
        let is_entered = field.lost_focus() && ui.input(|input| input.key_pressed(Key::Enter));
        if field.has_focus() {
            self.naming = Some((view.key.clone(), name));
            return None;
        }
        (is_entered && name.trim() != view.name).then(|| name.trim().to_owned())
    }

    /// The views of the plan, with their scales and what is left out in them. A click chooses one.
    pub(super) fn about_views(&mut self, ui: &mut Ui, around: Around<'_>) {
        let Around { theme, language } = around;
        let Some(sheet) = self.sheet().cloned() else {
            return;
        };
        // What there is to say about a single one stands above.
        let is_plain = sheet.views.iter().all(|view| view.shows.left_out == 0);
        if sheet.views.len() < 2 && is_plain {
            return;
        }
        section(ui, VIEWS.get(language), theme);
        for view in &sheet.views {
            let scale = scale(view.scale, language);
            let mut line = format!("{} · {scale}", view.name);
            if view.shows.left_out > 0 {
                let count = parts(view.shows.left_out, language);
                line = format!(
                    "{line} · {} {}",
                    count,
                    LEFT_OUT.get(language).to_lowercase()
                );
            }
            if row(ui, &view.key, &line, theme) {
                self.choose(vec![view.key.clone()]);
            }
        }
    }
}

/// A line of a list that can be clicked.
fn row(ui: &mut Ui, id: &str, line: &str, theme: &Theme) -> bool {
    ui.push_id(id, |ui| {
        let wanted = vec2(ui.available_width(), size::ROW);
        let (rect, response) = ui.allocate_exact_size(wanted, egui::Sense::click());
        let inside = rect.shrink2(vec2(space::L, 0.0));
        let painter = ui.painter();
        if response.hovered() {
            painter.rect_filled(rect, 0, theme.raised);
        }
        if response.has_focus() {
            widgets::focus_frame(painter, rect, theme);
        }
        let align = egui::Align2::LEFT_CENTER;
        widgets::text_in(painter, inside, align, line, theme::body(), theme.ink);
        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, line));
        let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
        response.clicked()
    })
    .inner
}
