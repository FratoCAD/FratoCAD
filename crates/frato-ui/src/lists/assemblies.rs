//! The assemblies of the drawing as a tree, with what can be done to the one that is chosen.

use frato_command::AssemblyView;

use super::*;

/// Deeper ones stand at the same place, so that their names can still be read.
const MOST_INDENT: usize = 8;

/// One row: an assembly, how deep it lies, and everything in it.
#[derive(Debug, Clone, PartialEq)]
struct Branch {
    id: u64,
    index: usize,
    depth: usize,
    /// The elements of this assembly and of those inside it.
    elements: Vec<u64>,
}

#[derive(Debug, Default)]
pub(super) struct Assemblies {
    grid: Grid,
    chosen: Option<u64>,
    fields: Fields,
}

/// The assemblies from the outermost inwards, each followed by those inside it.
fn branches(assemblies: &[AssemblyView]) -> Vec<Branch> {
    let index_of = |id: u64| assemblies.iter().position(|assembly| assembly.id == id);
    let roots = assemblies.iter().enumerate();
    let roots = roots.filter(|(_, assembly)| assembly.parent.is_none());
    // The next one to look at is the last one.
    let mut open: Vec<(usize, usize)> = roots.map(|(index, _)| (index, 0)).rev().collect();
    let mut seen = BTreeSet::new();
    let mut rows: Vec<Branch> = Vec::new();
    while let Some((index, depth)) = open.pop() {
        let Some(assembly) = assemblies.get(index).filter(|_| seen.insert(index)) else {
            continue;
        };
        // The rows above it that lie less and less deep are the assemblies around it.
        let mut deepest = depth;
        for row in rows.iter_mut().rev() {
            if row.depth < deepest {
                row.elements.extend(&assembly.elements);
                deepest = row.depth;
            }
            if deepest == 0 {
                break;
            }
        }
        rows.push(Branch {
            id: assembly.id,
            index,
            depth,
            elements: assembly.elements.clone(),
        });
        let children = assembly.children.iter().rev();
        open.extend(children.filter_map(|id| Some((index_of(*id)?, depth + 1))));
    }
    rows
}

impl Lists {
    pub(super) fn assembly_list(
        &mut self,
        ui: &mut Ui,
        snapshot: &Snapshot,
        theme: &Theme,
        language: Language,
    ) -> Done {
        let own = &mut self.assemblies;
        let all = &snapshot.assemblies;
        let rows = branches(all);
        let chosen = own
            .chosen
            .and_then(|id| all.iter().find(|one| one.id == id));
        own.chosen = chosen.map(|assembly| assembly.id);
        // Whoever chose all its parts in the model means this one.
        let selected = &snapshot.selection;
        let chosen = chosen.or_else(|| {
            let mut rows = rows.iter().filter(|_| !selected.is_empty());
            let branch = rows.find(|branch| {
                let mut elements = branch.elements.iter();
                branch.elements.len() == selected.len()
                    && elements.all(|id| selected.binary_search(id).is_ok())
            })?;
            all.get(branch.index)
        });
        let mut done = Done::default();
        if all.is_empty() {
            widgets::empty_state(ui, texts::NO_ASSEMBLIES.get(language), theme);
            return done;
        }
        let column = |key, label: Text, least, grow, right| Column {
            key,
            label: label.get(language),
            unit: "",
            least,
            grow,
            right,
        };
        let columns = [
            column("id", texts::ID, 44.0, 0.0, true),
            column("number", texts::RUNNING_NUMBER, 50.0, 0.0, true),
            column("name", texts::NAME, 150.0, 3.0, false),
            column("count", texts::ELEMENT_LIST, 70.0, 0.0, true),
            column("joined", texts::JOINED, 110.0, 0.0, false),
            column("comment", texts::COMMENT, 110.0, 2.0, false),
        ];
        let grid = &mut own.grid;
        let assembly = |row: usize| all.get(rows.get(row)?.index);
        grid.header(ui, &columns, theme, language);
        grid.arrange(rows.len(), |a, b, key| {
            let (Some(one), Some(other)) = (assembly(a), assembly(b)) else {
                return Ordering::Equal;
            };
            let count = |row: usize| rows.get(row).map_or(0, |row| row.elements.len());
            match key {
                "id" => one.id.cmp(&other.id),
                "number" => (&one.prefix, one.number).cmp(&(&other.prefix, other.number)),
                "name" => one.name.to_lowercase().cmp(&other.name.to_lowercase()),
                "count" => count(a).cmp(&count(b)),
                "joined" => one.joined.cmp(&other.joined),
                _ => one.comment.cmp(&other.comment),
            }
        });
        let is_tree = grid.sort.is_none();
        let view = TableView {
            name: ListTab::Assemblies.name(),
            label: texts::ASSEMBLIES.get(language),
            columns: &columns,
            footer: chosen.map_or(0.0, |_| own.fields.room(ui)),
            theme,
            language,
        };
        let branch = |grid: &Grid, row: usize| rows.get(*grid.order.get(row)?);
        let shown = |grid: &Grid, row: usize| {
            let branch = branch(grid, row)?;
            Some((all.get(branch.index)?, branch))
        };
        let chosen_id = chosen.map(|assembly| assembly.id);
        let look = |grid: &Grid, row: usize| {
            let Some((assembly, branch)) = shown(grid, row) else {
                return RowLook::default();
            };
            let is_selected = |id: &u64| snapshot.selection.binary_search(id).is_ok();
            RowLook {
                selected: chosen_id == Some(assembly.id),
                partly: branch.elements.iter().any(is_selected),
                label: name_of(assembly, language),
                ..RowLook::default()
            }
        };
        let act = view.show(ui, grid, look, |grid, row, cell| {
            let Some((assembly, branch)) = shown(grid, row) else {
                return;
            };
            match cell.column.key {
                "id" => cell.text(&assembly.id.to_string()),
                "number" => cell.text(&assembly.label()),
                "name" => {
                    let depth = if is_tree { branch.depth } else { 0 };
                    let depth = u8::try_from(depth.min(MOST_INDENT)).unwrap_or(0);
                    let place = cell.from(cell.rect.left() + 18.0 * f32::from(depth));
                    icon_and_text(&place, Icon::Structure, &name_of(assembly, language));
                }
                "count" => cell.text(&branch.elements.len().to_string()),
                "joined" if assembly.joined => {
                    icon_and_text(cell, Icon::Together, texts::YES.get(language));
                }
                "joined" => {}
                _ => cell.text(&assembly.comment),
            }
        });
        let act = match act {
            // One assembly at a time can be changed.
            Some(Act::All) => None,
            Some(Act::Go { row, .. }) => Some(Act::Go { row, extend: false }),
            act => act,
        };
        if let Some(Act::Go { row, .. } | Act::Toggle(row) | Act::Open(row)) = &act {
            own.chosen = shown(grid, *row).map(|(assembly, _)| assembly.id);
        }
        let elements = |grid: &Grid, row| branch(grid, row).map(|row| row.elements.clone());
        let elements = |grid: &Grid, row| elements(grid, row).unwrap_or_default();
        let picked = answer(act, grid, elements, snapshot);
        // Below the rows, which must not move away between two clicks. It still is about the one that
        // was chosen before a click just now: what was typed for it counts.
        if let Some(assembly) = chosen {
            done.requests = self.edit_assembly(ui, assembly, &rows, snapshot, theme, language);
        }
        done.requests.extend(picked.requests);
        done.look_at = picked.look_at;
        done
    }

