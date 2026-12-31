//! The lists beside the model: all elements, the lists of the parts by layout, the assemblies, the
//! walls and roofs, the groups of details, the saved views, the construction aids with the plans, the names, the findings of a check
//! and the messages. A row leads to what it stands for, and what is selected in the model marks its rows.

mod aids;
mod assemblies;
mod catalog;
mod details;
mod drawings;
mod fields;
mod findings;
mod layouts;
mod levels;
mod materials;
mod messages;
mod names;
mod parts;
mod values;
mod views;
mod walls;

use std::{cmp::Ordering, collections::BTreeSet, rc::Rc};

use egui::{
    Color32, ComboBox, CursorIcon, Id, Key, Modifiers, Rect, Role, ScrollArea, Sense, Stroke, Ui,
    Vec2, WidgetInfo, pos2, vec2,
};
use frato_command::{
    Among, Cell, CommandHost, CuttingChoice, ElementView, Fallback, InsulationBy, InsulationChoice,
    Language, ListRow, ListView, Message, ParamSpec, PartFilter, Text,
};
use frato_geom::DVec3;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::{
    chosen::{self, Choose, Chosen},
    format,
    icons::Icon,
    input,
    inspector::{kind_icon, kind_text},
    notices::Said,
    prompt::Request,
    snapshot::Snapshot,
    sorting::{compare_cells, compare_elements, compare_texts, finished_length},
    table::{self, Act, CellPlace, Column, Grid, RowLook, TableView},
    texts,
    theme::{self, Theme, size, space, stroke},
    ui::{LookAt, or_default},
    widgets,
};

use aids::Aids;
use assemblies::Assemblies;
use catalog::Catalog;
use details::Details;
use fields::Fields;
pub(crate) use findings::Findings;
pub use findings::Spot;
use materials::Materials;
use names::Names;
pub(crate) use parts::{BOARDS, CUTTING};
use values::Values;
use views::Views;
use walls::Walls;
pub(crate) use walls::{Key as ConstructionKey, construction_of};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ListTab {
    #[default]
    Elements,
    /// The lists of the parts, by layout.
    Parts,
    /// Storeys, constructions and groups as a tree. It shares its tab with the assemblies, since one more would not
    /// fit beside the others in a narrow window.
    Structure,
    Assemblies,
    /// The constructions: walls with their openings, roofs, floors with theirs, and what else there is.
    Walls,
    /// The groups of construction details.
    Details,
    /// The parts that are kept for all drawings.
    Catalog,
    /// The saved views, and what can be seen by the values of an attribute.
    Views,
    /// The plans that are kept in the drawing. They share the tab of the saved views.
    Drawings,
    Aids,
    /// The list of materials.
    Materials,
    /// The table of names and what each of them means for lists and files.
    Names,
    /// What the last check has found.
    Findings,
    /// What the program has said.
    Messages,
}

/// What somebody chose for the lists of the parts, kept from one start to the next.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ListChoice {
    /// The id of the list; the first one if the session does not know it.
    #[serde(deserialize_with = "or_default")]
    pub layout: String,
    /// For the cutting plan, as they were typed. Empty means the usual ones of the settings.
    #[serde(deserialize_with = "or_default")]
    pub stock: String,
    #[serde(deserialize_with = "or_default")]
    pub kerf: String,
    #[serde(deserialize_with = "or_default")]
    pub trim: String,
    #[serde(deserialize_with = "or_default")]
    pub trim_end: String,
    /// The sizes and the saw kerf for whole boards.
    #[serde(deserialize_with = "or_default")]
    pub boards: String,
    #[serde(deserialize_with = "or_default")]
    pub board_kerf: String,
    /// For the insulation and the membranes.
    #[serde(deserialize_with = "or_default")]
    pub roll: String,
    #[serde(deserialize_with = "or_default")]
    pub overlap: String,
    #[serde(deserialize_with = "or_default")]
    pub oversize: String,
    #[serde(deserialize_with = "or_default")]
    pub waste: String,
}

