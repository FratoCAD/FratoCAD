//! The saved views: what is shown, from where, and how.

use frato_command::SavedViewView;

use super::*;

#[derive(Debug, Default)]
pub(super) struct Views {
    grid: Grid,
    /// The name for the next one, as it is typed.
    name: String,
}

impl Lists {
    pub(super) fn view_list(
        &mut self,
        ui: &mut Ui,
        snapshot: &Snapshot,
        theme: &Theme,
        language: Language,
    ) -> Done {
        let views = &snapshot.views;
        let own = &mut self.views;
        let mut done = Done::default();
        let mut ask = |id: &'static str, params: Value| {
            done.requests.push(Request { id, params });
        };
        let here = own.grid.order.get(own.grid.cursor);
        let here = here.and_then(|index| views.get(*index));
        bar(ui, |ui| {
            let label = texts::NAME_OF_VIEW.get(language);
            let next = next_name(views, language);
            let look = widgets::FieldLook {
                name: label,
                hint: &next,
                unit: "",
                failed: false,
            };
            let name = &mut own.name;
            let field = ui.horizontal(|ui| widgets::text_field(ui, name, 190.0, look, theme));
            let field = field.inner;
            let entered =
                field.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter));
            let keep = texts::KEEP_VIEW.get(language);
            if widgets::text_button(ui, theme, keep, None, false).clicked() || entered {
                let name = match own.name.trim() {
                    "" => next.as_str(),
                    name => name,
                };
                ask("view.save", json!({ "name": name }));
                own.name.clear();
            }
            if let Some(view) = here {
                let show = texts::SHOW_VIEW.get(language);
                if widgets::text_button(ui, theme, show, None, false).clicked() {
                    ask("view.restore", json!({ "name": view.name }));
                }
                let add = texts::ADD_VIEW.get(language);
                if widgets::text_button(ui, theme, add, None, false).clicked() {
                    ask("view.restore", json!({ "name": view.name, "mode": "add" }));
                }
                let camera = texts::ONLY_CAMERA.get(language);
                if !view.scene.is_null()
                    && widgets::text_button(ui, theme, camera, None, false).clicked()
                {
                    ask(
                        "view.restore",
                        json!({ "name": view.name, "mode": "camera" }),
                    );
                }
                let delete = texts::DELETE_VIEW.get(language);
                if widgets::text_button(ui, theme, delete, None, false).clicked() {
                    ask("view.delete", json!({ "name": view.name }));
                }
            }
        });
        if views.is_empty() {
            widgets::empty_state(ui, texts::NO_VIEWS.get(language), theme);
            return done;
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
            column("name", texts::NAME, 150.0, 1.0),
            column("shows", texts::SHOWS, 190.0, 2.0),
        ];
        let grid = &mut own.grid;
        grid.header(ui, &columns, theme, language);
        grid.arrange(views.len(), |a, b, key| {
            match (views.get(a), views.get(b)) {
                (Some(a), Some(b)) if key == "name" => {
                    a.name.to_lowercase().cmp(&b.name.to_lowercase())
                }
                (Some(a), Some(b)) => {
                    shows(a, snapshot, language).cmp(&shows(b, snapshot, language))
                }
                _ => Ordering::Equal,
            }
        });
        let table = TableView {
            name: ListTab::Views.name(),
            label: texts::VIEWS.get(language),
            columns: &columns,
            footer: 0.0,
            theme,
            language,
        };
        let view = |grid: &Grid, row: usize| views.get(*grid.order.get(row)?);
        let look = |grid: &Grid, row: usize| RowLook {
            selected: row == grid.cursor,
            label: view(grid, row).map_or_else(String::new, |view| view.name.clone()),
            ..RowLook::default()
        };
        let act = table.show(ui, grid, look, |grid, row, cell| {
            let Some(view) = view(grid, row) else { return };
            if cell.column.key == "name" {
                icon_and_text(cell, Icon::RecallView, &view.name);
            } else {
                cell.text(&shows(view, snapshot, language));
            }
        });
        match act {
            None | Some(Act::All | Act::Switch(_)) => {}
            Some(Act::Go { row, .. } | Act::Toggle(row)) => {
                grid.go(row, false);
            }
            Some(Act::Open(row)) => {
                grid.go(row, false);
                if let Some(view) = view(grid, row) {
                    done.requests.push(Request {
                        id: "view.restore",
                        params: json!({ "name": view.name }),
                    });
                }
            }
        }
        done
    }
}

/// `Ansicht 3`, the first number that is free.
fn next_name(views: &[SavedViewView], language: Language) -> String {
    let word = texts::VIEW.get(language);
    let names = (1..=views.len() + 1).map(|number| format!("{word} {number}"));
    let mut free = names.filter(|name| views.iter().all(|view| view.name != *name));
    free.next().unwrap_or_else(|| word.to_owned())
}

/// What a view shows, in words.
fn shows(view: &SavedViewView, snapshot: &Snapshot, language: Language) -> String {
    if let Some((by, text)) = &view.filter {
        let named = |by: &str, text: &str| {
            let by = match by {
                "name" => texts::NAME,
                "group" => texts::GROUP,
                "storey" => texts::STOREY,
                "material" => texts::MATERIAL,
                _ => texts::ASSEMBLY,
            };
            format!("{}: {text}", by.get(language))
        };
        let joined = match by.as_str() {
            "all" => " + ",
            "any" => " / ",
            _ => return named(by, text),
        };
        let parts = text.split(';').filter_map(|part| part.split_once('='));
        let parts = parts.map(|(by, text)| named(by.trim(), text.trim()));
        return parts.collect::<Vec<_>>().join(joined);
    }
    let hidden = view.hidden.iter().flatten();
    let hidden = hidden.filter(|id| snapshot.element(**id).is_some()).count();
    if hidden == 0 {
        return texts::ALL_SHOWN.get(language).to_owned();
    }
    texts::hidden(hidden, language)
}
