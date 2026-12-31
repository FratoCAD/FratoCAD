//! The constructions: walls, roofs and floors with their openings and all others, and the measures of the
//! one that is chosen.

use frato_command::{CommandSpec, ParamKind};
use frato_geom::DVec3;

use super::*;
use crate::walls::{
    Beam, ChosenDetail, Dormer, Floor, FloorOpening, GroupMark, Heat, Join, Level, Opening, Other,
    Piece, Roof, RoofOpening, SheetLayer, Wall,
};

const DIVIDE: &str = "wall.divide";
const FRAME: &str = "wall.frame";
const DIVIDE_FLOOR: &str = "floor.divide";
const DIVIDE_ROOF: &str = "roof.divide";
const FASTEN: &str = "sheathing.fasten";
const SCREWS: &str = "wall.screws";
/// The situations at which elements are screwed together, and what the screws there are called.
pub(super) const SCREWED: [(&str, Text); 7] = [
    (
        "joint",
        Text::new("Screws at joints", "Schrauben Elementstoß"),
    ),
    ("corner", Text::new("Screws at corners", "Schrauben Ecke")),
    (
        "inner_corner",
        Text::new("Screws at inner corners", "Schrauben Innenecke"),
    ),
    ("tee", Text::new("Screws at tees", "Schrauben T-Stoß")),
    ("foot", Text::new("Screws at the foot", "Schrauben Wandfuß")),
    (
        "on_wall",
        Text::new("Screws to the wall below", "Schrauben Wand auf Wand"),
    ),
    (
        "head",
        Text::new("Screws at the head", "Schrauben Wandkopf"),
    ),
];

#[derive(Debug, Default)]
pub(super) struct Walls {
    grid: Grid,
    chosen: Option<Key>,
    /// An explicit link takes precedence over following the same model selection.
    linked: Option<(Key, u64, Vec<u64>)>,
    fields: Fields,
    /// One draft per length, so all side fields can be used without a separate question.
    side_fields: Vec<Fields>,
    /// For the layers of sheets of the chosen one, with the place of the one that is shown.
    fixing: (Fields, usize),
    /// The end of a roof or a floor that a new length or width moves: the key of a choice, or nothing as long as nobody
    /// chose one.
    moves: Option<&'static str>,
    /// Which row was moved into view, and the room the fields left it then.
    seen: (Option<Key>, f32),
}

/// What a row is about, by its number.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Key {
    Wall(u64),
    /// Of the wall, the floor or the roof with this number, and its place among the elements of it.
    Element(Of, u64, usize),
    Opening(u64),
    TimberOpening(u64, u64),
    Roof(u64),
    /// Of the roof with the first number. Another roof may have one of the same number.
    RoofOpening(u64, u64),
    /// The same for its dormers.
    Dormer(u64, u64),
    /// Where the first roof ends at the second one.
    Join(u64, u64),
    Floor(u64),
    /// The same for floors.
    FloorOpening(u64, u64),
    Girder(u64, u64),
    /// Of this kind.
    Other(&'static str, u64),
}

/// What an element is a piece of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Of {
    Wall,
    Floor,
    Roof,
}