impl ListChoice {
    /// What the plans for bars and for boards take from here when they are not told it. The stock of the bars is not
    /// among it: what stands above the plan is for that plan, and the settings have another one. A text that is no
    /// number says nothing.
    pub fn usual_plans(&self, language: Language) -> [CuttingChoice; 2] {
        let context = input::Context {
            language,
            ..Default::default()
        };
        let read = |kind, text: &str| input::field_value(kind, text, &context).ok();
        let length = |text: &str| read(input::FieldKind::Length, text)?.as_f64();
        let sizes = read(input::FieldKind::Sizes, &self.boards);
        let bars = CuttingChoice {
            kerf: length(&self.kerf),
            trim: length(&self.trim),
            trim_end: length(&self.trim_end),
            ..CuttingChoice::default()
        };
        let boards = CuttingChoice {
            boards: true,
            stock: sizes.and_then(|sizes| sizes.as_str().map(str::to_owned)),
            kerf: length(&self.board_kerf),
            ..CuttingChoice::default()
        };
        [bars, boards]
    }
}

impl Default for ListChoice {
    fn default() -> Self {
        Self {
            layout: "production".to_owned(),
            stock: String::new(),
            kerf: String::new(),
            trim: String::new(),
            trim_end: String::new(),
            boards: String::new(),
            board_kerf: String::new(),
            roll: String::new(),
            overlap: String::new(),
            oversize: String::new(),
            waste: String::new(),
        }
    }
}

#[derive(Debug, Default)]
pub(crate) struct Lists {
    elements: Grid,
    parts: Grid,
    /// The rows of the cutting plan.
    bars: Grid,
    structure: levels::Structure,
    assemblies: Assemblies,
    walls: Walls,
    details: Details,
    catalog: Catalog,
    views: Views,
    drawings: drawings::Plans,
    values: Values,
    aids: Aids,
    materials: Materials,
    names: Names,
    pub findings: Findings,
    pub message_to_reveal: Option<u64>,
    /// The frame in which the lists were drawn last, and of which drawing.
    drawn: Option<(u64, u64)>,
    /// The selection as it was shown last. If it changed without us, the list follows it.
    followed: Vec<u64>,
    revision: Option<u64>,
    /// The list whose rows are arranged.
    shown: Option<Rc<Result<ListView, Message>>>,
    /// The only group in the lists of the parts.
    group: Option<String>,
    /// The only storey in them.
    storey: Option<String>,
    /// Only what is not hidden now is in them.
    only_visible: bool,
    /// The rows of each element stand together in them.
    by_element: bool,
    /// Those of each assembly do.
    by_assembly: bool,
    /// What the written list has a table for each of.
    each: Option<&'static str>,
    /// What narrows a list down is in sight, also where there is little room for the rows.
    filters_open: bool,
    /// The settings of a list of one's own.
    layouts: layouts::Layouts,
    /// A cutting plan stands in the place of the list.
    cutting: Option<Plan>,
    /// What the list of the insulation has a row for.
    insulation_by: InsulationBy,
    /// Why something could not be done.
    pub missed: Option<Message>,
}

/// What stands in the place of a list of the parts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Plan {
    /// Timbers from bars.
    Bars,
    /// Panels from whole boards.
    Boards,
    /// How much insulation and membrane to order.
    Insulation,
}

/// What somebody did in the lists.
#[derive(Debug, Default)]
pub(crate) struct Done {
    pub requests: Vec<Request>,
    /// A command that is to ask for its values.
    pub begins: Option<&'static str>,
    pub look_at: Option<LookAt>,
}

impl Done {
    fn select(mode: &str, ids: &[u64]) -> Self {
        Self {
            requests: vec![select(mode, ids)],
            ..Self::default()
        }
    }

