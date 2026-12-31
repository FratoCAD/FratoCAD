//! The plans that are kept in the drawing. Their tabs stand below the model; this list is there also without them. A
//! plan set is one entry that unfolds, and its sheets are pulled into another order here.

use std::cell::RefCell;

use egui::Response;
use frato_command::{DrawingView, PlanSetView};

use super::*;
use crate::drawing::scale;
use crate::folding::{Entry, Folding, Line};
use crate::icons;
use crate::view_tabs::{self, COPY, PRINT, name_menu};
use crate::window;

const NUMBER: Text = Text::new("Number", "Nummer");
const PAPER: Text = Text::new("Paper", "Papier");
const SCALE: Text = Text::new("Scale", "Maßstab");
const OPEN: Text = Text::new("Open", "Öffnen");
const NEW: Text = Text::new("New plan …", "Neuer Plan …");
const GROUND: Text = Text::new("Ground plan", "Grundriss");
const NAME_OF_SET: Text = Text::new("Name of the plan set", "Name des Plansatzes");
const APART: Text = Text::new(
    "Take the set apart, keep the plans",
    "Auflösen, Pläne bleiben",
);
const DELETE_ALL: Text = Text::new("Delete with its plans", "Mit den Plänen löschen");
const TAKE_OUT: Text = Text::new("Take out of the set", "Aus dem Satz nehmen");
const TAKE_IN: [Text; 2] = [
    Text::new("Take into the set “", "In den Satz „"),
    Text::new("”", "“ aufnehmen"),
];
const ADD: Text = Text::new("Add", "Ergänzen");
const BY_NUMBER: Text = Text::new("Order by part number", "Nach Positionsnummer ordnen");
const IN_LINE: Text = Text::new("Bring in line with the house", "Mit dem Haus abgleichen");
const HOW: Text = Text::new(
    "Double click opens the sheet. Pull it up or down to give it another place.",
    "Doppelklick öffnet das Blatt. Zieh es nach oben oder unten, dann bekommt es einen anderen Platz.",
);
const NONE: Text = Text::new(
    "No plan is kept in this drawing yet. “New plan …” draws one that stays and follows the model.",
    "In dieser Zeichnung ist noch kein Plan aufgehoben. „Neuer Plan …“ zeichnet einen, der bleibt und dem Modell folgt.",
);
const SET: &str = "drawing.plan_set";
/// How far the sheets of a set stand to the right of its name, and that behind its arrow.
const INDENT: f32 = 18.0;
/// How many rows always stay in sight below what the sets do not have.
const ROWS_IN_SIGHT: f32 = 3.0;
/// The line that says what a set does not have.
const NOTE: f32 = size::BUTTON + 4.0;

/// The list of plans with what is unfolded in it.
#[derive(Debug, Default)]
pub(super) struct Plans {
    grid: Grid,
    pub folding: Folding,
    /// What the cursor stands on. It stays there when rows come or go above it.
    here: Option<Line>,
}

/// The name of a set and how many sheets it has. What shows nothing is not counted, as on the sheets.
fn said_set(set: &PlanSetView, asleep: usize, language: Language) -> String {
    let count = set.plans.len().saturating_sub(asleep);
    let (sheets, sleeps) = match language {
        Language::English => (if count == 1 { "sheet" } else { "sheets" }, "empty"),
        Language::German => (if count == 1 { "Blatt" } else { "Blätter" }, "leer"),
    };
    let name = &set.name;
    if asleep == 0 {
        format!("{name}, {count} {sheets}")
    } else {
        format!("{name}, {count} {sheets}, {asleep} {sleeps}")
    }
}

fn order_of(a: &DrawingView, b: &DrawingView, key: &str) -> Ordering {
    let folded = |text: &str| text.to_lowercase();
    match key {
        "name" => folded(&a.name).cmp(&folded(&b.name)),
        "number" => compare_texts(&a.number, &b.number),
        "paper" => a.paper.cmp(&b.paper),
        _ => a.scale.total_cmp(&b.scale),
    }
}

/// The entries as the columns sort them. The sheets of a set always stand in its own order.
fn sorted(mut entries: Vec<Entry>, grid: &Grid, snapshot: &Snapshot) -> Vec<Entry> {
    let Some((key, falls)) = &grid.sort else {
        return entries;
    };
    // A set is sorted by its name and by the first of its sheets.
    let of = |entry: &Entry| match entry {
        Entry::Single(id) => snapshot.plan_numbered(*id).cloned(),
        Entry::Group { id, items } => {
            let first = items.first().and_then(|id| snapshot.plan_numbered(*id));
            Some(DrawingView {
                name: snapshot.plan_set(*id)?.name.clone(),
                ..first?.clone()
            })
        }
    };
    let mut with: Vec<(Option<DrawingView>, Entry)> =
        entries.drain(..).map(|own| (of(&own), own)).collect();
    with.sort_by(|(a, _), (b, _)| {
        let order = match (a, b) {
            (Some(a), Some(b)) => order_of(a, b, key),
            _ => Ordering::Equal,
        };
        if *falls { order.reverse() } else { order }
    });
    with.into_iter().map(|(_, own)| own).collect()
}

