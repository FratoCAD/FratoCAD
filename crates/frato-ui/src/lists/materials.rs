//! The list of materials: the table on the left with where each row comes from, the values of the
//! chosen row on the right to change.

use egui::UiBuilder;
use frato_command::{MaterialView, ParamKind};

use super::*;
use crate::grains;

const SET: &str = "material.set";
/// The least width for the table beside the values; below it they stand under it.
const BESIDE: f32 = 720.0;
const TABLE: f32 = 590.0;

#[derive(Debug, Default)]
pub(super) struct Materials {
    grid: Grid,
    /// The name of the row that a click went to.
    chosen: Option<String>,
    fields: Fields,
    /// A name that is typed for a copy of the chosen row.
    copy: String,
    /// Only the rows of this kind are shown.
    only: Option<String>,
}

/// `42,5` and `1 200`: numbers as the reader writes them.
fn number(value: f64, language: Language) -> String {
    format::decimal(value, if value.fract() == 0.0 { 0 } else { 1 }, language)
}

/// The label of the column; the unit says the rest.
const LAMBDA: Text = Text::new("λ", "λ");

/// As many decimals as the value has, like `0,035`.
fn exact(value: f64, language: Language) -> String {
    let text = value.to_string();
    match language {
        Language::German => text.replace('.', ","),
        Language::English => text,
    }
}

/// `0,25/25` for the reader.
fn both(text: &str, language: Language) -> String {
    match language {
        Language::German => text.replace('.', ","),
        Language::English => text.to_owned(),
    }
}

/// The kinds of materials in the order of lists.
fn kinds(snapshot: &Snapshot) -> &'static [frato_command::Choice] {
    let params = snapshot.spec(SET).map_or(&[][..], |spec| spec.params);
    let kind = params.iter().find(|param| param.name == "kind");
    match kind.map(|param| param.kind) {
        Some(ParamKind::Choice(kinds)) => kinds,
        _ => &[],
    }
}

/// A price per unit as somebody typed it, with two decimals at least if it has any: `80`, `2,50` and `2,335`.
fn price(value: f64, language: Language) -> String {
    let text = exact(value, language);
    let decimals = text
        .split_once([',', '.'])
        .map(|(_, decimals)| decimals.len());
    text + if decimals == Some(1) { "0" } else { "" }
}

fn price_text(row: &MaterialView, language: Language) -> String {
    let (Some(value), Some(unit)) = (row.price, row.unit) else {
        return String::new();
    };
    let unit = match unit {
        "m3" => "m³",
        "m2" => "m²",
        "piece" => texts::PIECE.get(language),
        unit => unit,
    };
    format!("{} / {unit}", price(value, language))
}

fn source(row: &MaterialView, language: Language) -> &str {
    match language {
        Language::German => &row.source_de,
        Language::English => &row.source,
    }
}

fn origin(row: &MaterialView, language: Language) -> &'static str {
    match row.layer {
        "drawing" => texts::OF_DRAWING.get(language),
        "profile" => texts::OF_PROFILE.get(language),
        _ => texts::BUILT_IN.get(language),
    }
}