    /// Selects parts and moves the view there. Some may be gone since somebody named them.
    pub fn show(elements: &[u64], place: Option<(DVec3, f64)>, snapshot: &Snapshot) -> Self {
        let is_there = |id: &u64| snapshot.element(*id).is_some();
        let elements: Vec<u64> = elements.iter().copied().filter(is_there).collect();
        let requests = if elements.is_empty() {
            Vec::new()
        } else {
            vec![select("replace", &elements)]
        };
        Self {
            begins: None,
            requests,
            look_at: Some(LookAt { elements, place }),
        }
    }
}

/// What the lists may change besides the model.
pub(crate) struct Desk<'a> {
    pub tab: &'a mut ListTab,
    pub choice: &'a mut ListChoice,
    pub chosen: &'a mut Chosen,
    /// The lengths in stock that the cutting plan takes if nobody types others.
    pub usual_stock: Option<&'a str>,
    pub messages: &'a [Said],
}

const TABS: f32 = 32.0;

impl ListTab {
    /// Those with a tab of their own.
    const ALL: [Self; 12] = [
        Self::Elements,
        Self::Parts,
        Self::Assemblies,
        Self::Walls,
        Self::Details,
        Self::Catalog,
        Self::Views,
        Self::Aids,
        Self::Materials,
        Self::Names,
        Self::Findings,
        Self::Messages,
    ];

    /// The tab it stands behind.
    fn at(self) -> Self {
        match self {
            Self::Structure => Self::Assemblies,
            Self::Drawings => Self::Views,
            own => own,
        }
    }

    /// What gets the keyboard when somebody goes to the lists.
    pub(crate) fn entry(self) -> Id {
        table::table_id(self.name())
    }

    fn name(self) -> &'static str {
        match self {
            Self::Elements => "elements",
            Self::Parts => "parts",
            Self::Structure => "structure",
            Self::Assemblies => "assemblies",
            Self::Walls => "walls",
            Self::Details => "details",
            Self::Catalog => "catalog",
            Self::Views => "views",
            Self::Drawings => "drawings",
            Self::Aids => "aids",
            Self::Materials => "materials",
            Self::Names => "names",
            Self::Findings => "findings",
            Self::Messages => "messages",
        }
    }

    fn title(self) -> Text {
        match self {
            Self::Elements => texts::ELEMENT_LIST,
            Self::Parts => texts::PART_LISTS,
            Self::Structure => texts::STRUCTURE,
            Self::Assemblies => texts::ASSEMBLIES,
            Self::Walls => texts::CONSTRUCTIONS,
            Self::Details => texts::DETAIL_GROUPS,
            Self::Catalog => texts::CATALOG,
            Self::Views => texts::VIEWS,
            Self::Drawings => texts::DRAWINGS,
            Self::Aids => texts::AIDS,
            Self::Materials => texts::MATERIALS,
            Self::Names => texts::NAMES,
            Self::Findings => texts::FINDINGS,
            Self::Messages => texts::MESSAGES,
        }
    }
}