#[derive(Clone, Copy)]
enum Row<'a> {
    Wall(&'a Wall),
    /// The number is that of the wall, the floor or the roof.
    Element(Of, u64, usize, &'a Piece),
    Opening(&'a Wall, &'a Opening),
    TimberOpening(u64, &'a crate::walls::TimberOpening),
    Roof(&'a Roof),
    RoofOpening(&'a Roof, &'a RoofOpening),
    Dormer(&'a Roof, &'a Dormer),
    Join(&'a Roof, &'a Join),
    Floor(&'a Floor),
    FloorOpening(&'a Floor, &'a FloorOpening),
    Girder(&'a Floor, &'a Beam),
    /// With the command that changes it.
    Other(&'a Other, Option<&'a CommandSpec>),
}

impl Row<'_> {
    fn key(&self) -> Key {
        match self {
            Self::Wall(wall) => Key::Wall(wall.id),
            Self::Element(of, number, at, _) => Key::Element(*of, *number, *at),
            Self::Opening(_, opening) => Key::Opening(opening.id),
            Self::TimberOpening(wall, opening) => Key::TimberOpening(*wall, opening.number),
            Self::Roof(roof) => Key::Roof(roof.number),
            Self::RoofOpening(roof, opening) => Key::RoofOpening(roof.number, opening.id),
            Self::Dormer(roof, dormer) => Key::Dormer(roof.number, dormer.id),
            Self::Join(roof, join) => Key::Join(roof.number, join.roof),
            Self::Floor(floor) => Key::Floor(floor.number),
            Self::FloorOpening(floor, opening) => Key::FloorOpening(floor.number, opening.id),
            Self::Girder(floor, beam) => Key::Girder(floor.number, beam.id),
            Self::Other(other, _) => Key::Other(other.kind, other.number),
        }
    }

    fn number(&self) -> u64 {
        if let Self::Element(.., element) = self {
            return element.number;
        }
        match self.key() {
            Key::Element(_, number, _)
            | Key::Wall(number)
            | Key::Opening(number)
            | Key::TimberOpening(_, number)
            | Key::Roof(number)
            | Key::RoofOpening(_, number)
            | Key::Dormer(_, number)
            | Key::Join(_, number)
            | Key::Floor(number)
            | Key::FloorOpening(_, number)
            | Key::Girder(_, number)
            | Key::Other(_, number) => number,
        }
    }

    /// The number in the element list and on the sheet.
    fn element_number(&self) -> Option<u64> {
        match self {
            Self::Wall(wall) => wall.element_number,
            Self::Element(.., element) => element.element_number,
            Self::Floor(floor) => floor.element_number,
            _ => None,
        }
    }

    /// The length of a wall, the width of an opening or a dormer.
    fn length(&self) -> Option<f64> {
        match self {
            Self::Wall(wall) => Some(wall.length()),
            Self::Element(.., element) => Some(element.to - element.from),
            Self::Opening(_, opening) => Some(opening.width),
            Self::TimberOpening(_, opening) => Some(opening.width),
            Self::RoofOpening(_, opening) => Some(opening.width),
            Self::Dormer(_, dormer) => Some(dormer.width),
            Self::FloorOpening(_, opening) => Some(opening.length),
            Self::Girder(_, beam) => Some(beam.length()),
            Self::Other(other, _) => other.measure("length"),
            Self::Roof(_) | Self::Join(..) | Self::Floor(_) => None,
        }
    }

    fn height(&self) -> Option<f64> {
        match self {
            Self::Wall(wall) => (wall.line.is_empty() || wall.gable_apart).then_some(wall.height),
            Self::Opening(_, opening) => Some(opening.height),
            Self::TimberOpening(_, opening) => Some(opening.height),
            Self::Dormer(_, dormer) => Some(dormer.height),
            Self::Girder(_, beam) => Some(beam.section.height),
            Self::Other(other, _) => other.measure("height"),
            _ => None,
        }
    }

    fn sill(&self) -> Option<f64> {
        match self {
            Self::Opening(_, opening) => Some(opening.sill),
            Self::TimberOpening(_, opening) => Some(opening.sill),
            _ => None,
        }
    }

    /// From the end of the wall or of the side of the roof.
    fn position(&self) -> Option<f64> {
        match self {
            Self::Opening(_, opening) => Some(opening.position),
            Self::TimberOpening(_, opening) => Some(opening.position),
            Self::Element(.., element) => Some(element.from),
            Self::RoofOpening(_, opening) => Some(opening.position),
            Self::Dormer(_, dormer) => Some(dormer.position),
            _ => None,
        }
    }

    /// Whether it belongs to the wall, the roof or the floor above it.
    fn is_inside(&self) -> bool {
        matches!(
            self,
            Self::Element(..)
                | Self::Opening(..)
                | Self::TimberOpening(..)
                | Self::RoofOpening(..)
                | Self::Dormer(..)
                | Self::Join(..)
                | Self::FloorOpening(..)
                | Self::Girder(..)
        )
    }

    /// An opening is no element, and which parts are those of a girder only the floor knows.
    fn elements(&self) -> &[u64] {
        match self {
            Self::Wall(wall) => wall.elements(),
            Self::Element(.., element) => &element.elements,
            Self::Opening(..)
            | Self::TimberOpening(..)
            | Self::RoofOpening(..)
            | Self::Dormer(..)
            | Self::Join(..)
            | Self::FloorOpening(..)
            | Self::Girder(..) => &[],
            Self::Roof(roof) => &roof.elements,
            Self::Floor(floor) => &floor.elements,
            Self::Other(other, _) => &other.elements,
        }
    }

    /// Where an opening or a girder is, and how large.
    fn place(&self, snapshot: &Snapshot) -> Option<(DVec3, f64)> {
        match self {
            Self::Opening(wall, opening) => {
                let middle = DVec3::from(wall.middle_of(opening));
                Some((middle, opening.width.max(opening.height)))
            }
            Self::TimberOpening(wall, opening) => {
                let (_, _, targets) = snapshot
                    .timber_openings
                    .iter()
                    .find(|(id, ..)| id == wall)?;
                let target = targets
                    .iter()
                    .find(|target| target.number == opening.number)?;
                Some((target.middle(), opening.width.max(opening.height)))
            }
            Self::RoofOpening(_, opening) => {
                let [x, y] = opening.middle;
                Some((
                    DVec3::new(x, y, opening.height),
                    opening.length.max(opening.width),
                ))
            }
            Self::Dormer(_, dormer) => {
                let [x, y] = dormer.place;
                let middle = DVec3::new(x, y, dormer.foot + dormer.height / 2.0);
                Some((middle, dormer.width.max(dormer.depth)))
            }
            Self::FloorOpening(floor, opening) => {
                let [x, y] = opening.middle;
                Some((
                    DVec3::new(x, y, floor.top),
                    opening.length.max(opening.width),
                ))
            }
            Self::Girder(floor, beam) => {
                let middle = |index: usize| {
                    let ends = [beam.from, beam.to].map(|end| end.get(index).copied());
                    ends.into_iter().flatten().sum::<f64>() / 2.0
                };
                let middle = DVec3::new(middle(0), middle(1), floor.top);
                Some((middle, beam.length()))
            }
            _ => None,
        }
    }

    /// Of a wall, a roof with layers or a floor.
    fn heat(&self) -> Option<&Heat> {
        match self {
            Self::Wall(wall) => Some(&wall.heat),
            Self::Roof(roof) => roof.heat.as_ref(),
            Self::Floor(floor) => Some(&floor.heat),
            _ => None,
        }
    }

    fn sheet_layers(&self) -> &[SheetLayer] {
        match self {
            Self::Wall(wall) => &wall.sheet_layers,
            Self::Roof(roof) => &roof.sheet_layers,
            Self::Floor(floor) => &floor.sheet_layers,
            _ => &[],
        }
    }

    fn icon(&self) -> Icon {
        match self {
            Self::Wall(_) => Icon::Wall,
            Self::Element(Of::Wall, ..) => Icon::DivideWall,
            Self::Element(Of::Floor, ..) => Icon::DivideFloor,
            Self::Element(Of::Roof, ..) => Icon::DivideRoof,
            Self::Opening(..) | Self::TimberOpening(..) => Icon::Opening,
            Self::Roof(_) => Icon::Roof,
            Self::Floor(_) => Icon::Floor,
            Self::RoofOpening(..) => Icon::RoofOpening,
            Self::Dormer(..) => Icon::Dormer,
            Self::Join(..) => Icon::RoofJoin,
            Self::FloorOpening(..) => Icon::FloorOpening,
            Self::Girder(..) => Icon::Girder,
            Self::Other(other, _) => Icon::of(&format!("{}.create", other.kind), &other.name),
        }
    }

    fn name(&self, language: Language) -> String {
        match self {
            Self::Wall(wall) => wall.name.clone(),
            Self::Element(.., element) => element.name.clone(),
            Self::Opening(_, opening) if opening.kind == "door" => {
                texts::DOOR_OPENING.get(language).to_owned()
            }
            Self::Opening(..) => texts::WINDOW_OPENING.get(language).to_owned(),
            Self::TimberOpening(_, opening) => {
                let kind = if opening.sill == 0.0 {
                    texts::DOOR_OPENING
                } else {
                    texts::WINDOW_OPENING
                };
                let side = Text::new("side", "Seite").get(language);
                format!("{} ({side} {})", kind.get(language), opening.side)
            }
            Self::Roof(roof) => roof.name.clone(),
            Self::RoofOpening(_, opening) if opening.kind == "chimney" => {
                texts::CHIMNEY.get(language).to_owned()
            }
            Self::RoofOpening(..) => texts::WINDOW.get(language).to_owned(),
            Self::Dormer(..) => texts::DORMER.get(language).to_owned(),
            Self::Join(..) => texts::ENDS_AT_ROOF.get(language).to_owned(),
            Self::Floor(floor) => floor.name.clone(),
            Self::FloorOpening(_, opening) => {
                let kind = match opening.kind.as_str() {
                    "stairs" => texts::STAIRWELL,
                    "chimney" => texts::CHIMNEY,
                    _ => texts::OPENING,
                };
                kind.get(language).to_owned()
            }
            Self::Girder(..) => texts::GIRDER.get(language).to_owned(),
            Self::Other(other, _) => other.name.clone(),
        }
    }

    fn flat_name(&self, language: Language) -> String {
        let name = self.name(language);
        if let Self::TimberOpening(wall, _) = self {
            let kind = Text::new("Timber-framed wall", "Fachwerkwand").get(language);
            format!("{kind} {wall} · {name}")
        } else {
            name
        }
    }

    /// The group of details of a wall or a roof and whether that is as the group has it now, or the detail that
    /// was chosen for an opening.
    fn details(&self, snapshot: &Snapshot, language: Language) -> String {
        let mark = match self {
            Self::Wall(wall) => wall.group.as_ref(),
            Self::Roof(roof) => roof.group(),
            _ => None,
        };
        match (self, mark) {
            (_, Some(mark)) => {
                let group = snapshot.group(&mark.id);
                let name = group.map_or(mark.name.as_str(), |group| group.name.get(language));
                let is_older = group.is_some_and(|group| mark.state < group.state);
                let said = [
                    is_older.then_some(texts::OLDER_STATE),
                    mark.is_changed().then_some(texts::CHANGED_HERE),
                ];
                let said = said.into_iter().flatten().map(|text| text.get(language));
                let all: Vec<&str> = std::iter::once(name).chain(said).collect();
                all.join(", ")
            }
            (Self::Opening(_, opening), None) => {
                let detail = opening.detail.as_ref();
                detail.map_or_else(String::new, |detail| detail.name.clone())
            }
            _ => String::new(),
        }
    }

    /// The layers of a wall, or what one wants to know of another construction.
    fn build_up(&self, language: Language) -> String {
        let size = |length: f64, width: f64| {
            let measure = |value: f64| format::decimal(value, 1, language);
            format!("{} × {} mm", measure(length), measure(width))
        };
        match self {
            Self::Wall(wall) => wall.build_up.clone(),
            Self::Element(.., element) => element.summary(language),
            Self::Opening(..) | Self::TimberOpening(..) => String::new(),
            Self::Roof(roof) => roof.summary(language),
            Self::Floor(floor) => floor.summary(language),
            Self::RoofOpening(_, opening) => size(opening.width, opening.length),
            Self::Dormer(_, dormer) => dormer.build_up.clone(),
            Self::Join(_, join) if !join.meets => texts::NOT_REACHED.get(language).to_owned(),
            Self::Join(_, join) if join.board.thickness > 0.0 => {
                let boards = texts::VALLEY_BOARD.get(language);
                let thickness = format::decimal(join.board.thickness, 1, language);
                format!("{boards} {thickness} mm")
            }
            Self::Join(..) => String::new(),
            Self::FloorOpening(_, opening) => size(opening.length, opening.width),
            Self::Girder(_, beam) => {
                let place = match beam.place.as_str() {
                    "flush" => texts::LEVEL_WITH_JOISTS,
                    _ => texts::UNDER_JOISTS,
                };
                let section = size(beam.section.width, beam.section.height);
                format!("{section}, {}", place.get(language))
            }
            Self::Other(other, edit) => {
                let values = edit.map(|edit| fields::of_other(edit, other, language));
                let values = values.into_iter().flatten();
                let values = values.filter(|value| value.key != "name");
                // What nobody types: how narrow winding steps get.
                let narrow = [
                    ("inner_going", texts::INNER_GOING),
                    ("post_going", texts::POST_GOING),
                ];
                let narrow = narrow.into_iter().filter_map(|(key, label)| {
                    let value = other.measure(key)?;
                    Some(fields::measure(key, label, Some(value), language))
                });
                let values = values.chain(narrow);
                let values = values.map(|value| value.said(language));
                values.collect::<Vec<_>>().join(", ")
            }
        }
    }
}

impl Lists {
    pub(crate) fn link_construction(&mut self, key: Key, snapshot: &Snapshot) {
        self.walls.linked = Some((key, snapshot.document.drawing, snapshot.selection.clone()));
        self.walls.seen = (None, 0.0);
    }

    pub(crate) fn unlink_construction(&mut self) {
        if let Some((key, ..)) = self.walls.linked.take()
            && self.walls.chosen == Some(key)
        {
            self.walls.chosen = None;
        }
    }

    pub(crate) fn timberwall_refused(&mut self, command: &str) {
        match command {
            "timberwall.edit" => {
                self.walls.fields.forget();
                for fields in &mut self.walls.side_fields {
                    fields.forget();
                }
            }
            "timberwall.opening" => self.walls.fields.forget(),
            _ => {}
        }
    }

    pub(super) fn wall_list(
        &mut self,
        ui: &mut Ui,
        snapshot: &Snapshot,
        outside: &mut Chosen,
        theme: &Theme,
        language: Language,
    ) -> Done {
        let mut rows: Vec<Row<'_>> = Vec::new();
        for wall in &snapshot.walls {
            rows.push(Row::Wall(wall));
            let apart = wall.apart.iter().enumerate();
            rows.extend(apart.map(|(at, own)| Row::Element(Of::Wall, wall.id, at, own)));
            let openings = wall.openings.iter();
            rows.extend(openings.map(|opening| Row::Opening(wall, opening)));
        }
        for roof in &snapshot.roofs {
            rows.push(Row::Roof(roof));
            let apart = roof.apart.iter().enumerate();
            rows.extend(apart.map(|(at, own)| Row::Element(Of::Roof, roof.number, at, own)));
            let openings = roof.openings.iter();
            rows.extend(openings.map(|opening| Row::RoofOpening(roof, opening)));
            let dormers = roof.dormers.iter();
            rows.extend(dormers.map(|dormer| Row::Dormer(roof, dormer)));
            rows.extend(roof.joins.iter().map(|join| Row::Join(roof, join)));
        }
        for floor in &snapshot.floors {
            rows.push(Row::Floor(floor));
            let apart = floor.apart.iter().enumerate();
            rows.extend(apart.map(|(at, own)| Row::Element(Of::Floor, floor.number, at, own)));
            let openings = floor.openings.iter();
            rows.extend(openings.map(|opening| Row::FloorOpening(floor, opening)));
            let girders = floor.girders.iter();
            rows.extend(girders.map(|girder| Row::Girder(floor, &girder.beam)));
        }
        for other in &snapshot.others {
            let edit = snapshot.spec(&format!("{}.edit", other.kind));
            rows.push(Row::Other(other, edit));
            if other.kind == "timberwall"
                && let Some((_, openings, _)) = snapshot
                    .timber_openings
                    .iter()
                    .find(|(wall, _, _)| *wall == other.number)
            {
                rows.extend(
                    openings
                        .iter()
                        .map(|opening| Row::TimberOpening(other.number, opening)),
                );
            }
        }
        if rows.is_empty() {
            widgets::empty_state(ui, texts::NO_CONSTRUCTIONS.get(language), theme);
            return Done::default();
        }
        let own = &mut self.walls;
        let is_selected = |id: &u64| snapshot.selection.binary_search(id).is_ok();
        // Whoever chooses parts of one construction in the model means it. An opening is no element, so
        // it is chosen here only, and nothing else then.
        let selected = owner_of(&rows, &snapshot.selection);
        own.linked.take_if(|(_, drawing, ids)| {
            *drawing != snapshot.document.drawing || *ids != snapshot.selection
        });
        let wanted = own
            .linked
            .as_ref()
            .map(|(key, ..)| *key)
            .or(selected)
            .or(outside.roof().map(Key::Roof))
            .or(own.chosen);
        let chosen = rows.iter().find(|row| Some(row.key()) == wanted);
        own.chosen = chosen.map(Row::key);
        let column = |key, label: Text, unit, least, grow, right| Column {
            key,
            label: label.get(language),
            unit,
            least,
            grow,
            right,
        };
        let columns = [
            column("number", texts::RUNNING_NUMBER, "", 50.0, 0.0, true),
            column("name", texts::NAME, "", 150.0, 2.0, false),
            column("element", texts::ELEMENT_NUMBER, "", 84.0, 0.0, true),
            column("length", texts::LENGTH_OR_WIDTH, "mm", 124.0, 0.0, true),
            column("height", texts::HEIGHT, "mm", 84.0, 0.0, true),
            column("sill", texts::SILL, "mm", 104.0, 0.0, true),
            column("position", texts::FROM_START, "mm", 134.0, 0.0, true),
            column("build_up", texts::BUILD_UP, "", 130.0, 3.0, false),
            column("u_value", texts::U_VALUE, "W/(m²K)", 124.0, 0.0, true),
            column("details", texts::DETAIL_GROUP, "", 130.0, 1.0, false),
        ];
        let grid = &mut own.grid;
        grid.header(ui, &columns, theme, language);
        grid.arrange(rows.len(), |a, b, key| {
            let (Some(a), Some(b)) = (rows.get(a), rows.get(b)) else {
                return Ordering::Equal;
            };
            let compare = |read: fn(&Row<'_>) -> Option<f64>| {
                let of = |row| read(row).unwrap_or(f64::NEG_INFINITY);
                of(a).total_cmp(&of(b))
            };
            match key {
                "number" => a.number().cmp(&b.number()),
                "name" => a.flat_name(language).cmp(&b.flat_name(language)),
                "element" => a.element_number().cmp(&b.element_number()),
                "length" => compare(|row| row.length()),
                "height" => compare(|row| row.height()),
                "sill" => compare(|row| row.sill()),
                "position" => compare(|row| row.position()),
                "u_value" => compare(|row| row.heat()?.u_value),
                "details" => a
                    .details(snapshot, language)
                    .cmp(&b.details(snapshot, language)),
                _ => a.build_up(language).cmp(&b.build_up(language)),
            }
        });
        let is_tree = grid.sort.is_none();
        let name = |row: &Row<'_>| {
            if is_tree {
                row.name(language)
            } else {
                row.flat_name(language)
            }
        };
        let view = TableView {
            name: ListTab::Walls.name(),
            label: texts::CONSTRUCTIONS.get(language),
            columns: &columns,
            footer: chosen.map_or(0.0, |_| own.fields.room(ui)),
            theme,
            language,
        };
        let row_of = |grid: &Grid, row: usize| rows.get(*grid.order.get(row)?);
        let chosen_key = chosen.map(Row::key);
        let look = |grid: &Grid, row: usize| {
            let Some(row) = row_of(grid, row) else {
                return RowLook::default();
            };
            RowLook {
                selected: chosen_key == Some(row.key()),
                partly: row.elements().iter().any(is_selected),
                label: if row.is_inside() && !matches!(row, Row::Element(..)) {
                    format!("{} {}", name(row), row.number())
                } else {
                    name(row)
                },
                // The layers of a wall seldom fit into their column.
                hint: (!row.is_inside()).then(|| {
                    let build_up = row.build_up(language);
                    match row.heat() {
                        Some(heat) => {
                            let said = heat.said(language);
                            format!("{build_up}\n{said}\n{}", heat.layers(language))
                        }
                        None => build_up,
                    }
                }),
                ..RowLook::default()
            }
        };
        let act = view.show(ui, grid, look, |grid, row, cell| {
            let Some(row) = row_of(grid, row) else { return };
            let measure = |value: f64| format::decimal(value, 1, language);
            let measure = |value: Option<f64>| value.map(measure).unwrap_or_default();
            match cell.column.key {
                "number" => cell.text(&row.number().to_string()),
                "name" => {
                    let is_inside = is_tree && row.is_inside();
                    let indent = if is_inside { 18.0 } else { 0.0 };
                    let place = cell.from(cell.rect.left() + indent);
                    icon_and_text(&place, row.icon(), &name(row));
                }
                "element" => {
                    let number = row.element_number();
                    cell.text(&number.map(|own| own.to_string()).unwrap_or_default());
                }
                "length" => cell.text(&measure(row.length())),
                "height" => cell.text(&measure(row.height())),
                "sill" => cell.text(&measure(row.sill())),
                "position" => cell.text(&measure(row.position())),
                "u_value" => {
                    let u = row.heat().map(|heat| heat.u_text(language));
                    cell.text(&u.unwrap_or_default());
                }
                "details" => cell.text(&row.details(snapshot, language)),
                _ => cell.text(&row.build_up(language)),
            }
        });
        // The fields below take room from the rows, and must not hide the one they belong to.
        let seen = (chosen_key, view.footer);
        if own.seen != seen {
            own.seen = seen;
            let is_chosen = |place: &usize| rows.get(*place).map(Row::key) == chosen_key;
            if let Some(row) = grid.order.iter().position(is_chosen) {
                grid.rows.reveal(row);
                ui.ctx().request_repaint();
            }
        }
        let act = match act {
            // One at a time can be changed.
            Some(Act::All) => None,
            Some(Act::Go { row, .. }) => Some(Act::Go { row, extend: false }),
            act => act,
        };
        let mut look_at = None;
        let mut leaves_elements = false;
        if let Some(Act::Go { row, .. } | Act::Toggle(row) | Act::Open(row)) = &act {
            own.linked = None;
            let row = row_of(grid, *row);
            own.chosen = row.map(Row::key);
            if matches!(act, Some(Act::Open(_))) {
                let place = row.and_then(|row| row.place(snapshot));
                look_at = place.map(|place| LookAt {
                    elements: Vec::new(),
                    place: Some(place),
                });
            }
            // A roof without timbers shows its edges in the model, and those are marked then.
            *outside = match row {
                Some(Row::Roof(roof)) if roof.elements.is_empty() => Chosen::Roof(roof.number),
                _ => Chosen::Nothing,
            };
            leaves_elements = row.is_some_and(|row| row.elements().is_empty());
        }
        let elements = |grid: &Grid, row| {
            let row = row_of(grid, row);
            row.map_or_else(Vec::new, |row| row.elements().to_vec())
        };
        let mut done = answer(act, grid, elements, snapshot);
        done.look_at = done.look_at.or(look_at);
        if leaves_elements && !snapshot.selection.is_empty() {
            done.requests.push(select("none", &[]));
        }
        if let Some(row) = chosen {
            let changed = self.edit_construction(ui, *row, snapshot, theme, language);
            // Its other values are asked for one after the other, for the wall that is selected.
            match changed {
                Some(changed) if changed.id == SCREWS && changed.params.is_null() => {
                    done.begins = Some(SCREWS);
                }
                changed => done.requests.splice(0..0, changed).for_each(drop),
            }
        }
        done
    }

    /// The measures of a construction or an opening, and a button that takes it away.
    fn edit_construction(
        &mut self,
        ui: &mut Ui,
        row: Row<'_>,
        snapshot: &Snapshot,
        theme: &Theme,
        language: Language,
    ) -> Option<Request> {
        let measure = |key, label, value| fields::measure(key, label, value, language);
        let (id, param, owner, present) = match row {
            Row::Opening(_, opening) => (
                "wall.opening",
                "opening",
                texts::OPENING,
                vec![
                    measure("position", texts::FROM_START, Some(opening.position)),
                    measure("width", texts::WIDTH, Some(opening.width)),
                    measure("height", texts::HEIGHT, Some(opening.height)),
                    measure("sill", texts::SILL, Some(opening.sill)),
                ],
            ),
            Row::TimberOpening(_, opening) => {
                let id = "timberwall.opening";
                let spec = snapshot.spec(id)?;
                let kind = if opening.sill == 0.0 {
                    "door"
                } else {
                    "window"
                };
                let mut present = vec![
                    measure("position", texts::FROM_START, Some(opening.position)),
                    measure("width", texts::WIDTH, Some(opening.width)),
                    measure("height", texts::HEIGHT, Some(opening.height)),
                    measure("sill", texts::SILL, Some(opening.sill)),
                ];
                present.extend(
                    [("side", json!(opening.side)), ("kind", json!(kind))]
                        .into_iter()
                        .filter_map(|(key, value)| {
                            let param = spec.params.iter().find(|param| param.name == key)?;
                            fields::of_param(param, &value, language)
                        }),
                );
                (id, "opening", texts::OPENING, present)
            }
            Row::Wall(wall) => {
                let mut present = vec![fields::text("name", texts::NAME, 130.0, &wall.name)];
                if let Some(height) = row.height() {
                    present.push(measure("height", texts::HEIGHT, Some(height)));
                }
                if let Some(own) = wall.storey_lap() {
                    present.push(measure("storey_lap", texts::STOREY_LAP, Some(own.lap)));
                    present.extend(storey_lap_on(own.on(), snapshot, language));
                }
                // One for each situation with a rule; the button below has all values.
                present.extend(SCREWED.into_iter().filter_map(|(key, label)| {
                    Some(fields::text(key, label, 70.0, &wall.screws(key)?))
                }));
                let layers = fields::text("layers", texts::BUILD_UP, 280.0, &wall.build_up);
                present.push(layers);
                if let Some(joints) = wall.joints() {
                    let size = [("longest", joints.longest), ("heaviest", joints.heaviest)];
                    present.extend(limits_of(DIVIDE, &size, snapshot, language));
                }
                ("wall.edit", "wall", texts::WALL, present)
            }
            // It begins at a joint, and the first one at the start of the wall, the first edge or a verge.
            Row::Element(of, number, at, element) => {
                let (id, kind, label) = match of {
                    Of::Wall => ("wall.joint", "wall", texts::FROM_START),
                    Of::Floor => ("floor.joint", "floor", texts::FROM_FIRST_EDGE),
                    Of::Roof => ("roof.joint", "roof", texts::FROM_LEFT),
                };
                let is_behind_joint = match of {
                    Of::Roof => {
                        let mut roofs = snapshot.roofs.iter();
                        let own = roofs.find(|roof| roof.number == number);
                        own.is_some_and(|roof| roof.is_behind_joint(at))
                    }
                    Of::Wall | Of::Floor => element.from > 0.0,
                };
                let position = measure("position", label, Some(element.from));
                let position = is_behind_joint.then_some(position);
                (id, kind, texts::ELEMENT, position.into_iter().collect())
            }
            Row::Roof(roof) => {
                let mut present = vec![
                    fields::text("name", texts::NAME, 130.0, &roof.name),
                    fields::angle("pitch", texts::PITCH, roof.pitch(), language),
                    measure("overhang", texts::OVERHANG, roof.overhang()),
                ];
                if let Some(own) = roof.rectangle {
                    let sizes = [("length", own.length), ("width", own.width)];
                    present.splice(1..1, limits_of("roof.edit", &sizes, snapshot, language));
                }
                if roof.sides.iter().any(|side| side.gable) {
                    present.push(measure("verge", texts::VERGE, roof.verge()));
                }
                if let Some(limits) = roof.limits() {
                    let size = [("widest", limits.widest), ("heaviest", limits.heaviest)];
                    present.extend(limits_of(DIVIDE_ROOF, &size, snapshot, language));
                }
                if let Some(param) = snapshot
                    .spec("roof.frame")
                    .and_then(|spec| spec.params.iter().find(|p| p.name == "trimmer_joint"))
                {
                    let joint = roof
                        .rules
                        .get("trimmer_joint")
                        .cloned()
                        .unwrap_or(json!("none"));
                    present.extend(fields::of_param(param, &joint, language));
                }
                if let Some(ties) = roof.rules.get("collar_ties").filter(|v| v.is_object())
                    && let Some(spec) = snapshot.spec("roof.frame")
                {
                    for param in spec.params {
                        let value = match param.name {
                            "tie" => ties.get("kind").cloned().unwrap_or(json!("between")),
                            "every" => ties.get("every").cloned().unwrap_or(json!(1)),
                            "collar_height" => match ties.get("height") {
                                Some(Value::Number(n)) => json!(n.to_string()),
                                _ if language == Language::German => json!("Pfette"),
                                _ => json!("purlin"),
                            },
                            "collar_width" | "collar_depth" => {
                                let key = if param.name == "collar_width" {
                                    "width"
                                } else {
                                    "height"
                                };
                                ties.get("section")
                                    .and_then(|v| v.get(key))
                                    .cloned()
                                    .unwrap_or_default()
                            }
                            "tie_joint" if ties.get("kind") != Some(&json!("pair")) => {
                                ties.get("joint").cloned().unwrap_or(json!("none"))
                            }
                            "setback" | "bolts" | "diameter" => {
                                ties.get(param.name).cloned().unwrap_or_default()
                            }
                            _ => continue,
                        };
                        present.extend(fields::of_param(param, &value, language));
                    }
                }
                ("roof.edit", "roof", texts::ROOF, present)
            }
            Row::Floor(floor) => {
                let (label, height) = match floor.level {
                    Level::Bottom(height) => (texts::JOISTS_BOTTOM, height),
                    Level::Top(height) => (texts::JOISTS_TOP, height),
                };
                let joist = floor.joist();
                let mut present = vec![
                    fields::text("name", texts::NAME, 130.0, &floor.name),
                    measure("height", label, Some(height)),
                    measure("joist_width", texts::JOIST_WIDTH, Some(joist.width)),
                    measure("joist_height", texts::JOIST_HEIGHT, Some(joist.height)),
                    measure("spacing", texts::JOIST_SPACING, Some(floor.spacing())),
                    fields::text("above", texts::LAYERS_ABOVE, 180.0, &floor.layers_above),
                    fields::text(
                        "between",
                        texts::LAYERS_BETWEEN,
                        180.0,
                        &floor.layers_between,
                    ),
                ];
                if let Some(param) = snapshot
                    .spec("floor.frame")
                    .and_then(|spec| spec.params.iter().find(|p| p.name == "trimmer_joint"))
                {
                    let joint = floor.trimmer_joint.as_deref().unwrap_or(&floor.joint);
                    let value = if joint == "butt" { "none" } else { joint };
                    present.extend(fields::of_param(param, &json!(value), language));
                }
                if let Some(own) = floor.rectangle {
                    let sizes = [("length", own.length), ("width", own.width)];
                    present.splice(1..1, limits_of("floor.edit", &sizes, snapshot, language));
                }
                if let Some(limits) = floor.limits() {
                    let size = [
                        ("widest", limits.widest),
                        ("longest", limits.longest),
                        ("heaviest", limits.heaviest),
                    ];
                    present.extend(limits_of(DIVIDE_FLOOR, &size, snapshot, language));
                }
                ("floor.edit", "floor", texts::FLOOR, present)
            }
            Row::RoofOpening(_, opening) => (
                "roof.opening",
                "opening",
                texts::ROOF_OPENING,
                vec![
                    measure("position", texts::FROM_LEFT, Some(opening.position)),
                    measure("up", texts::FROM_EAVES, Some(opening.up)),
                    measure("width", texts::WIDTH, Some(opening.width)),
                    measure("length", texts::LENGTH, Some(opening.length)),
                    measure("clear", texts::CLEAR, Some(opening.clear)),
                ],
            ),
            Row::Dormer(_, dormer) => {
                let spec = snapshot.spec("roof.dormer")?;
                let mut params = spec.params.iter();
                let kind = params.find(|param| param.name == "kind");
                let kind = kind.and_then(|param| {
                    fields::of_param(param, &Value::from(dormer.kind.as_str()), language)
                });
                let mut present = vec![
                    measure("position", texts::FROM_LEFT, Some(dormer.position)),
                    measure("up", texts::FROM_EAVES, Some(dormer.up)),
                    measure("width", texts::WIDTH, Some(dormer.width)),
                    measure("height", texts::HEIGHT, Some(dormer.height)),
                    fields::angle("pitch", texts::PITCH, Some(dormer.pitch), language),
                    measure("overhang", texts::OVERHANG, Some(dormer.overhang)),
                ];
                present.splice(0..0, kind);
                if let Some(by) = dormer.side_overhang {
                    present.push(measure("side_overhang", texts::SIDE_OVERHANG, Some(by)));
                }
                let layers = fields::text("layers", texts::BUILD_UP, 180.0, &dormer.build_up);
                present.push(layers);
                ("roof.dormer", "dormer", texts::DORMER, present)
            }
            Row::Join(_, join) => (
                "roof.join",
                "main",
                texts::ENDS_AT_ROOF,
                vec![
                    measure("thickness", texts::THICKNESS, Some(join.board.thickness)),
                    measure("width", texts::WIDTH, join.board.width),
                ],
            ),
            Row::FloorOpening(_, opening) => (
                "floor.opening",
                "opening",
                texts::FLOOR_OPENING,
                vec![
                    measure("length", texts::LENGTH, Some(opening.length)),
                    measure("width", texts::WIDTH, Some(opening.width)),
                    measure("clear", texts::CLEAR, Some(opening.clear)),
                ],
            ),
            Row::Girder(_, beam) => {
                let mut present = vec![
                    measure("width", texts::WIDTH, Some(beam.section.width)),
                    measure("height", texts::HEIGHT, Some(beam.section.height)),
                ];
                if let Some(posts) = beam.posts {
                    present.push(measure("spacing", texts::POST_SPACING, Some(posts.spacing)));
                }
                ("floor.girder", "girder", texts::GIRDER, present)
            }
            Row::Other(other, edit) => {
                let (edit, create) = (edit?, snapshot.spec(&format!("{}.create", other.kind))?);
                let present = fields::of_other(edit, other, language);
                (edit.id, other.kind, create.word, present)
            }
        };
        let number = match row {
            Row::Element(_, number, ..) => number,
            _ => row.number(),
        };
        let home = match row {
            Row::Element(.., element) => element.joint.map(|joint| ("joint", joint)),
            Row::TimberOpening(wall, _) => Some(("timberwall", wall)),
            Row::RoofOpening(roof, _) | Row::Dormer(roof, _) | Row::Join(roof, _) => {
                Some(("roof", roof.number))
            }
            Row::FloorOpening(floor, _) | Row::Girder(floor, _) => Some(("floor", floor.number)),
            _ => None,
        };
        // In a drawing of an earlier version another window may have the number of this opening.
        let window = match row {
            Row::Opening(..) => {
                let own = snapshot
                    .others
                    .iter()
                    .filter(|other| other.kind == "windows");
                let mut own = own.filter(|own| {
                    own.params.get("opening").and_then(Value::as_u64) == Some(number)
                });
                own.next().map(|own| ("window", own.number))
            }
            _ => None,
        };
        // The distance of a joint in a roof is measured on the side of the element.
        let side = match row {
            Row::Element(.., element) => element.side,
            _ => None,
        };
        // The joists of a floor have a command of their own.
        let command = |key: &str| match row {
            Row::Roof(_) if matches!(key, "widest" | "heaviest") => DIVIDE_ROOF,
            Row::Roof(_)
                if matches!(
                    key,
                    "tie"
                        | "every"
                        | "collar_height"
                        | "collar_width"
                        | "collar_depth"
                        | "setback"
                        | "bolts"
                        | "diameter"
                        | "trimmer_joint"
                        | "tie_joint"
                ) =>
            {
                "roof.frame"
            }
            Row::Floor(_) if matches!(key, "widest" | "longest" | "heaviest") => DIVIDE_FLOOR,
            Row::Floor(_) if !matches!(key, "name" | "height" | "length" | "width") => {
                "floor.frame"
            }
            Row::Wall(_) if matches!(key, "longest" | "heaviest") => DIVIDE,
            Row::Wall(_) if matches!(key, "storey_lap" | "storey_lap_on") => FRAME,
            _ => id,
        };
        let request = |id: &'static str, more: Option<(&str, Value)>| {
            let mut params = Map::new();
            params.insert(param.to_owned(), json!(number));
            params.extend(home.map(|(name, number)| (name.to_owned(), json!(number))));
            params.extend(side.map(|side| ("side".to_owned(), json!(side))));
            params.extend(window.map(|(name, number)| (name.to_owned(), json!(number))));
            params.extend(more.map(|(name, value)| (name.to_owned(), value)));
            Request {
                id,
                params: Value::Object(params),
            }
        };
        let is_rectangle = match row {
            Row::Roof(roof) => roof.rectangle.is_some(),
            Row::Floor(floor) => floor.rectangle.is_some(),
            _ => false,
        };
        let missed = &mut self.missed;
        let moves = &mut self.walls.moves;
        let fixing = &mut self.walls.fixing;
        let side_fields = &mut self.walls.side_fields;
        let mut shown = |fields: &mut fields::Fields, ui: &mut Ui| {
            let length = match row {
                Row::Other(wall, _) if wall.kind == "timberwall" => {
                    let length = timber_side_fields(
                        ui,
                        wall,
                        side_fields,
                        missed,
                        (snapshot, theme, language),
                    );
                    ui.end_row();
                    length
                }
                _ => None,
            };
            let of = format!("{:?}", row.key());
            let owner = texts::capital(owner.get(language));
            let of = (owner.as_str(), of.as_str());
            let left = fields.show(ui, of, &present, theme, language);
            if is_rectangle {
                choose_end(ui, moves, snapshot.spec(id), theme, language);
            }
            if let Some(heat) = row.heat() {
                let said = egui::RichText::new(heat.said(language)).color(theme.ink);
                ui.label(said).on_hover_text(heat.layers(language));
            }
            let changed = left.and_then(|(key, text)| {
                if matches!(row, Row::Wall(_)) && SCREWED.iter().any(|(own, _)| *own == key) {
                    let look = (snapshot, language);
                    let screw = fields.read((SCREWS, "screw"), &text, look, missed)?;
                    return Some(Request {
                        id: SCREWS,
                        params: json!({"wall": number, "situation": key, "screw": screw}),
                    });
                }
                let id = command(key);
                let value = fields.read((id, key), &text, (snapshot, language), missed)?;
                let mut request = request(id, Some((key, value)));
                if is_rectangle
                    && matches!(key, "length" | "width")
                    && let Some(end) = *moves
                    && let Some(params) = request.params.as_object_mut()
                {
                    params.insert("end".to_owned(), json!(end));
                }
                Some(request)
            });
            let built = match row {
                Row::Wall(wall) => details_of_wall(ui, wall, snapshot, theme, language),
                Row::Roof(roof) => choose_group(ui, roof.group(), snapshot, theme, language),
                Row::Opening(wall, opening) => {
                    details_of_opening(ui, wall, opening, snapshot, theme, language)
                }
                _ => None,
            };
            let built = built.map(|(key, name)| request(id, Some((key, json!(name)))));
            let divided = match row {
                Row::Wall(wall) => division_of_wall(ui, wall, snapshot, theme, language)
                    .map(|told| request(DIVIDE, Some(told))),
                Row::Floor(floor) => {
                    let is_divided = floor.limits().is_some() || !floor.apart.is_empty();
                    let look = (snapshot, theme, language);
                    in_elements(ui, DIVIDE_FLOOR, is_divided, look)
                        .map(|told| request(DIVIDE_FLOOR, Some(told)))
                }
                Row::Roof(roof) => division_of_roof(ui, roof, snapshot, theme, language)
                    .map(|told| request(DIVIDE_ROOF, Some(told))),
                _ => None,
            };
            let screwed = match (row, snapshot.spec(SCREWS)) {
                (Row::Wall(_), Some(spec)) => {
                    let label = spec.label.get(language);
                    let button = widgets::text_button(ui, theme, label, None, false);
                    let button = button.on_hover_text(spec.help.get(language));
                    button.clicked().then_some(Request {
                        id: SCREWS,
                        params: Value::Null,
                    })
                }
                _ => None,
            };
            let look = (snapshot, theme, language);
            let fastened = fastening_of(ui, row, fixing, missed, look);
            let changed = changed
                .or(built)
                .or(divided)
                .or(fastened)
                .or(screwed)
                .or(length);
            let (label, remove) = if row.is_inside() {
                let remove = Some(("remove", json!(true)));
                let label = match row {
                    // It follows the greatest size and weight.
                    Row::Element(.., element) if element.joint.is_none() => return changed,
                    Row::Element(..) => texts::REMOVE_JOINT,
                    Row::Dormer(..) => texts::REMOVE_DORMER,
                    Row::Join(..) => texts::PART_ROOFS,
                    Row::Girder(..) => texts::REMOVE_GIRDER,
                    _ => texts::REMOVE_OPENING,
                };
                (label, request(id, remove))
            } else {
                let delete = snapshot.spec(&format!("{param}.delete"))?;
                (delete.label, request(delete.id, None))
            };
            let button = widgets::text_button(ui, theme, label.get(language), None, false);
            changed.or_else(|| button.clicked().then_some(remove))
        };
        self.walls.fields.below(ui, theme, |fields, ui| {
            let mut request = shown(fields, ui);
            // How the element hangs that is chosen here, beside each other, as the rows above need the room.
            if let Some(balance) = &snapshot.balance {
                ui.end_row();
                let heading = texts::AT_THE_CRANE.get(language);
                let font = theme::strong(theme::text::BODY);
                ui.label(egui::RichText::new(heading).font(font).color(theme.ink));
                for line in &balance.lines {
                    let said = texts::in_quotes(line.get(language), language);
                    ui.label(egui::RichText::new(said).color(theme.ink_quiet));
                    let Some(next) = line.next.as_deref() else {
                        continue;
                    };
                    let label = next.label.get(language);
                    if widgets::text_button(ui, theme, label, None, false).clicked() {
                        request = Some(Request {
                            id: next.id,
                            params: Value::Object(next.params.clone()),
                        });
                    }
                }
            }
            request
        })
    }
}

fn timber_side_fields(
    ui: &mut Ui,
    wall: &Other,
    drafts: &mut Vec<Fields>,
    missed: &mut Option<Message>,
    (snapshot, theme, language): (&Snapshot, &Theme, Language),
) -> Option<Request> {
    let sides = wall.params.get("sides")?.as_array()?;
    let parts = wall.params.get("side_parts")?;
    let command = "timberwall.edit";
    drafts.resize_with(sides.len(), Fields::default);
    let mut changed = None;
    for (side, fields) in sides.iter().zip(drafts) {
        let Some((number, length)) = side
            .get("side")
            .and_then(Value::as_u64)
            .zip(side.get("length").and_then(Value::as_f64))
        else {
            continue;
        };
        let own = parts.get(number.to_string()).and_then(Value::as_array);
        let is_selected = own.is_some_and(|parts| {
            parts
                .iter()
                .filter_map(Value::as_u64)
                .any(|id| snapshot.selection.binary_search(&id).is_ok())
        });
        let side = Text::new("Side", "Seite").get(language);
        let owner = format!("{side} {number}");
        let label = if is_selected {
            let chosen = Text::new("selected", "gewählt").get(language);
            egui::RichText::new(format!("{owner} ({chosen})")).strong()
        } else {
            egui::RichText::new(&owner)
        };
        let present = [fields::measure(
            "length",
            texts::LENGTH,
            Some(length),
            language,
        )];
        let left = ui
            .horizontal(|ui| {
                ui.label(label);
                fields.show(ui, (&owner, wall.number), &present, theme, language)
            })
            .inner;
        if let Some((key, text)) = left
            && let Some(value) = fields.read((command, key), &text, (snapshot, language), missed)
        {
            changed = Some(Request {
                id: command,
                params: json!({"timberwall": wall.number, "side": number, "length": value}),
            });
        }
    }
    changed
}

/// A box to choose a detail or a group from, with what stands for none of them first. Returns what the
/// command takes for it.
fn choose_detail(
    ui: &mut Ui,
    (key, label): (&str, Text),
    (none, shown): (Text, Option<&str>),
    names: &[&str],
    theme: &Theme,
    language: Language,
) -> Option<String> {
    let label = label.get(language);
    let none = none.get(language);
    let all = std::iter::once(none).chain(names.iter().copied());
    let shown = shown.unwrap_or(none);
    let chosen = choose_labelled(ui, (key, label), shown, all, theme)?;
    Some(match chosen.checked_sub(1) {
        None => "none".to_owned(),
        Some(at) => (*names.get(at)?).to_owned(),
    })
}

/// The details of these situations that have to be chosen: not the usual ones.
fn further_details<'a>(
    group: Option<&GroupMark>,
    situations: &[&str],
    snapshot: &'a Snapshot,
    language: Language,
) -> Vec<&'a str> {
    let group = group.and_then(|mark| snapshot.group(&mark.id));
    let details = group.map_or(&[][..], |group| &group.details);
    let further = details
        .iter()
        .filter(|detail| !detail.is_usual && situations.contains(&detail.situation));
    further.map(|detail| detail.name.get(language)).collect()
}

