//! What can be seen, by the values of an attribute: how many elements have each of them, and a switch that hides them.

use std::collections::BTreeMap;

use super::*;
use crate::table::SWITCH;
use crate::window::SHOW;

/// The attributes one can go by, as `edit.show` calls them.
const BY: [(&str, Text); 5] = [
    ("kind", texts::KIND),
    ("storey", texts::STOREY),
    ("group", texts::GROUP),
    ("name", texts::NAME),
    ("material", texts::MATERIAL),
];

#[derive(Debug, Default)]
pub(super) struct Values {
    grid: Grid,
    /// The attribute; none for the saved views.
    by: Option<&'static str>,
}

/// One value with the elements that have it.
struct Row {
    /// As the command takes it; empty for the elements that have none.
    value: String,
    label: String,
    icon: Option<Icon>,
    ids: Vec<u64>,
    visible: usize,
    selected: usize,
}

impl Row {
    /// `mode` is `None` for the switch, which shows all of them if any is hidden.
    fn show(&self, by: &str, mode: Option<&str>) -> Request {
        let is_whole = self.visible == self.ids.len();
        let mode = mode.unwrap_or(if is_whole { "hide" } else { "show" });
        Request {
            id: SHOW,
            params: json!({ "by": by, "value": self.value, "mode": mode }),
        }
    }
}

/// The values in the order of the alphabet, storeys from the lowest one up, and what has no value at the end.
fn rows(by: &str, snapshot: &Snapshot, language: Language) -> Vec<Row> {
    let mut found: BTreeMap<(usize, String), Row> = BTreeMap::new();
    for element in &snapshot.elements {
        let kind = kind_text(element.kind);
        let value = match by {
            "kind" => kind.en,
            "storey" => &element.storey,
            "group" => &element.group,
            "name" => &element.name,
            _ => &element.material,
        };
        let value = value.trim();
        let key = value.to_lowercase();
        let place = if value.is_empty() {
            usize::MAX
        } else if by == "storey" {
            let mut storeys = snapshot.storeys.iter();
            let place = storeys.position(|name| name.trim().to_lowercase() == key);
            place.unwrap_or(snapshot.storeys.len())
        } else {
            0
        };
        let row = found.entry((place, key)).or_insert_with(|| Row {
            value: value.to_owned(),
            label: match by {
                _ if value.is_empty() => texts::WITHOUT.get(language).to_owned(),
                "kind" => kind.get(language).to_owned(),
                _ => value.to_owned(),
            },
            icon: (by == "kind").then(|| kind_icon(element.kind)),
            ids: Vec::new(),
            visible: 0,
            selected: 0,
        });
        row.ids.push(element.id);
        row.visible += usize::from(element.visible);
        row.selected += usize::from(element.selected);
    }
    found.into_values().collect()
}

impl Values {
    /// Whether the saved views stand there and not the values of an attribute.
    pub fn is_of_saved(&self) -> bool {
        self.by.is_none()
    }
}

impl Lists {
    /// The plans, the saved views, or the values of one attribute. A row above them says which.
    pub(super) fn views_and_values(
        &mut self,
        ui: &mut Ui,
        snapshot: &Snapshot,
        tab: &mut ListTab,
        theme: &Theme,
        language: Language,
    ) -> Done {
        let own = &mut self.values;
        bar(ui, |ui| {
            let label = texts::DRAWINGS.get(language);
            let is_on = *tab == ListTab::Drawings;
            if widgets::choice(ui, label, is_on, Role::RadioButton, theme) {
                *tab = ListTab::Drawings;
            }
            let saved = (None, texts::SAVED_VIEWS);
            let attributes = BY.iter().map(|(by, label)| (Some(*by), *label));
            for (by, label) in std::iter::once(saved).chain(attributes) {
                let label = label.get(language);
                let is_on = *tab == ListTab::Views && by == own.by;
                if widgets::choice(ui, label, is_on, Role::RadioButton, theme) {
                    *tab = ListTab::Views;
                    own.by = by;
                    own.grid = Grid::default();
                }
            }
        });
        if *tab == ListTab::Drawings {
            return self.drawing_list(ui, snapshot, theme, language);
        }
        match own.by {
            Some(by) => self.value_list(ui, by, snapshot, theme, language),
            None => self.view_list(ui, snapshot, theme, language),
        }
    }