impl Lists {
    pub fn show(
        &mut self,
        ui: &mut Ui,
        snapshot: &mut Snapshot,
        host: &dyn CommandHost,
        mut desk: Desk<'_>,
        theme: &Theme,
        language: Language,
    ) -> Done {
        ui.spacing_mut().item_spacing = Vec2::ZERO;
        let counts = |tab: ListTab| match tab {
            ListTab::Elements => snapshot.elements.len(),
            ListTab::Assemblies => snapshot.assemblies.len(),
            ListTab::Walls => {
                let known = snapshot.walls.len() + snapshot.roofs.len() + snapshot.floors.len();
                known + snapshot.others.len()
            }
            ListTab::Views => snapshot.views.len() + snapshot.drawings.len(),
            ListTab::Aids => snapshot.aids.len() + snapshot.plans.len(),
            ListTab::Findings => self.findings.count(),
            // Some come with the program, so a number would always stand there.
            ListTab::Parts
            | ListTab::Structure
            | ListTab::Drawings
            | ListTab::Details
            // To count them, their folder would have to be read.
            | ListTab::Catalog
            | ListTab::Materials
            | ListTab::Names
            | ListTab::Messages => 0,
        };
        let before = desk.tab.at();
        tabs(ui, counts, desk.tab, theme, language);
        let frame = ui.ctx().cumulative_frame_nr();
        let drawing = snapshot.document.drawing;
        let last = self.drawn.replace((frame, drawing));
        let was_here = last.is_some_and(|(last, own)| frame <= last + 1 && own == drawing);
        // Whoever comes to an empty list of saved views would think that the plans are gone.
        if *desk.tab == ListTab::Views
            && (before != ListTab::Views || !was_here)
            && self.values.is_of_saved()
            && snapshot.views.is_empty()
            && !snapshot.drawings.is_empty()
        {
            *desk.tab = ListTab::Drawings;
            ui.memory_mut(|memory| {
                if memory.has_focus(ListTab::Views.entry()) {
                    memory.request_focus(ListTab::Drawings.entry());
                }
            });
        }
        self.follow(snapshot);
        match desk.tab {
            ListTab::Elements => self.element_list(ui, snapshot, theme, language),
            ListTab::Parts => self.part_lists(ui, snapshot, host, &mut desk, theme, language),
            ListTab::Structure | ListTab::Assemblies => {
                bar(ui, |ui| {
                    for own in [ListTab::Assemblies, ListTab::Structure] {
                        let label = own.title().get(language);
                        if widgets::choice(ui, label, *desk.tab == own, Role::RadioButton, theme) {
                            *desk.tab = own;
                        }
                    }
                });
                if *desk.tab == ListTab::Structure {
                    self.structure_list(ui, snapshot, theme, language)
                } else {
                    self.assembly_list(ui, snapshot, theme, language)
                }
            }
            ListTab::Walls => self.wall_list(ui, snapshot, desk.chosen, theme, language),
            ListTab::Details => self.detail_list(ui, snapshot, host, theme, language),
            ListTab::Catalog => self.catalog_list(ui, snapshot, host, theme, language),
            ListTab::Views | ListTab::Drawings => {
                self.views_and_values(ui, snapshot, desk.tab, theme, language)
            }
            ListTab::Aids => self.aid_list(ui, snapshot, desk.chosen, theme, language),
            ListTab::Materials => self.material_list(ui, snapshot, theme, language),
            ListTab::Names => self.name_list(ui, snapshot, theme, language),
            ListTab::Findings => self.finding_list(ui, snapshot, theme, language),
            ListTab::Messages => self.message_list(ui, desk.messages, snapshot, theme, language),
        }
    }

    /// Renews what depends on the model, and moves to what was selected elsewhere.
    fn follow(&mut self, snapshot: &Snapshot) {
        let grid = &mut self.elements;
        if self.revision != Some(snapshot.document.revision) {
            self.revision = Some(snapshot.document.revision);
            arrange_elements(grid, &snapshot.elements);
        }
        if self.followed != snapshot.selection {
            self.followed.clone_from(&snapshot.selection);
            let is_selected = |index: &usize| {
                let element = snapshot.elements.get(*index);
                element.is_some_and(|element| element.selected)
            };
            if let Some(row) = grid.order.iter().position(is_selected) {
                grid.cursor = row;
                grid.anchor = row;
                grid.rows.reveal(row);
            }
        }
    }