/// Which end of a rectangular roof or floor moves with a new length or width.
fn choose_end(
    ui: &mut Ui,
    moves: &mut Option<&'static str>,
    spec: Option<&CommandSpec>,
    theme: &Theme,
    language: Language,
) {
    let mut params = spec.into_iter().flat_map(|spec| spec.params);
    let Some(ParamKind::Choice(ends)) = params.find(|p| p.name == "end").map(|own| own.kind) else {
        return;
    };
    let shown = ends.iter().find(|end| Some(end.key) == *moves);
    let Some(shown) = shown.or(ends.first()) else {
        return;
    };
    let all = ends.iter().map(|end| end.label.get(language));
    let label = texts::END_THAT_MOVES.get(language);
    let shown = shown.label.get(language);
    if let Some(chosen) = choose_labelled(ui, ("end", label), shown, all, theme) {
        *moves = ends.get(chosen).map(|end| end.key);
    }
}

/// The group of a wall or a roof.
fn choose_group(
    ui: &mut Ui,
    mark: Option<&GroupMark>,
    snapshot: &Snapshot,
    theme: &Theme,
    language: Language,
) -> Option<(&'static str, String)> {
    let groups = snapshot.groups.iter();
    let names: Vec<&str> = groups.map(|group| group.name.get(language)).collect();
    let shown = mark.map(|mark| {
        let group = snapshot.group(&mark.id);
        group.map_or(mark.name.as_str(), |group| group.name.get(language))
    });
    let key = ("details", texts::DETAIL_GROUP);
    let shown = (texts::NO_GROUP, shown);
    let name = choose_detail(ui, key, shown, &names, theme, language)?;
    Some(("details", name))
}