/// What a right click on a row offers.
fn menu(
    response: &Response,
    line: Line,
    snapshot: &Snapshot,
    (theme, language): (&Theme, Language),
) -> Option<Request> {
    let request = |id: &'static str, params: Value| Request { id, params };
    let plan = |id: u64, name: String| {
        let params = json!({ "drawing": id, "name": name });
        request("drawing.edit", params)
    };
    let word = |label: Text| label.get(language).to_owned();
    let of_set = |set: u64, key: &str, value: Value| {
        let mut params = json!({ "set": set.to_string() });
        if let Some(params) = params.as_object_mut() {
            params.insert(key.to_owned(), value);
        }
        request(SET, params)
    };
    if let Line::Head(id) = line {
        let set = snapshot.plan_set(id)?;
        let whole = json!({ "set": id.to_string(), "delete": true, "plans": true });
        let mut ways = vec![(
            word(PRINT),
            request("drawing.print", json!({ "set": id.to_string() })),
        )];
        if set.of_parts {
            ways.push((word(BY_NUMBER), of_set(id, "by_number", json!(true))));
            ways.push((word(IN_LINE), of_set(id, "update", json!(true))));
        }
        ways.push((word(APART), of_set(id, "delete", json!(true))));
        ways.push((word(DELETE_ALL), request(SET, whole)));
        let rename = |name: String| of_set(id, "name", json!(name));
        let own = (NAME_OF_SET, set.name.as_str());
        return name_menu(response, own, rename, &ways, (theme, language));
    }
    let (Line::Single(id) | Line::Item { id, .. }) = line else {
        return None;
    };
    let own = |id: &'static str, plan: u64| request(id, json!({ "drawing": plan }));
    let mut ways = vec![
        (word(COPY), own("drawing.copy", id)),
        (word(PRINT), own("drawing.print", id)),
    ];
    if let Line::Item { group, id } = line {
        let way = of_set(group, "take", json!([id.to_string()]));
        ways.push((word(TAKE_OUT), way));
    } else {
        let [before, behind] = TAKE_IN.map(word);
        ways.extend(snapshot.plan_sets.iter().map(|set| {
            let label = format!("{before}{}{behind}", set.name);
            (label, of_set(set.id, "add", json!([id.to_string()])))
        }));
    }
    ways.push((word(texts::DELETE), own("drawing.delete", id)));
    let name = snapshot.plan_numbered(id)?.name.as_str();
    let rename = |name| plan(id, name);
    let look = (theme, language);
    name_menu(response, (view_tabs::NAME, name), rename, &ways, look)
}

/// One line that says what a set does not have, whole where the pointer rests on it, and the button that adds it.
fn note(ui: &mut Ui, text: &str, label: Text, (theme, language): (&Theme, Language)) -> bool {
    let (line, whole) = ui.allocate_exact_size(vec2(ui.available_width(), NOTE), Sense::hover());
    let inside = line.shrink2(vec2(f32::from(BAR_SIDE), 0.0));
    let layout = egui::Layout::right_to_left(egui::Align::Center);
    let builder = egui::UiBuilder::new().max_rect(inside).layout(layout);
    let button = ui.scope_builder(builder, |ui| {
        widgets::text_button(ui, theme, label.get(language), None, false)
    });
    let button = button.inner;
    let sign = Rect::from_center_size(
        pos2(inside.left() + 8.0, inside.center().y),
        vec2(16.0, 16.0),
    );
    icons::paint(ui.painter(), sign, Icon::Error, theme.ink_quiet);
    let words = inside
        .with_min_x(sign.right() + 6.0)
        .with_max_x(button.rect.left() - space::M);
    let align = egui::Align2::LEFT_CENTER;
    widgets::text_in(ui.painter(), words, align, text, theme::body(), theme.ink);
    whole.widget_info(|| WidgetInfo::labeled(Role::Label, true, text));
    whole.on_hover_text(text);
    button.clicked()
}

impl Lists {
    /// Another drawing has other plans.
    pub fn forget_plans(&mut self) {
        self.drawings = Plans::default();
    }

    /// Esc lets go of a sheet that is pulled.
    pub fn lets_go(&mut self, ctx: &egui::Context) -> bool {
        self.drawings.folding.let_go(ctx)
    }