    fn element_list(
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
        let column = |key, label: Text, unit, least, grow, right| Column {
            key,
            label: label.get(language),
            unit,
            least,
            grow,
            right,
        };
        let mut columns = vec![
            column("id", texts::ID, "", 50.0, 0.0, true),
            column("part", texts::PART, "", 78.0, 0.0, true),
            column("kind", texts::KIND, "", 122.0, 0.0, false),
            column("name", texts::NAME, "", 100.0, 3.0, false),
            column("group", texts::GROUP, "", 90.0, 2.0, false),
            column("subgroup", texts::SUBGROUP, "", 90.0, 1.0, false),
            column("material", texts::MATERIAL, "", 74.0, 1.0, false),
            column("length", texts::LENGTH, "mm", 80.0, 0.0, true),
            column("width", texts::WIDTH, "mm", 78.0, 0.0, true),
            column("height", texts::HEIGHT, "mm", 80.0, 0.0, true),
            column("comment", texts::COMMENT, "", 100.0, 2.0, false),
            column("visible", texts::VISIBLE, "", 62.0, 0.0, false),
        ];
        let mut elements = snapshot.elements.iter();
        if elements.any(|element| element.order_number.is_some()) {
            columns.insert(2, column("order", texts::ORDER, "", 78.0, 0.0, true));
        }
        if !snapshot.storeys.is_empty()
            && let Some(at) = columns.iter().position(|column| column.key == "material")
        {
            columns.insert(at, column("storey", texts::STOREY, "", 80.0, 1.0, false));
        }
        let mut elements = snapshot.elements.iter();
        if elements.any(|element| !element.colour.is_empty())
            && let Some(at) = columns.iter().position(|column| column.key == "length")
        {
            columns.insert(at, column("colour", texts::COLOUR, "", 80.0, 0.0, false));
        }
        let mut elements = snapshot.elements.iter();
        if elements.any(|element| (finished_length(element) - element.length).abs() > 0.05)
            && let Some(at) = columns.iter().position(|column| column.key == "comment")
        {
            columns.insert(
                at,
                column("drawn", texts::DRAWN_LENGTH, "mm", 140.0, 0.0, true),
            );
        }
        let elements = &snapshot.elements;
        let element = |grid: &Grid, row: usize| elements.get(*grid.order.get(row)?);
        let grid = &mut self.elements;
        // The lengths of the finished parts come a moment after the change that made them.
        let by_length = grid.sort.as_ref().is_some_and(|(key, _)| key == "length");
        if grid.header(ui, &columns, theme, language) || by_length {
            arrange_elements(grid, elements);
        }
        let look = |grid: &Grid, row: usize| {
            let element = element(grid, row);
            RowLook {
                selected: element.is_some_and(|element| element.selected),
                quiet: element.is_some_and(|element| !element.visible),
                label: element.map_or_else(String::new, |element| {
                    format!("#{} {}", element.id, element.name)
                }),
                ..RowLook::default()
            }
        };
        let table = TableView {
            name: ListTab::Elements.name(),
            label: texts::ELEMENT_LIST.get(language),
            columns: &columns,
            footer: 0.0,
            theme,
            language,
        };
        let act = table.show(ui, grid, look, |grid, row, cell| {
            if let Some(element) = element(grid, row) {
                element_cell(cell, element, language);
            }
        });
        let ids = |grid: &Grid, row| element(grid, row).map(|element| element.id);
        let ids = |grid: &Grid, row| ids(grid, row).into_iter().collect();
        let done = answer(act, grid, ids, snapshot);
        // The list is there already.
        if let [Request { params, .. }] = done.requests.as_slice()
            && params.get("mode").is_some_and(|mode| mode == "replace")
            && let Some(ids) = params.get("elements").and_then(Value::as_array)
        {
            self.followed = ids.iter().filter_map(Value::as_u64).collect();
            self.followed.sort_unstable();
        }
        done
    }
}

/// What was done to a row, as a change of the selection. `elements` are those behind a row.
fn answer(
    act: Option<Act>,
    grid: &mut Grid,
    elements: impl Fn(&Grid, usize) -> Vec<u64>,
    snapshot: &Snapshot,
) -> Done {
    let (mode, ids, looks) = match act {
        None | Some(Act::Switch(_)) => return Done::default(),
        Some(Act::All) => return Done::select("all", &[]),
        Some(Act::Toggle(row)) => {
            (grid.cursor, grid.anchor) = (row, row);
            let ids = elements(grid, row);
            let is_selected = |id: &u64| snapshot.selection.binary_search(id).is_ok();
            let mode = if ids.iter().all(is_selected) {
                "remove"
            } else {
                "add"
            };
            (mode, ids, false)
        }
        Some(Act::Go { row, extend }) => {
            let rows = grid.go(row, extend);
            let ids = rows.flat_map(|row| elements(grid, row)).collect();
            ("replace", ids, false)
        }
        Some(Act::Open(row)) => {
            grid.go(row, false);
            ("replace", elements(grid, row), true)
        }
    };
    if ids.is_empty() {
        return Done::default();
    }
    Done {
        requests: vec![select(mode, &ids)],
        begins: None,
        look_at: looks.then_some(LookAt {
            elements: ids,
            place: None,
        }),
    }
}