/// The group of a wall, and the details of its ends if the group has more than the usual ones.
fn details_of_wall(
    ui: &mut Ui,
    wall: &Wall,
    snapshot: &Snapshot,
    theme: &Theme,
    language: Language,
) -> Option<(&'static str, String)> {
    let mut chosen = choose_group(ui, wall.group.as_ref(), snapshot, theme, language);
    let situations = ["end", "corner", "inner_corner", "tee"];
    let further = further_details(wall.group.as_ref(), &situations, snapshot, language);
    for (key, label, own) in [
        ("start_detail", texts::AT_START, &wall.start_detail),
        ("end_detail", texts::AT_END, &wall.end_detail),
    ] {
        let own = own.as_ref().map(|own: &ChosenDetail| own.name.as_str());
        if !further.is_empty() || own.is_some() {
            let shown = (texts::USUAL, own);
            let name = choose_detail(ui, (key, label), shown, &further, theme, language);
            chosen = name.map(|name| (key, name)).or(chosen);
        }
    }
    chosen
}

/// Whether a wall is taken apart into elements, and the detail of its joints if its group has more than the
/// usual one. Returns what [`DIVIDE`] is told beside the wall.
fn division_of_wall(
    ui: &mut Ui,
    wall: &Wall,
    snapshot: &Snapshot,
    theme: &Theme,
    language: Language,
) -> Option<(&'static str, Value)> {
    let is_divided = wall.joints().is_some() || !wall.apart.is_empty();
    let own = wall.joint_detail.as_ref().map(|own| own.name.as_str());
    let further = further_details(wall.group.as_ref(), &["joint"], snapshot, language);
    let told = is_divided
        .then(|| detail_of_joints(ui, own, &further, theme, language))
        .flatten();
    in_elements(ui, DIVIDE, is_divided, (snapshot, theme, language)).or(told)
}

