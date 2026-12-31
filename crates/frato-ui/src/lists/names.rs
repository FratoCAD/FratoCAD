//! The table of names: how parts of a name are treated in lists and files.

use frato_command::{NameView, ParamKind};

use super::*;

const SET: &str = "name.set";

#[derive(Debug, Default)]
pub(super) struct Names {
    grid: Grid,
    /// The row of one's own that a click went to.
    chosen: Option<String>,
    fields: Fields,
}

/// The oversize in length, width and height, and to what the length is rounded up.
fn oversize(name: &NameView, language: Language) -> String {
    let number = |value: f64| format::decimal(value, 1, language);
    let mut parts = Vec::new();
    if name.add.iter().any(|add| *add > 0.0) {
        let add = name.add.map(|add| format!("+{}", number(add)));
        parts.push(add.join(" / "));
    }
    if name.round_to > 0.0 {
        let to = texts::ROUNDED_TO.get(language);
        parts.push(format!("{to} {}", number(name.round_to)));
    }
    parts.join(", ")
}

/// `#rrggbb`.
pub(super) fn colour(text: &str) -> Option<Color32> {
    let digits = text.strip_prefix('#').filter(|digits| digits.len() == 6)?;
    let part = |at: usize| u8::from_str_radix(digits.get(at..at + 2)?, 16).ok();
    Some(Color32::from_rgb(part(0)?, part(2)?, part(4)?))
}

impl Lists {
    pub(super) fn name_list(
        &mut self,
        ui: &mut Ui,
        snapshot: &Snapshot,
        theme: &Theme,
        language: Language,
    ) -> Done {
        let names = &snapshot.names;
        let own = &mut self.names;
        // The command knows what its values are called.
        let label = |param: &str, key: &str| {
            let params = snapshot.spec(SET).map_or(&[][..], |spec| spec.params);
            let param = params.iter().find(|own| own.name == param);
            let choices = match param.map(|param| param.kind) {
                Some(ParamKind::Choice(choices) | ParamKind::Choices(choices)) => choices,
                _ => &[],
            };
            let choice = choices.iter().find(|choice| choice.key == key);
            let label = choice.map_or(key, |choice| choice.label.get(language));
            texts::split_label(label).0.to_owned()
        };
        let text = |name: &NameView, key: &str| match key {
            "pattern" => name.pattern.clone(),
            "origin" if name.built_in => texts::BUILT_IN.get(language).to_owned(),
            "origin" => texts::OWN.get(language).to_owned(),
            "role" => name.role.map_or(String::new(), |role| label("role", role)),
            "ifc" => name.ifc.map_or(String::new(), |ifc| label("ifc", ifc)),
            "lists" => match &name.lists {
                None => texts::ALL_LISTS.get(language).to_owned(),
                Some(lists) => {
                    let lists = lists.iter().map(|list| label("lists", list));
                    lists.collect::<Vec<_>>().join(", ")
                }
            },
            "oversize" => oversize(name, language),
            _ => name.colour.clone().unwrap_or_default(),
        };
        let column = |key, label: Text, unit, least, grow| Column {
            key,
            label: label.get(language),
            unit,
            least,
            grow,
            right: false,
        };
        let columns = [
            column("pattern", texts::NAME, "", 130.0, 2.0),
            column("ifc", texts::IFC_CLASS, "", 100.0, 1.0),
            column("role", texts::ROLE, "", 100.0, 1.0),
            column("lists", texts::IN_LISTS, "", 130.0, 2.0),
            column("oversize", texts::OVERSIZE, "mm", 150.0, 1.0),
            column("colour", texts::COLOUR, "", 90.0, 0.0),
            column("origin", texts::ORIGIN, "", 90.0, 0.0),
        ];
        let grid = &mut own.grid;
        grid.header(ui, &columns, theme, language);
        grid.arrange(names.len(), |a, b, key| {
            let text = |index: usize| names.get(index).map(|name| text(name, key).to_lowercase());
            text(a).cmp(&text(b))
        });
        let name_of = |grid: &Grid, row: usize| names.get(*grid.order.get(row)?);
        let chosen_name = own.chosen.clone();
        let is_chosen = |name: &NameView| {
            !name.built_in && Some(name.pattern.as_str()) == chosen_name.as_deref()
        };
        let chosen = names.iter().find(|name| is_chosen(name));
        let view = TableView {
            name: ListTab::Names.name(),
            label: texts::NAMES.get(language),
            columns: &columns,
            footer: chosen.map_or(0.0, |_| own.fields.room(ui)),
            theme,
            language,
        };
        let look = |grid: &Grid, row: usize| {
            let Some(name) = name_of(grid, row) else {
                return RowLook::default();
            };
            RowLook {
                selected: is_chosen(name),
                quiet: name.built_in,
                label: name.pattern.clone(),
                ..RowLook::default()
            }
        };
        let act = view.show(ui, grid, look, |grid, row, cell| {
            let Some(name) = name_of(grid, row) else {
                return;
            };
            let shown = text(name, cell.column.key);
            if cell.column.key == "colour"
                && let Some(paint) = colour(&shown)
            {
                cell.from(cell.swatch(paint).right() + 6.0).text(&shown);
            } else {
                cell.text(&shown);
            }
        });
        if let Some(Act::Go { row, .. } | Act::Toggle(row) | Act::Open(row)) = act {
            grid.go(row, false);
            own.chosen = name_of(grid, row).map(|name| name.pattern.clone());
        }
        let mut done = Done::default();
        if let Some(name) = chosen {
            let delete = own.fields.below(ui, theme, |_, ui| {
                let label = texts::DELETE_ROW.get(language);
                widgets::text_button(ui, theme, label, None, false).clicked()
            });
            if delete {
                done.requests.push(Request {
                    id: "name.delete",
                    params: json!({ "pattern": name.pattern }),
                });
            }
        }
        done
    }
}