/// A box to choose from. Returns the place of what was clicked.
fn choose<'a>(
    ui: &mut Ui,
    id: &str,
    label: &str,
    shown: &str,
    names: impl Iterator<Item = &'a str>,
    width: f32,
) -> Option<usize> {
    let list = ComboBox::from_id_salt(id)
        .width(width)
        .selected_text(shown)
        .show_ui(ui, |ui| {
            let clicked = |name: &str| ui.selectable_label(name == shown, name).clicked();
            names.map(clicked).collect::<Vec<bool>>()
        });
    list.response.accessible_name(label);
    list.inner?.iter().position(|clicked| *clicked)
}

/// A box to choose from, with its label before it.
fn choose_labelled<'a>(
    ui: &mut Ui,
    (id, label): (&str, &str),
    shown: &str,
    names: impl Iterator<Item = &'a str>,
    theme: &Theme,
) -> Option<usize> {
    let sides = 2.0 * ui.spacing().button_padding.x;
    let width = fitting(ui, label, 170.0 + sides) - sides;
    with_label(ui, label, width + sides, theme, |ui| {
        choose(ui, id, label, shown, names, width)
    })
}

/// The same with a picture before every name and before the box. The pictures come in the order of the names.
fn choose_pictured<'a>(
    ui: &mut Ui,
    (id, label): (&str, &str),
    shown: &str,
    names: impl Iterator<Item = (&'a str, egui::TextureHandle)>,
    theme: &Theme,
) -> Option<usize> {
    let names: Vec<_> = names.collect();
    let image = |texture: &egui::TextureHandle| {
        let size = texture.resolution_vec2() / 2.0;
        egui::Image::new((texture.id(), size)).corner_radius(2.0)
    };
    let now = names.iter().find(|(name, _)| *name == shown);
    let picture = now.map_or(0.0, |(_, texture)| texture.resolution_vec2().x / 2.0);
    let gaps = 2.0 * ui.spacing().button_padding.x + ui.spacing().item_spacing.x;
    let width = fitting(ui, label, picture + 170.0 + gaps) - picture - gaps;
    with_label(ui, label, picture + width + gaps, theme, |ui| {
        if let Some((_, texture)) = now {
            ui.add(image(texture));
        }
        let list = ComboBox::from_id_salt(id)
            .width(width)
            .selected_text(shown)
            .show_ui(ui, |ui| {
                let clicked = |(name, texture): &(&str, egui::TextureHandle)| {
                    let button = egui::Button::image_and_text(image(texture), *name);
                    let button = button.selected(*name == shown).frame_when_inactive(false);
                    ui.add(button).clicked()
                };
                names.iter().map(clicked).collect::<Vec<bool>>()
            });
        list.response.accessible_name(label);
        list.inner?.iter().position(|clicked| *clicked)
    })
}

/// A label with what stands behind it. Both go to the next line together if this one has no room.
fn with_label<R>(
    ui: &mut Ui,
    label: &str,
    width: f32,
    theme: &Theme,
    add: impl FnOnce(&mut Ui) -> R,
) -> R {
    let ink = theme.ink_quiet;
    let gap = ui.spacing().item_spacing.x;
    if words(ui, label) + gap + width > ui.available_size_before_wrap().x {
        ui.end_row();
    }
    let both = ui.horizontal(|ui| {
        ui.label(egui::RichText::new(label).color(ink));
        add(ui)
    });
    both.inner
}