/// The same of a roof, for [`DIVIDE_ROOF`].
fn division_of_roof(
    ui: &mut Ui,
    roof: &Roof,
    snapshot: &Snapshot,
    theme: &Theme,
    language: Language,
) -> Option<(&'static str, Value)> {
    let is_divided = roof.limits().is_some() || !roof.apart.is_empty();
    let further = further_details(roof.group(), &["roof_joint"], snapshot, language);
    let told = is_divided
        .then(|| detail_of_joints(ui, roof.detail(), &further, theme, language))
        .flatten();
    let look = (snapshot, theme, language);
    in_elements(ui, DIVIDE_ROOF, is_divided, look).or(told)
}

/// The detail for the joints between elements, if there are more than the usual one.
fn detail_of_joints(
    ui: &mut Ui,
    own: Option<&str>,
    further: &[&str],
    theme: &Theme,
    language: Language,
) -> Option<(&'static str, Value)> {
    if further.is_empty() && own.is_none() {
        return None;
    }
    let key = ("joint_detail", texts::JOINT_OF_ELEMENTS);
    let shown = (texts::USUAL, own);
    let name = choose_detail(ui, key, shown, further, theme, language)?;
    Some(("detail", json!(name)))
}

/// What holds the sheets of a wall, a floor or a roof, layer by layer.
fn fastening_of(
    ui: &mut Ui,
    row: Row<'_>,
    (fields, place): &mut (Fields, usize),
    missed: &mut Option<Message>,
    (snapshot, theme, language): (&Snapshot, &Theme, Language),
) -> Option<Request> {
    let layers = row.sheet_layers();
    if layers.is_empty() || row.elements().is_empty() {
        return None;
    }
    let spec = snapshot.spec(FASTEN)?;
    let mut params = spec.params.iter();
    let ParamKind::Choice(kinds) = params.find(|param| param.name == "kind")?.kind else {
        return None;
    };
    let ParamKind::Choice(on_site) = params.find(|param| param.name == "site_kind")?.kind else {
        return None;
    };
    ui.end_row();
    let shown = layers.get(*place).or(layers.first())?;
    let names = layers.iter().map(|layer| layer.name(language));
    let label = ("sheets", texts::SHEET_LAYER.get(language));
    let other = choose_labelled(ui, label, shown.name(language), names, theme);
    if let Some(other) = other {
        *place = other;
        return None;
    }
    let request = |key: &str, value: Value| Request {
        id: FASTEN,
        params: json!({ "elements": row.elements(), "layer": shown.layer, key: value }),
    };
    // Without `layer`, which is for single sheets.
    let kinds: Vec<_> = kinds.iter().filter(|kind| kind.key != "layer").collect();
    let own = shown.fixing.as_ref();
    let now = own.map_or("none", |own| own.kind.as_str());
    let now = kinds.iter().find(|kind| kind.key == now)?;
    let names = kinds.iter().map(|kind| kind.label.get(language));
    let label = ("held_by", texts::HELD_BY.get(language));
    let kind = choose_labelled(ui, label, now.label.get(language), names, theme);
    if let Some(kind) = kind.and_then(|at| kinds.get(at)) {
        return Some(request("kind", json!(kind.key)));
    }
    let own = own?;
    let fastener = own.site.as_ref().and_then(|site| site.fastener.as_ref());
    let now = fastener.map_or("same", |own| own.kind.as_str());
    let now = on_site.iter().find(|kind| kind.key == now)?;
    let names = on_site.iter().map(|kind| kind.label.get(language));
    let label = ("held_on_site", texts::ON_SITE.get(language));
    let kind = choose_labelled(ui, label, now.label.get(language), names, theme);
    if let Some(kind) = kind.and_then(|at| on_site.get(at)) {
        return Some(request("site_kind", json!(kind.key)));
    }
    let measure = |key, label, value| fields::measure(key, label, value, language);
    let size = [own.diameter, own.length].map(|size| format::decimal(size, 2, language));
    let mut present = vec![fields::text(
        "size",
        texts::FASTENER_SIZE,
        70.0,
        &size.join("x"),
    )];
    present.extend(
        own.crown
            .map(|crown| measure("crown", texts::CROWN, Some(crown))),
    );
    // As wide as the words that stand in it, and its own edges.
    let middle = texts::MIDDLE_OF_TIMBER.get(language);
    let wide = (words(ui, middle) + 20.0).max(100.0);
    let distance = match own.distance {
        Some(distance) => format::decimal(distance, 1, language),
        None => middle.to_owned(),
    };
    present.extend([
        measure("edge", texts::AT_EDGES, Some(own.edge)),
        measure("field", texts::IN_FIELD, Some(own.field)),
        fields::text("distance", texts::FROM_EDGE, wide, &distance),
        fields::text("rows", texts::EDGE_ROWS, 40.0, &own.rows.to_string()),
    ]);
    let spacing = own.site.as_ref().map(|site| site.spacing);
    let spacing = spacing.map_or_else(String::new, |own| format::decimal(own, 1, language));
    present.push(fields::text("site", texts::SITE_SPACING, 60.0, &spacing));
    present.extend(fastener.map(|own| {
        let size = [own.diameter, own.length].map(|size| format::decimal(size, 2, language));
        fields::text("site_size", texts::SITE_SIZE, 70.0, &size.join("x"))
    }));
    let owner = texts::HELD_BY.get(language);
    let of = format!("{:?} {}", row.key(), shown.layer);
    let (key, text) = fields.show(ui, (owner, of), &present, theme, language)?;
    if matches!(key, "distance" | "site") && text.is_empty() {
        return Some(request(key, json!("none")));
    }
    let value = fields.read((FASTEN, key), &text, (snapshot, language), missed)?;
    Some(request(key, value))
}