    fn value_list(
        &mut self,
        ui: &mut Ui,
        by: &str,
        snapshot: &Snapshot,
        theme: &Theme,
        language: Language,
    ) -> Done {
        let own = &mut self.values;
        let mut done = Done::default();
        let rows = rows(by, snapshot, language);
        if rows.is_empty() {
            widgets::empty_state(ui, texts::EMPTY_MODEL.get(language), theme);
            return done;
        }
        let column = |key, label: &Text, least, grow, right| Column {
            key,
            label: label.get(language),
            unit: "",
            least,
            grow,
            right,
        };
        let title = BY.iter().find(|(own, _)| *own == by);
        let title = title.map_or(texts::NAME, |(_, title)| *title);
        let columns = [
            column(SWITCH, &texts::VISIBLE, 68.0, 0.0, false),
            column("value", &title, 190.0, 1.0, false),
            column("count", &texts::COUNT, 80.0, 0.0, true),
            column("hidden", &texts::OF_THEM_HIDDEN, 110.0, 0.0, true),
        ];
        let grid = &mut own.grid;
        grid.header(ui, &columns, theme, language);
        let hidden = |row: &Row| row.ids.len() - row.visible;
        grid.arrange(rows.len(), |a, b, key| match (rows.get(a), rows.get(b)) {
            (Some(a), Some(b)) => match key {
                "count" => a.ids.len().cmp(&b.ids.len()),
                "hidden" | SWITCH => hidden(a).cmp(&hidden(b)),
                _ => Ordering::Equal,
            },
            _ => Ordering::Equal,
        });
        let table = TableView {
            name: "values",
            label: title.get(language),
            columns: &columns,
            footer: 0.0,
            theme,
            language,
        };
        let row_of = |grid: &Grid, row: usize| rows.get(*grid.order.get(row)?);
        let is_selected = |row: &Row| row.selected == row.ids.len();
        let look = |grid: &Grid, row: usize| {
            let Some(row) = row_of(grid, row) else {
                return RowLook::default();
            };
            RowLook {
                selected: is_selected(row),
                partly: row.selected > 0,
                quiet: row.visible == 0,
                label: row.label.clone(),
                ..RowLook::default()
            }
        };
        let act = table.show(ui, grid, look, |grid, row, cell| {
            let Some(row) = row_of(grid, row) else { return };
            match cell.column.key {
                SWITCH => {
                    let icon = if row.visible > 0 {
                        Icon::Eye
                    } else {
                        Icon::EyeOff
                    };
                    let centre = pos2(cell.rect.left() + 10.0, cell.rect.center().y);
                    cell.icon(centre, icon, None);
                }
                "value" => match row.icon {
                    Some(icon) => icon_and_text(cell, icon, &row.label),
                    None => cell.text(&row.label),
                },
                "count" => cell.text(&row.ids.len().to_string()),
                _ if hidden(row) > 0 => cell.text(&hidden(row).to_string()),
                _ => {}
            }
        });
        match act {
            None => {}
            Some(Act::All) => done.requests.push(select("all", &[])),
            Some(Act::Switch(at)) => {
                (grid.cursor, grid.anchor) = (at, at);
                done.requests
                    .extend(row_of(grid, at).map(|row| row.show(by, None)));
            }
            Some(Act::Open(at)) => {
                grid.go(at, false);
                done.requests
                    .extend(row_of(grid, at).map(|row| row.show(by, Some("isolate"))));
            }
            Some(Act::Toggle(at)) => {
                (grid.cursor, grid.anchor) = (at, at);
                if let Some(row) = row_of(grid, at) {
                    let mode = if is_selected(row) { "remove" } else { "add" };
                    done.requests.push(select(mode, &row.ids));
                }
            }
            Some(Act::Go { row, extend }) => {
                let range = grid.go(row, extend);
                let ids = range.filter_map(|at| Some(&row_of(grid, at)?.ids));
                let ids: Vec<u64> = ids.flatten().copied().collect();
                done.requests.push(select("replace", &ids));
            }
        }
        done
    }
}