/// The width of what stands behind a label: as wanted, or what a whole line has room for. Wider than the line, it
/// would push all that follows out of sight.
fn fitting(ui: &Ui, label: &str, wanted: f32) -> f32 {
    const LEAST: f32 = 60.0;
    let room = ui.max_rect().width() - words(ui, label) - ui.spacing().item_spacing.x;
    wanted.min(room.floor().max(LEAST))
}

/// How wide a label is.
fn words(ui: &Ui, label: &str) -> f32 {
    let ink = Color32::PLACEHOLDER;
    let words = widgets::cut_text(ui.painter(), label, theme::body(), ink, f32::INFINITY);
    words.size().x.ceil()
}

/// What a whole line of a [`bar`] has left behind a label.
fn room_behind(ui: &Ui, label: &str) -> f32 {
    let sides = 2.0 * f32::from(BAR_SIDE);
    (ui.available_width() - sides - words(ui, label) - space::M).floor() - 1.0
}

fn arrange_elements(grid: &mut Grid, elements: &[ElementView]) {
    grid.arrange(elements.len(), |a, b, key| {
        match (elements.get(a), elements.get(b)) {
            (Some(a), Some(b)) => compare_elements(a, b, key),
            _ => Ordering::Equal,
        }
    });
}

/// The lists side by side. While the keyboard is in a list, the arrows to the sides change it.
fn tabs(
    ui: &mut Ui,
    count: impl Fn(ListTab) -> usize,
    tab: &mut ListTab,
    theme: &Theme,
    language: Language,
) {
    // With Shift they move the columns.
    let moves = ui.input(|input| input.modifiers.shift);
    if !moves && ui.memory(|memory| memory.has_focus(tab.entry())) {
        let pressed = |ui: &Ui, key| ui.input_mut(|input| input.consume_key(Modifiers::NONE, key));
        let at = ListTab::ALL
            .iter()
            .position(|own| *own == tab.at())
            .unwrap_or(0);
        let next = if pressed(ui, Key::ArrowRight) {
            at + 1
        } else if pressed(ui, Key::ArrowLeft) {
            at + ListTab::ALL.len() - 1
        } else {
            at
        };
        if let Some(next) = ListTab::ALL.get(next % ListTab::ALL.len())
            && *next != tab.at()
        {
            *tab = *next;
            ui.memory_mut(|memory| memory.request_focus(next.entry()));
        }
    }
    let (side, has_counts) = tab_room(ui, &count, tab.at(), language);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().interact_size.y = 0.0;
        ui.add_space(space::S);
        for own in ListTab::ALL {
            let here = tab.at() == own;
            let title = own.title().get(language);
            let (font, color) = if here {
                (theme::strong(theme::text::BODY), theme.ink)
            } else {
                (theme::body(), theme.ink_quiet)
            };
            let count = count(own);
            let text = if count > 0 && (has_counts || here) {
                format!("{title}  {count}")
            } else {
                title.to_owned()
            };
            let galley = widgets::cut_text(ui.painter(), &text, font, color, f32::INFINITY);
            let desired = vec2(galley.size().x + 2.0 * side, TABS);
            let (rect, response) = ui.allocate_exact_size(desired, Sense::click());
            let painter = ui.painter();
            if response.hovered() {
                painter.rect_filled(rect, 0, theme.raised);
            }
            if response.has_focus() {
                widgets::focus_frame(painter, rect, theme);
            }
            if here {
                let bar = Rect::from_min_max(
                    pos2(rect.left() + side, rect.bottom() - 2.0),
                    pos2(rect.right() - side, rect.bottom()),
                );
                painter.rect_filled(bar, 0, theme.ink);
            }
            let place = egui::Align2::CENTER_CENTER.align_size_within_rect(galley.size(), rect);
            painter.galley(place.min, galley, color);
            response.widget_info(|| WidgetInfo::selected(Role::Tab, true, here, title));
            if response.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                *tab = own;
            }
        }
    });
    let line = Stroke::new(stroke::LINE, theme.line);
    ui.painter()
        .hline(ui.max_rect().x_range(), ui.cursor().top(), line);
}