/// The box that says whether a wall, a floor or a roof is taken apart into elements. Returns what the command is told
/// if it was clicked.
fn in_elements(
    ui: &mut Ui,
    command: &str,
    is_divided: bool,
    (snapshot, theme, language): (&Snapshot, &Theme, Language),
) -> Option<(&'static str, Value)> {
    let label = snapshot.spec(command)?.label.get(language);
    let is_clicked = widgets::checkbox(ui, theme, label, Some(is_divided), true).clicked();
    is_clicked.then(|| ("remove", json!(is_divided)))
}

/// Which of the two walls the sheets stand over on, with the words of the command.
fn storey_lap_on(on: &str, snapshot: &Snapshot, language: Language) -> Option<fields::Field> {
    let mut params = snapshot.spec(FRAME)?.params.iter();
    let param = params.find(|param| param.name == "storey_lap_on")?;
    let field = fields::of_param(param, &json!(on), language)?;
    Some(fields::Field {
        label: texts::STOREY_LAP_ON,
        width: 100.0,
        ..field
    })
}

/// Fields for how large elements may be, called as the command calls them.
fn limits_of(
    command: &str,
    limits: &[(&str, f64)],
    snapshot: &Snapshot,
    language: Language,
) -> Vec<fields::Field> {
    let params = snapshot.spec(command).map_or(&[][..], |spec| spec.params);
    let fields = limits.iter().filter_map(|(name, value)| {
        let param = params.iter().find(|param| param.name == *name)?;
        fields::of_param(param, &json!(value), language)
    });
    fields.collect()
}