impl Lists {
    pub(super) fn material_list(
        &mut self,
        ui: &mut Ui,
        snapshot: &Snapshot,
        theme: &Theme,
        language: Language,
    ) -> Done {
        let own = &mut self.materials;
        let shown = |row: &MaterialView| shown_name(row, language);
        let kinds = kinds(snapshot);
        // Rows of one's own stand on top, then what a carpenter looks for first.
        let mut rows: Vec<&MaterialView> = snapshot.materials.iter().collect();
        rows.sort_by(|a, b| {
            let place = |row: &MaterialView| {
                let kind = kinds.iter().position(|kind| kind.key == row.kind);
                (row.layer == "own", kind)
            };
            place(a)
                .cmp(&place(b))
                .then_with(|| compare_texts(&shown(a), &shown(b)))
        });
        bar(ui, |ui| {
            let of = |choice: &frato_command::Choice| choice.label.get(language);
            let all = texts::ALL_KINDS.get(language);
            let now = kinds
                .iter()
                .find(|kind| own.only.as_deref() == Some(kind.key));
            let names = std::iter::once(all).chain(kinds.iter().map(of));
            let label = texts::SHOWN_KIND.get(language);
            let id = ("shown kind of material", label);
            if let Some(at) = choose_labelled(ui, id, now.map_or(all, of), names, theme) {
                let kind = at.checked_sub(1).and_then(|at| kinds.get(at));
                own.only = kind.map(|kind| kind.key.to_owned());
            }
        });
        if let Some(only) = &own.only {
            rows.retain(|row| row.kind == only);
        }
        let text = |row: &MaterialView, key: &str| match key {
            "name" => shown(row),
            "class" => row.class.clone(),
            "density" => number(row.density, language),
            "lambda" => row
                .lambda
                .map_or_else(String::new, |value| exact(value, language)),
            "price" => price_text(row, language),
            _ => origin(row, language).to_owned(),
        };
        let column = |key, label: Text, unit, least, grow, right| Column {
            key,
            label: label.get(language),
            unit,
            least,
            grow,
            right,
        };
        let columns = [
            column("name", texts::NAME, "", 130.0, 2.0, false),
            column("class", texts::STRENGTH_CLASS, "", 70.0, 0.0, false),
            column("density", texts::DENSITY, "kg/m³", 105.0, 0.0, true),
            column("lambda", LAMBDA, "W/(mK)", 90.0, 0.0, true),
            column("price", texts::PRICE, "", 90.0, 0.0, true),
            column("origin", texts::ORIGIN, "", 90.0, 1.0, false),
        ];
        let area = ui.available_rect_before_wrap();
        let (left, right) = if area.width() >= BESIDE {
            area.split_left_right_at_x(area.left() + TABLE.min(area.width() * 0.6))
        } else {
            area.split_top_bottom_at_y(area.top() + area.height() * 0.5)
        };
        let part = |ui: &mut Ui, rect: Rect| {
            let mut part = ui.new_child(UiBuilder::new().max_rect(rect));
            part.set_clip_rect(rect.intersect(ui.clip_rect()));
            part
        };
        let mut table = part(ui, left);
        let grid = &mut own.grid;
        grid.header(&mut table, &columns, theme, language);
        grid.arrange(rows.len(), |a, b, key| {
            let (Some(a), Some(b)) = (rows.get(a), rows.get(b)) else {
                return Ordering::Equal;
            };
            let value = |row: &MaterialView| match key {
                "density" => Some(row.density),
                "lambda" => row.lambda,
                "price" => row.price,
                _ => None,
            };
            match (value(a), value(b)) {
                (Some(a), Some(b)) => a.total_cmp(&b),
                (None, None) => compare_texts(&text(a, key), &text(b, key)),
                (a, b) => a.is_none().cmp(&b.is_none()),
            }
        });
        let row_at = |grid: &Grid, at: usize| rows.get(*grid.order.get(at)?).copied();
        let view = TableView {
            name: ListTab::Materials.name(),
            label: texts::MATERIALS.get(language),
            columns: &columns,
            footer: 0.0,
            theme,
            language,
        };
        let chosen_name = own.chosen.clone();
        let is_chosen =
            |row: &MaterialView| !row.hidden && Some(row.name.as_str()) == chosen_name.as_deref();
        let look = |grid: &Grid, at: usize| {
            let Some(row) = row_at(grid, at) else {
                return RowLook::default();
            };
            RowLook {
                selected: is_chosen(row),
                quiet: row.layer == "own" || row.hidden,
                label: shown(row),
                ..RowLook::default()
            }
        };
        let act = view.show(&mut table, grid, look, |grid, at, cell| {
            if let Some(row) = row_at(grid, at) {
                cell.text(&text(row, cell.column.key));
            }
        });
        if let Some(Act::Go { row, .. } | Act::Toggle(row) | Act::Open(row)) = act {
            grid.go(row, false);
            own.chosen = row_at(grid, row).map(|row| row.name.clone());
        }
        let line = Stroke::new(stroke::LINE, theme.line);
        if area.width() >= BESIDE {
            ui.painter().vline(right.left(), right.y_range(), line);
        } else {
            ui.painter().hline(right.x_range(), right.top(), line);
        }
        let mut done = Done::default();
        let chosen = rows.iter().copied().find(|row| is_chosen(row));
        if let Some(row) = chosen {
            let missed = &mut self.missed;
            ScrollArea::vertical()
                .id_salt("values of the material")
                .auto_shrink([false, false])
                .show(&mut part(ui, right), |ui| {
                    let asked = own.values(ui, row, snapshot, theme, language, missed);
                    done.requests.extend(asked);
                });
        }
        ui.advance_cursor_after_rect(area);
        done
    }
}

