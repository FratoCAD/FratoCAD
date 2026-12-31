//! How the drawing is made up: the storeys, in each its constructions and groups, in these the names of the parts.
//! Every part stands in one place, so the numbers add up.

use std::{cell::RefCell, collections::HashMap};

use super::*;
use crate::table::SWITCH;
use crate::window::SHOW;

/// How far each level stands to the right of the one above.
const INDENT: f32 = 18.0;

#[derive(Debug, Default)]
pub(super) struct Structure {
    grid: Grid,
    /// The rows that somebody opened or closed. The storeys are open at first, the others closed.
    turned: BTreeSet<Path>,
    /// The rows as they were last made.
    made: Option<Made>,
}

#[derive(Debug)]
struct Made {
    /// Of the snapshot.
    generation: u64,
    sort: Option<(String, bool)>,
    language: Language,
    rows: Rc<Vec<Branch>>,
}

/// Which row it is, from the storey down. What is missing is not reached yet.
#[derive(Debug, Clone, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
struct Path {
    storey: String,
    part: Option<Part>,
    name: Option<String>,
}

/// What stands in a storey, in this order.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
enum Part {
    /// By its place among the walls, roofs, floors and others.
    Construction(usize),
    /// The parts of no construction, by their group.
    Group(String),
    Loose,
}

#[derive(Debug)]
struct Branch {
    path: Path,
    depth: u8,
    label: String,
    icon: Icon,
    ids: Vec<u64>,
    visible: usize,
    selected: usize,
    /// None for the last level.
    open: Option<bool>,
}

impl Branch {
    fn hidden(&self) -> usize {
        self.ids.len() - self.visible
    }

    /// Hides all of it, or shows it again if a part of it is hidden. What else is seen stays.
    fn turn(&self, snapshot: &Snapshot) -> Request {
        let params = if self.hidden() == 0 {
            json!({ "elements": self.ids, "mode": "hide" })
        } else {
            let own: BTreeSet<u64> = self.ids.iter().copied().collect();
            let seen = snapshot.elements.iter();
            let seen = seen.filter(|element| element.visible || own.contains(&element.id));
            let seen: Vec<u64> = seen.map(|element| element.id).collect();
            json!({ "elements": seen, "mode": "isolate" })
        };
        Request { id: SHOW, params }
    }
}

/// The constructions with a picture, a name and their parts.
fn constructions(snapshot: &Snapshot) -> Vec<(Icon, &str, &[u64])> {
    let walls = snapshot.walls.iter();
    let walls = walls.map(|wall| (Icon::Wall, wall.name.as_str(), wall.elements()));
    let roofs = snapshot.roofs.iter();
    let roofs = roofs.map(|roof| (Icon::Roof, roof.name.as_str(), &*roof.elements));
    let floors = snapshot.floors.iter();
    let floors = floors.map(|floor| (Icon::Floor, floor.name.as_str(), &*floor.elements));
    let others = snapshot.others.iter().map(|other| {
        let icon = Icon::of(&format!("{}.create", other.kind), &other.name);
        (icon, other.name.as_str(), &*other.elements)
    });
    walls.chain(roofs).chain(floors).chain(others).collect()
}