/// What the tabs keep free at their sides, and whether they all say how many rows they have, so that they stand in one
/// row as long as they can: a second one would take its height from the list.
fn tab_room(
    ui: &Ui,
    count: impl Fn(ListTab) -> usize,
    here: ListTab,
    language: Language,
) -> (f32, bool) {
    let gap = ui.spacing().item_spacing.x;
    let fits = |side: f32, has_counts: bool| {
        let widths = ListTab::ALL.iter().map(|own| {
            let title = own.title().get(language);
            let text = match count(*own) {
                count if count > 0 && (has_counts || *own == here) => format!("{title}  {count}"),
                _ => title.to_owned(),
            };
            // The one that is open is set a little wider than the others.
            let more = if *own == here { 1.08 } else { 1.0 };
            words(ui, &text) * more + 2.0 * side + gap
        });
        space::S + widths.sum::<f32>() <= ui.available_width()
    };
    let ways = [(space::M, true), (space::S, true), (space::M, false)];
    let mut ways = ways.into_iter();
    ways.find(|(side, has_counts)| fits(*side, *has_counts))
        .unwrap_or((space::S, false))
}

/// What a [`bar`] keeps free at its two sides.
const BAR_SIDE: i8 = 8;

/// A row of buttons and fields above a list.
fn bar<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    let around = egui::Margin::symmetric(BAR_SIDE, 6);
    let bar = egui::Frame::new().inner_margin(around).show(ui, |ui| {
        // Fields and buttons of different heights stand on one line.
        ui.spacing_mut().interact_size.y = size::BUTTON;
        let row = ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(space::M, space::S);
            add(ui)
        });
        row.inner
    });
    bar.inner
}

fn icon_and_text(place: &CellPlace<'_>, icon: Icon, text: &str) {
    sign_and_text(place, icon, None, text);
}

/// The icon in a colour of its own, if it has one.
fn sign_and_text(place: &CellPlace<'_>, icon: Icon, color: Option<Color32>, text: &str) {
    let centre = pos2(place.rect.left() + 7.0, place.rect.center().y);
    let square = place.icon(centre, icon, color);
    place.from(square.right() + 6.0).text(text);
}

fn element_cell(place: &CellPlace<'_>, element: &ElementView, language: Language) {
    let number = |number: Option<u32>| number.map(|number| number.to_string()).unwrap_or_default();
    let text = match place.column.key {
        "id" => format!("#{}", element.id),
        "part" => number(element.part_number),
        "order" => number(element.order_number),
        "kind" => {
            let text = kind_text(element.kind).get(language);
            icon_and_text(place, kind_icon(element.kind), text);
            return;
        }
        "name" => element.name.clone(),
        "group" => element.group.clone(),
        "subgroup" => element.subgroup.clone(),
        "storey" => element.storey.clone(),
        "material" => element.material.clone(),
        "colour" => format::colour(&element.colour, language),
        "comment" => element.comment.clone(),
        "length" => format::fixed(finished_length(element), 1, language),
        "drawn" => format::fixed(element.length, 1, language),
        "width" => format::decimal(element.width, 1, language),
        "height" => format::decimal(element.height, 1, language),
        "visible" => {
            let icon = if element.visible {
                Icon::Eye
            } else {
                Icon::EyeOff
            };
            let centre = pos2(place.rect.left() + 10.0, place.rect.center().y);
            place.icon(centre, icon, None);
            return;
        }
        _ => String::new(),
    };
    place.text(&text);
}

fn select(mode: &str, ids: &[u64]) -> Request {
    Request {
        id: "edit.select",
        params: if ids.is_empty() {
            json!({"mode": mode})
        } else {
            json!({"elements": ids, "mode": mode})
        },
    }
}