    fn edit_assembly(
        &mut self,
        ui: &mut Ui,
        assembly: &AssemblyView,
        rows: &[Branch],
        snapshot: &Snapshot,
        theme: &Theme,
        language: Language,
    ) -> Vec<Request> {
        let branch = rows.iter().find(|row| row.id == assembly.id);
        let inside = branch.map_or(&[][..], |branch| branch.elements.as_slice());
        // Selected elements that do not belong to it.
        let mut others = snapshot.selection.iter();
        let has_others = others.any(|id| !inside.contains(id));
        let mut requests = Vec::new();
        let mut ask = |id: &'static str, more: Option<(&str, Value)>| {
            let mut params = Map::new();
            params.insert("assembly".to_owned(), json!(assembly.id));
            params.extend(more.map(|(name, value)| (name.to_owned(), value)));
            requests.push(Request {
                id,
                params: Value::Object(params),
            });
        };
        let number = assembly.number.map(|number| number.to_string());
        let number = number.unwrap_or_default();
        let of = (texts::ASSEMBLY.get(language), assembly.id);
        let present = [
            fields::text("name", texts::NAME, 170.0, &assembly.name),
            fields::text("prefix", texts::PREFIX, 54.0, &assembly.prefix),
            fields::text("number", texts::RUNNING_NUMBER, 54.0, &number),
            fields::text("comment", texts::COMMENT, 170.0, &assembly.comment),
        ];
        let mut is_checked = false;
        let missed = &mut self.missed;
        self.assemblies.fields.below(ui, theme, |fields, ui| {
            match fields.show(ui, of, &present, theme, language) {
                Some(("number", text)) => match input::field_value(
                    input::FieldKind::Unsigned,
                    &text,
                    &snapshot.context(language, None),
                ) {
                    Ok(number) => ask("assembly.edit", Some(("number", number))),
                    Err(error) => {
                        fields.forget();
                        *missed = Some(error.message);
                    }
                },
                Some((key, text)) => ask("assembly.edit", Some((key, json!(text)))),
                None => {}
            }
            let joined = texts::JOINED.get(language);
            let is = Some(assembly.joined);
            if widgets::checkbox(ui, theme, joined, is, true).clicked() {
                ask("assembly.edit", Some(("joined", json!(!assembly.joined))));
            }
            let take = texts::TAKE_SELECTED.get(language);
            if has_others && widgets::text_button(ui, theme, take, None, false).clicked() {
                ask(
                    "assembly.add",
                    Some(("elements", json!(snapshot.selection))),
                );
            }
            let dissolve = texts::DISSOLVE.get(language);
            if widgets::text_button(ui, theme, dissolve, None, false).clicked() {
                ask("assembly.dissolve", None);
            }
            let check = texts::CHECK_NUMBER.get(language);
            is_checked = assembly.number.is_some()
                && widgets::text_button(ui, theme, check, None, false).clicked();
        });
        if is_checked {
            requests.push(Request {
                id: "list.check",
                params: json!({"purpose": "assembly", "elements": inside}),
            });
        }
        requests
    }
}

fn name_of(assembly: &AssemblyView, language: Language) -> String {
    match assembly.name.trim() {
        "" => format!("{} {}", texts::ASSEMBLY.get(language), assembly.id),
        name => name.to_owned(),
    }
}