    pub(super) fn drawing_list(
        &mut self,
        ui: &mut Ui,
        snapshot: &Snapshot,
        theme: &Theme,
        language: Language,
    ) -> Done {
        let Plans {
            grid,
            folding,
            here,
        } = &mut self.drawings;
        let mut done = Done::default();
        let open = |plan: u64| Request {
            id: window::DRAWING,
            params: json!({ window::PLAN: plan }),
        };
        let shown = here.filter(|_| !snapshot.drawings.is_empty());
        bar(ui, |ui| {
            let mut button = |label: Text| {
                widgets::text_button(ui, theme, label.get(language), None, false).clicked()
            };
            if button(NEW) {
                done.begins = Some("drawing.new");
            }
            if button(GROUND) {
                done.begins = Some("drawing.ground_plan");
            }
            match shown {
                None => {}
                Some(Line::Head(set)) => {
                    if button(PRINT) {
                        let params = json!({ "set": set.to_string() });
                        let id = "drawing.print";
                        done.requests.push(Request { id, params });
                    }
                }
                Some(Line::Single(plan) | Line::Item { id: plan, .. }) => {
                    if button(OPEN) {
                        done.requests.push(open(plan));
                    }
                    for (label, id) in [
                        (COPY, "drawing.copy"),
                        (PRINT, "drawing.print"),
                        (texts::DELETE, "drawing.delete"),
                    ] {
                        if button(label) {
                            let params = json!({ "drawing": plan });
                            done.requests.push(Request { id, params });
                        }
                    }
                }
            }
        });
        if snapshot.drawings.is_empty() {
            widgets::empty_state(ui, NONE.get(language), theme);
            return done;
        }
        let are_several = snapshot.plan_sets.len() > 1;
        let missing = snapshot.plan_sets.iter();
        let missing = missing.filter_map(|set| Some((set, set.missing.as_ref()?)));
        let missing: Vec<_> = missing.collect();
        if !missing.is_empty() {
            let rows = table::HEADER + ROWS_IN_SIGHT * size::ROW;
            let most = (ui.available_height() - rows).max(NOTE);
            let area = egui::ScrollArea::vertical().id_salt("missing plans");
            area.max_height(most)
                .min_scrolled_height(NOTE)
                .show(ui, |ui| {
                    for (set, missing) in missing {
                        let mut text = missing.get(language).to_owned();
                        if are_several {
                            text = format!("{}: {text}", set.name);
                        }
                        let way = missing.next.as_deref();
                        let label = way.map_or(ADD, |way| way.label);
                        let is_added =
                            ui.push_id(set.id, |ui| note(ui, &text, label, (theme, language)));
                        if is_added.inner {
                            let (id, params) = match way {
                                Some(way) => (way.id, Value::Object(way.params.clone())),
                                None => ("drawing.permit", json!({ "set": set.id.to_string() })),
                            };
                            done.requests.push(Request { id, params });
                        }
                    }
                });
        }
        let column = |key, label: Text, least, grow| Column {
            key,
            label: label.get(language),
            unit: "",
            least,
            grow,
            right: false,
        };
        let columns = [
            column("name", texts::NAME, 170.0, 2.0),
            column("number", NUMBER, 90.0, 1.0),
            column("paper", PAPER, 80.0, 0.0),
            column("scale", SCALE, 80.0, 0.0),
        ];
        grid.header(ui, &columns, theme, language);
        let entries = sorted(snapshot.plan_entries(), grid, snapshot);
        let lines = folding.lines(&entries);
        if grid.order.len() != lines.len() {
            grid.order = (0..lines.len()).collect();
        }
        let row = here.and_then(|here| {
            let whole = match here {
                // Its set was folded.
                Line::Item { group, .. } => Line::Head(group),
                here => here,
            };
            let find = |wanted: Line| lines.iter().position(|line| *line == wanted);
            find(here).or_else(|| find(whole))
        });
        let row = row
            .unwrap_or(grid.cursor)
            .min(lines.len().saturating_sub(1));
        (grid.cursor, grid.anchor) = (row, row);

        let table = TableView {
            name: ListTab::Drawings.name(),
            label: texts::DRAWINGS.get(language),
            columns: &columns,
            footer: 0.0,
            theme,
            language,
        };
        let mut turned = None;
        if ui.memory(|memory| memory.has_focus(ListTab::Drawings.entry())) {
            let pressed = |key| ui.input_mut(|input| input.consume_key(Modifiers::COMMAND, key));
            for (key, unfolds) in [(Key::ArrowRight, true), (Key::ArrowLeft, false)] {
                if let Some(Line::Head(set)) = lines.get(grid.cursor)
                    && pressed(key)
                    && folding.is_unfolded(*set) != unfolds
                {
                    turned = Some(*set);
                }
            }
        }
        let asleep = |set: &PlanSetView| {
            let plans = set.plans.iter();
            let plans = plans.filter_map(|id| snapshot.plan_numbered(*id));
            plans.filter(|plan| plan.asleep.is_some()).count()
        };
        folding.begin(ui.ctx());
        let folding = RefCell::new(folding);
        let look = |grid: &Grid, row: usize| {
            let Some(line) = lines.get(row) else {
                return RowLook::default();
            };
            let selected = row == grid.cursor;
            match *line {
                Line::Head(id) => RowLook {
                    selected,
                    strong: true,
                    label: snapshot
                        .plan_set(id)
                        .map(|set| said_set(set, asleep(set), language))
                        .unwrap_or_default(),
                    ..RowLook::default()
                },
                Line::Single(id) | Line::Item { id, .. } => {
                    let plan = snapshot.plan_numbered(id);
                    let why = plan.and_then(|plan| plan.asleep.as_ref());
                    let is_sheet = matches!(line, Line::Item { .. });
                    let how = is_sheet.then(|| HOW.get(language));
                    RowLook {
                        selected,
                        quiet: why.is_some() || folding.borrow().is_pulled(*line),
                        label: plan.map(|plan| plan.name.clone()).unwrap_or_default(),
                        hint: why.map(|why| why.get(language)).or(how).map(str::to_owned),
                        ..RowLook::default()
                    }
                }
            }
        };
        let cell = |_: &Grid, row: usize, cell: &CellPlace<'_>| {
            let Some(line) = lines.get(row) else { return };
            let key = cell.column.key;
            let (id, indent) = match *line {
                Line::Head(id) => {
                    let Some(set) = snapshot.plan_set(id).filter(|_| key == "name") else {
                        return;
                    };
                    let icon = if folding.borrow().is_unfolded(id) {
                        Icon::Unfolded
                    } else {
                        Icon::Folded
                    };
                    let centre = pos2(cell.rect.left() + 7.0, cell.rect.center().y);
                    cell.icon(centre, icon, None);
                    let text = said_set(set, asleep(set), language);
                    let place = cell.from(cell.rect.left() + INDENT);
                    icon_and_text(&place, Icon::PlanSet, &text);
                    return;
                }
                Line::Item { id, .. } => (id, 2.0 * INDENT),
                Line::Single(id) => (id, 0.0),
            };
            let Some(plan) = snapshot.plan_numbered(id) else {
                return;
            };
            match (key, &plan.asleep) {
                ("name", _) => {
                    let place = cell.from(cell.rect.left() + indent);
                    icon_and_text(&place, Icon::Drawing, &plan.name);
                }
                // The reason stands where its number was, over what does not matter now.
                ("number", Some(why)) => cell.to_the_end().text(why.get(language)),
                (_, Some(_)) => {}
                ("number", None) => cell.text(&plan.number),
                ("paper", _) => cell.text(&plan.paper),
                _ => cell.text(&scale(plan.scale, language)),
            }
        };
        let mut is_double = false;
        let mut asked = None;
        let own = |response: &Response, row: usize| {
            let Some(line) = lines.get(row) else { return };
            folding.borrow_mut().row(row, *line, response);
            is_double |= response.double_clicked();
            if let Line::Head(set) = line
                && response.clicked()
                && !response.double_clicked()
            {
                turned = Some(*set);
            }
            if response.secondary_clicked() {
                asked = Some(row);
            }
            let chosen = menu(response, *line, snapshot, (theme, language));
            done.requests.extend(chosen);
        };
        let sense = (egui::Sense::click_and_drag(), own);
        let area = ui.available_rect_before_wrap();
        let act = table.show_with(ui, grid, look, cell, sense);
        let folding = folding.into_inner();
        match act {
            None | Some(Act::All | Act::Switch(_)) => {}
            Some(Act::Go { row, .. } | Act::Toggle(row)) => {
                grid.go(row, false);
            }
            Some(Act::Open(row)) => {
                grid.go(row, false);
                match lines.get(row) {
                    // The first of two clicks has turned it.
                    Some(Line::Head(set)) if !is_double => turned = Some(*set),
                    Some(Line::Single(id) | Line::Item { id, .. }) => done.requests.push(open(*id)),
                    _ => {}
                }
            }
        }
        if let Some(row) = asked {
            grid.go(row, false);
        }
        let (ordered, reveal) = folding.pull(ui, area, &lines, theme);
        if let Some(row) = reveal {
            grid.rows.reveal(row);
        }
        *here = lines.get(grid.cursor).copied();
        if let Some(ordered) = ordered {
            let plans = ordered.items.iter().map(u64::to_string);
            let plans: Vec<String> = plans.collect();
            done.requests.push(Request {
                id: SET,
                params: json!({ "set": ordered.group.to_string(), "drawings": plans }),
            });
        }
        if let Some(set) = turned {
            folding.turn(set);
        }
        done
    }
}