/// The rows that can be seen. `sort` orders what stands side by side.
fn branches(
    snapshot: &Snapshot,
    turned: &BTreeSet<Path>,
    sort: Option<&(String, bool)>,
    language: Language,
) -> Vec<Branch> {
    let constructions = constructions(snapshot);
    let mut home: HashMap<u64, usize> = HashMap::new();
    for (at, (_, _, ids)) in constructions.iter().enumerate() {
        for id in *ids {
            home.entry(*id).or_insert(at);
        }
    }
    // Without storeys the constructions are the outermost level.
    let has_storeys = !snapshot.storeys.is_empty();
    let mut found: HashMap<Path, Branch> = HashMap::new();
    for element in &snapshot.elements {
        let storey = element.storey.trim();
        let group = element.group.trim();
        let (part, icon, label) = match home.get(&element.id) {
            Some(at) => {
                let own = constructions.get(*at);
                let (icon, name) =
                    own.map_or((Icon::Structure, ""), |(icon, name, _)| (*icon, *name));
                (Part::Construction(*at), icon, name)
            }
            None if group.is_empty() => {
                let label = texts::WITHOUT_GROUP.get(language);
                (Part::Loose, Icon::Structure, label)
            }
            None => (Part::Group(group.to_owned()), Icon::Structure, group),
        };
        let mut path = Path {
            storey: if has_storeys { storey } else { "" }.to_owned(),
            ..Path::default()
        };
        let mut depth = 0;
        let mut add = |path: &Path, label: &str, icon: Icon| {
            let row = found.entry(path.clone()).or_insert_with(|| Branch {
                path: path.clone(),
                depth,
                label: label.to_owned(),
                icon,
                ids: Vec::new(),
                visible: 0,
                selected: 0,
                open: path.name.is_none().then(|| {
                    let is_storey = path.part.is_none();
                    is_storey != turned.contains(path)
                }),
            });
            row.ids.push(element.id);
            row.visible += usize::from(element.visible);
            row.selected += usize::from(element.selected);
            depth += 1;
            row.open != Some(false)
        };
        if has_storeys {
            let label = if storey.is_empty() {
                texts::WITHOUT_STOREY.get(language)
            } else {
                storey
            };
            if !add(&path, label, Icon::Floor) {
                continue;
            }
        }
        path.part = Some(part);
        if !add(&path, label, icon) {
            continue;
        }
        path.name = Some(element.name.trim().to_owned());
        add(&path, element.name.trim(), kind_icon(element.kind));
    }
    // From the lowest storey up; what is in none stands last.
    let place = |storey: &str| {
        let place = snapshot.storeys.iter().position(|own| own.trim() == storey);
        place.unwrap_or(snapshot.storeys.len())
    };
    let side_by_side = |a: &Branch, b: &Branch| {
        let order = match sort.map(|(key, _)| key.as_str()) {
            Some("count") => a.ids.len().cmp(&b.ids.len()),
            Some("hidden" | SWITCH) => a.hidden().cmp(&b.hidden()),
            Some(_) => compare_texts(&a.label, &b.label),
            None => Ordering::Equal,
        };
        let order = match sort {
            Some((_, true)) => order.reverse(),
            _ => order,
        };
        let storeys = place(&a.path.storey).cmp(&place(&b.path.storey));
        order.then(storeys).then_with(|| a.path.cmp(&b.path))
    };
    // Each row behind the one it lies in.
    let mut inside: HashMap<Option<Path>, Vec<Branch>> = HashMap::new();
    for (path, branch) in found {
        let above = match &path {
            Path { name: Some(_), .. } => Some(Path { name: None, ..path }),
            Path { part: Some(_), .. } if has_storeys => Some(Path { part: None, ..path }),
            _ => None,
        };
        inside.entry(above).or_default().push(branch);
    }
    for rows in inside.values_mut() {
        // The next one to look at is the last one.
        rows.sort_by(|a, b| side_by_side(b, a));
    }
    let mut open = inside.remove(&None).unwrap_or_default();
    let mut rows = Vec::new();
    while let Some(branch) = open.pop() {
        open.extend(
            inside
                .remove(&Some(branch.path.clone()))
                .unwrap_or_default(),
        );
        rows.push(branch);
    }
    rows
}

impl Structure {
    /// The rows, made anew only when something about them has changed.
    fn rows(&mut self, snapshot: &Snapshot, language: Language) -> Rc<Vec<Branch>> {
        let sort = &self.grid.sort;
        let is_same = |made: &&Made| {
            made.generation == snapshot.generation
                && made.sort == *sort
                && made.language == language
        };
        if let Some(made) = self.made.as_ref().filter(is_same) {
            return Rc::clone(&made.rows);
        }
        let rows = Rc::new(branches(snapshot, &self.turned, sort.as_ref(), language));
        self.made = Some(Made {
            generation: snapshot.generation,
            sort: sort.clone(),
            language,
            rows: Rc::clone(&rows),
        });
        rows
    }
}