/// The detail of a window or door if the group of its wall has more than the usual one.
fn details_of_opening(
    ui: &mut Ui,
    wall: &Wall,
    opening: &Opening,
    snapshot: &Snapshot,
    theme: &Theme,
    language: Language,
) -> Option<(&'static str, String)> {
    let further = further_details(wall.group.as_ref(), &[&opening.kind], snapshot, language);
    let own = opening.detail.as_ref().map(|own| own.name.as_str());
    if further.is_empty() && own.is_none() {
        return None;
    }
    let shown = (texts::USUAL, own);
    let key = ("detail", texts::DETAIL);
    let name = choose_detail(ui, key, shown, &further, theme, language)?;
    Some(("detail", name))
}

/// The construction that everything selected belongs to. All parts of an element of a wall stand for that
/// element, some of them for the wall.
fn owner_of(rows: &[Row<'_>], selection: &[u64]) -> Option<Key> {
    let first = selection.first()?;
    let is_element = |row: &&Row<'_>| matches!(row, Row::Element(..));
    let holds = |row: &&Row<'_>| {
        let own = row.elements();
        let may_be = !is_element(row) || own.len() == selection.len();
        may_be && own.contains(first) && selection.iter().all(|id| own.contains(id))
    };
    let elements = rows.iter().filter(is_element).find(holds);
    let owner = elements.or_else(|| rows.iter().find(holds))?;
    Some(owner.key())
}

/// The link in the part inspector goes to the construction, not a division of it.
pub(crate) fn construction_of(snapshot: &Snapshot) -> Option<(Key, Text, u64)> {
    let rows = snapshot
        .walls
        .iter()
        .map(Row::Wall)
        .chain(snapshot.roofs.iter().map(Row::Roof))
        .chain(snapshot.floors.iter().map(Row::Floor))
        .chain(snapshot.others.iter().map(|other| Row::Other(other, None)));
    let selection = &snapshot.selection;
    let mut owners = rows.filter(|row| {
        row.elements()
            .iter()
            .any(|id| selection.binary_search(id).is_ok())
    });
    let owner = owners.next()?;
    let ids: BTreeSet<_> = owner.elements().iter().copied().collect();
    if owners.next().is_some() || !selection.iter().all(|id| ids.contains(id)) {
        return None;
    }
    let name = match owner {
        Row::Wall(_) => texts::WALL,
        Row::Roof(_) => texts::ROOF,
        Row::Other(other, _) => match other.kind {
            "timberwall" => Text::new("timber-framed wall", "Fachwerkwand"),
            "canopy" => Text::new("carport", "Carport"),
            _ => return None,
        },
        _ => return None,
    };
    Some((owner.key(), name, owner.number()))
}