impl Materials {
    /// The values of a row. Whatever is changed becomes a row of the drawing.
    fn values(
        &mut self,
        ui: &mut Ui,
        row: &MaterialView,
        snapshot: &Snapshot,
        theme: &Theme,
        language: Language,
        missed: &mut Option<Message>,
    ) -> Vec<Request> {
        let mut requests = Vec::new();
        let mut set = |more: &[(&str, Value)]| {
            let mut params = serde_json::Map::new();
            params.insert("name".to_owned(), json!(row.name));
            for (key, value) in more {
                params.insert((*key).to_owned(), value.clone());
            }
            requests.push(Request {
                id: SET,
                params: Value::Object(params),
            });
        };
        let params = snapshot.spec(SET).map_or(&[][..], |spec| spec.params);
        let current = |name: &str| match name {
            "kind" => json!(row.kind),
            "grain" => json!(row.grain),
            "unit" => row.unit.map_or(Value::Null, |unit| json!(unit)),
            _ => Value::Null,
        };
        let mut wanted: Option<(&'static str, Value)> = None;
        // A price needs to say what it is for; a row without one is priced by the cubic metre.
        let mut also: Option<(&'static str, Value)> = None;
        bar(ui, |ui| {
            let title = shown_name(row, language);
            ui.label(egui::RichText::new(title).color(theme.ink));
        });
        bar(ui, |ui| {
            for param in params {
                let ParamKind::Choice(choices) = param.kind else {
                    continue;
                };
                if !matches!(param.name, "kind" | "grain" | "unit") {
                    continue;
                }
                let label = texts::short_label(param, language);
                let of = |choice: &frato_command::Choice| choice.label.get(language);
                let now = current(param.name);
                let shown = choices.iter().find(|choice| now == choice.key);
                let shown = shown.map_or("", of);
                let at = if param.name == "grain" {
                    // The picture says the rest, and takes the room.
                    let label = texts::GRAIN.get(language);
                    let ctx = ui.ctx().clone();
                    let names = choices.iter().map(|choice| {
                        let is_own = choice.key == row.grain;
                        let shown = if is_own { row.pattern } else { choice.key };
                        (of(choice), grains::picture(&ctx, shown, &row.colour))
                    });
                    choose_pictured(ui, (param.name, label), shown, names, theme)
                } else {
                    let names = choices.iter().map(of);
                    choose_labelled(ui, (param.name, label), shown, names, theme)
                };
                if let Some(choice) = at.and_then(|at| choices.get(at)) {
                    wanted = Some((param.name, json!(choice.key)));
                }
            }
        });
        let price = row.price.map(|value| price(value, language));
        // With the signs of the language, in which the session reads them.
        let own = |text: &str| both(text, language);
        let (sections, stock, mu, sd) = (
            own(&row.sections),
            own(&row.stock),
            own(&row.mu),
            own(&row.sd),
        );
        let present = [
            fields::text(
                "density",
                texts::DENSITY,
                84.0,
                &number(row.density, language),
            ),
            fields::text(
                "lambda",
                texts::LAMBDA,
                84.0,
                &row.lambda.map_or_else(String::new, |v| exact(v, language)),
            ),
            fields::text("mu", texts::MU, 84.0, &mu),
            fields::text(
                "heat_capacity",
                texts::HEAT_CAPACITY,
                84.0,
                &row.capacity
                    .map_or_else(String::new, |v| exact(v, language)),
            ),
            fields::text("sd", texts::SD, 84.0, &sd),
            fields::text("price", texts::PRICE, 84.0, &price.unwrap_or_default()),
            fields::text("class", texts::STRENGTH_CLASS, 84.0, &row.class),
            fields::text("sections", texts::USUAL_SECTIONS, 220.0, &sections),
            fields::text("stock_lengths", texts::STOCK_LENGTHS, 170.0, &stock),
            fields::text("colour", texts::COLOUR, 84.0, &row.colour),
            fields::text("source", texts::SOURCE, 220.0, source(row, language)),
        ];
        let of = (texts::MATERIAL.get(language), row.name.as_str());
        self.fields.below(ui, theme, |fields, ui| {
            if let Some((key, text)) = fields.show(ui, of, &present, theme, language) {
                // A price is cleared with nothing in it; the other values keep their row.
                if key == "price" && text.is_empty() {
                    wanted = Some(("clear_price", json!(true)));
                } else if matches!(key, "lambda" | "heat_capacity") && text.is_empty() {
                    wanted = Some((key, json!(0)));
                } else if matches!(key, "mu" | "sd") && text.is_empty() {
                    wanted = Some((key, json!("")));
                } else if let Some(value) =
                    fields.read((SET, key), &text, (snapshot, language), missed)
                {
                    if key == "price" && row.unit.is_none() {
                        also = Some(("unit", json!("m3")));
                    }
                    wanted = Some((key, value));
                }
            }
        });
        if let Some(first) = wanted {
            set(&[Some(first), also]
                .into_iter()
                .flatten()
                .collect::<Vec<_>>());
        }
        // What else can be done with the row.
        let mut more = Vec::new();
        bar(ui, |ui| {
            let keep = texts::KEEP_FOR_ALL.get(language);
            if row.layer != "profile"
                && widgets::text_button(ui, theme, keep, None, false).clicked()
            {
                more.push(Request {
                    id: "material.keep",
                    params: json!({ "name": row.name }),
                });
            }
            let delete = match row.layer {
                "drawing" => Some((texts::DELETE_ROW, json!({ "name": row.name }))),
                "profile" => Some((
                    texts::TAKE_FROM_PROFILE,
                    json!({ "name": row.name, "kept": true }),
                )),
                _ => None,
            };
            if let Some((label, params)) = delete
                && widgets::text_button(ui, theme, label.get(language), None, false).clicked()
            {
                more.push(Request {
                    id: "material.delete",
                    params,
                });
            }
        });
        requests.extend(more);
        let name = format!(
            "{}: {}",
            texts::MATERIAL.get(language),
            texts::COPY_AS.get(language)
        );
        bar(ui, |ui| {
            let look = widgets::FieldLook {
                name: &name,
                hint: texts::COPY_AS.get(language),
                unit: "",
                failed: false,
            };
            let response = widgets::text_field(ui, &mut self.copy, 170.0, look, theme);
            let typed = self.copy.trim().to_owned();
            if response.lost_focus() && !typed.is_empty() {
                requests.push(Request {
                    id: SET,
                    params: json!({
                        "name": typed, "density": row.density, "kind": row.kind,
                        "grain": row.grain, "class": row.class,
                        "sections": sections, "stock_lengths": stock,
                        "lambda": row.lambda.unwrap_or(0.0), "mu": mu,
                        "heat_capacity": row.capacity.unwrap_or(0.0), "sd": sd,
                    }),
                });
                self.copy.clear();
            }
        });
        requests
    }
}

fn shown_name(row: &MaterialView, language: Language) -> String {
    match language {
        Language::German if !row.name_de.is_empty() => row.name_de.clone(),
        _ => row.name.clone(),
    }
}