impl Lists {
    pub(super) fn structure_list(
        &mut self,
        ui: &mut Ui,
        snapshot: &Snapshot,
        theme: &Theme,
        language: Language,
    ) -> Done {
        if snapshot.elements.is_empty() {
            widgets::empty_state(ui, texts::EMPTY_MODEL.get(language), theme);
            return Done::default();
        }
        let own = &mut self.structure;
        let column = |key, label: Text, least, grow, right| Column {
            key,
            label: label.get(language),
            unit: "",
            least,
            grow,
            right,
        };
        let columns = [
            column(SWITCH, texts::VISIBLE, 68.0, 0.0, false),
            column("name", texts::NAME, 260.0, 1.0, false),
            column("count", texts::ELEMENT_LIST, 80.0, 0.0, true),
            column("hidden", texts::HIDDEN_PARTS, 110.0, 0.0, true),
        ];
        own.grid.header(ui, &columns, theme, language);
        let rows = own.rows(snapshot, language);
        let grid = &mut own.grid;
        // They stand in their order already.
        grid.order = (0..rows.len()).collect();
        let last = rows.len().saturating_sub(1);
        (grid.cursor, grid.anchor) = (grid.cursor.min(last), grid.cursor.min(last));
        let table = TableView {
            name: ListTab::Structure.name(),
            label: texts::STRUCTURE.get(language),
            columns: &columns,
            footer: 0.0,
            theme,
            language,
        };
        // The arrow keys alone go to the next list, as everywhere.
        let mut turn = None;
        if ui.memory(|memory| memory.has_focus(ListTab::Structure.entry())) {
            let pressed = |key| ui.input_mut(|input| input.consume_key(Modifiers::COMMAND, key));
            for (key, opens) in [(Key::ArrowRight, true), (Key::ArrowLeft, false)] {
                let row = rows.get(grid.cursor);
                if pressed(key) && row.is_some_and(|row| row.open == Some(!opens)) {
                    turn = Some(grid.cursor);
                }
            }
        }
        // Where the arrows were drawn, to tell a click on one of them.
        let arrows: RefCell<Vec<(usize, Rect)>> = RefCell::default();
        let look = |_: &Grid, row: usize| {
            let Some(row) = rows.get(row) else {
                return RowLook::default();
            };
            RowLook {
                selected: row.selected == row.ids.len(),
                partly: row.selected > 0,
                quiet: row.visible == 0,
                strong: row.path.part.is_none(),
                label: row.label.clone(),
                ..RowLook::default()
            }
        };
        let act = table.show(ui, grid, look, |_, at, cell| {
            let Some(row) = rows.get(at) else { return };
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
                "name" => {
                    let place = cell.from(cell.rect.left() + INDENT * f32::from(row.depth));
                    if let Some(open) = row.open {
                        let icon = if open { Icon::Unfolded } else { Icon::Folded };
                        let centre = pos2(place.rect.left() + 7.0, place.rect.center().y);
                        let arrow = place.icon(centre, icon, None);
                        arrows.borrow_mut().push((at, arrow.expand(4.0)));
                    }
                    icon_and_text(
                        &place.from(place.rect.left() + INDENT),
                        row.icon,
                        &row.label,
                    );
                }
                "count" => cell.text(&row.ids.len().to_string()),
                _ if row.hidden() > 0 => cell.text(&row.hidden().to_string()),
                _ => {}
            }
        });
        let pointer = ui.input(|input| input.pointer.interact_pos());
        let is_on_arrow = |row: usize| {
            let arrows = arrows.borrow();
            let own = arrows.iter().find(|(at, _)| *at == row);
            own.zip(pointer)
                .is_some_and(|((_, arrow), at)| arrow.contains(at))
        };
        let clicked = ui.input(|input| input.pointer.any_click());
        let act = match act {
            Some(Act::Go { row, .. } | Act::Open(row)) if clicked && is_on_arrow(row) => {
                (grid.cursor, grid.anchor) = (row, row);
                turn = Some(row);
                None
            }
            // A row holds those below it, so a range of rows would say the same twice.
            Some(Act::Go { row, .. }) => Some(Act::Go { row, extend: false }),
            act => act,
        };
        if let Some(row) = turn.and_then(|row| rows.get(row)) {
            if !own.turned.remove(&row.path) {
                own.turned.insert(row.path.clone());
            }
            own.made = None;
        }
        if let Some(Act::Switch(at)) = act {
            (grid.cursor, grid.anchor) = (at, at);
            return Done {
                requests: rows
                    .get(at)
                    .map(|row| row.turn(snapshot))
                    .into_iter()
                    .collect(),
                ..Done::default()
            };
        }
        let ids =
            |_: &Grid, row: usize| rows.get(row).map(|row| row.ids.clone()).unwrap_or_default();
        answer(act, grid, ids, snapshot)
    }
}
