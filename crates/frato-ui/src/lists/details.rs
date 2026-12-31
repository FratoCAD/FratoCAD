//! The groups of construction details: which there are and what is built with them, a small picture of
//! every detail of the one that is chosen, and the values of a detail.

use egui::{Align2, Painter, ScrollArea, Shape, StrokeKind, UiBuilder, epaint::PathStroke};
use frato_command::{DetailGroupView, DetailPicture, DetailView, ParamKind, PictureShape};

use frato_geom::DVec2;

use super::*;
use crate::walls::GroupMark;

const RULE: &str = "detail.rule";
const SAVE: &str = "detail.save";
const SAMPLE: &str = "detail.sample";
const DRAW: &str = "detail.draw";
const PART: &str = "detail.part";
/// The value of a detail that says how elements are screwed together, and the situations that have it.
const SCREW: &str = "screw";
/// The value of the foot of a wall that says which timber lies beside the bottom plate.
const BATTEN: &str = "foot_batten";
const BATTEN_ON: &str = "foot_batten_on";
/// The least width for the groups beside the details; below it they stand above them.
const BESIDE: f32 = 760.0;
const GROUPS: f32 = 416.0;
/// A picture, and the card around it with two lines of text below.
const PICTURE: f32 = 132.0;
const CARD: Vec2 = Vec2::new(PICTURE + 2.0 * space::S, PICTURE + 44.0);

/// Makes a request from a situation, the name of a detail if it is not the usual one, and a value by its
/// name.
type Rule<'a> = dyn Fn(&str, Option<&str>, &str, Value) -> Request + 'a;

#[derive(Debug, Default)]
pub(super) struct Details {
    grid: Grid,
    /// The id of the group that is shown.
    group: Option<String>,
    /// The place of the detail that is open in its group.
    detail: Option<usize>,
    /// It was opened just now, and its values may be out of sight.
    reveal: bool,
    /// The situation and the name of a detail that is being made. It opens as soon as it is there.
    awaited: Option<(&'static str, String)>,
    of_group: Fields,
    of_detail: Fields,
}

/// What stands around the values of a group.
#[derive(Clone, Copy)]
struct Around<'a> {
    snapshot: &'a Snapshot,
    theme: &'a Theme,
    language: Language,
}

impl Lists {
    pub(super) fn detail_list(
        &mut self,
        ui: &mut Ui,
        snapshot: &mut Snapshot,
        host: &dyn CommandHost,
        theme: &Theme,
        language: Language,
    ) -> Done {
        let own = &mut self.details;
        let usual = || snapshot.chosen_group().or(snapshot.groups.first());
        let shown = own.group.as_deref().and_then(|id| snapshot.group(id));
        let Some(id) = shown.or_else(usual).map(|group| group.id.clone()) else {
            return Done::default();
        };
        if own.group.as_ref() != Some(&id) {
            own.group = Some(id.clone());
            own.detail = None;
        }
        let pictures = snapshot.pictures(host, &id);
        let snapshot = &*snapshot;
        let around = Around {
            snapshot,
            theme,
            language,
        };
        let area = ui.available_rect_before_wrap();
        let (of_groups, of_details) = if area.width() >= BESIDE {
            area.split_left_right_at_x(area.left() + GROUPS)
        } else {
            let rows = f32::from(u8::try_from(snapshot.groups.len()).unwrap_or(u8::MAX));
            let height = (rows * size::ROW + 30.0).min(area.height() * 0.4);
            area.split_top_bottom_at_y(area.top() + height)
        };
        let part = |ui: &mut Ui, rect: Rect| {
            let mut part = ui.new_child(UiBuilder::new().max_rect(rect));
            part.set_clip_rect(rect.intersect(ui.clip_rect()));
            part
        };
        own.groups(&mut part(ui, of_groups), around);
        let line = Stroke::new(stroke::LINE, theme.line);
        if area.width() >= BESIDE {
            ui.painter()
                .vline(of_details.left(), of_details.y_range(), line);
        } else {
            ui.painter()
                .hline(of_details.x_range(), of_details.top(), line);
        }
        let mut requests = Vec::new();
        if let Some(group) = snapshot.group(&id) {
            let own = &mut self.details;
            let is_awaited = |detail: &DetailView| {
                let awaited = own.awaited.as_ref();
                awaited.is_some_and(|(situation, name)| {
                    *situation == detail.situation && name == detail.name.get(language)
                })
            };
            if let Some(at) = group.details.iter().position(is_awaited) {
                (own.detail, own.reveal, own.awaited) = (Some(at), true, None);
            }
            let missed = &mut self.missed;
            ScrollArea::vertical()
                .id_salt("details of the group")
                .auto_shrink([false, false])
                .show(&mut part(ui, of_details), |ui| {
                    let own = &mut self.details;
                    requests.extend(own.of_group(ui, group, around, missed));
                    own.cards(ui, group, &pictures, around);
                    requests.extend(own.of_detail(ui, group, around, missed));
                });
        }
        ui.advance_cursor_after_rect(area);
        Done {
            requests,
            ..Done::default()
        }
    }
}

impl Details {
    /// The groups there are.
    fn groups(&mut self, ui: &mut Ui, around: Around<'_>) {
        let Around {
            snapshot,
            theme,
            language,
        } = around;
        let groups = &snapshot.groups;
        let column = |key, label: Text, least, grow, right| Column {
            key,
            label: label.get(language),
            unit: "",
            least,
            grow,
            right,
        };
        let columns = [
            column("name", texts::NAME, 140.0, 1.0, false),
            column("state", texts::STATE, 58.0, 0.0, true),
            column("origin", texts::KEPT_WHERE, 104.0, 0.0, false),
            column("walls", texts::WALLS_BUILT, 58.0, 0.0, true),
            column("older", texts::OLDER_WALLS, 52.0, 0.0, true),
        ];
        let origin = |group: &DetailGroupView| {
            let origin = if group.is_shipped {
                "FratoCAD"
            } else if group.in_profile {
                texts::IN_ALL_DRAWINGS.get(language)
            } else {
                texts::IN_THIS_DRAWING.get(language)
            };
            origin.to_owned()
        };
        let grid = &mut self.grid;
        grid.header(ui, &columns, theme, language);
        grid.arrange(groups.len(), |a, b, key| {
            let (Some(a), Some(b)) = (groups.get(a), groups.get(b)) else {
                return Ordering::Equal;
            };
            match key {
                "name" => a.name.get(language).cmp(b.name.get(language)),
                "state" => a.state.cmp(&b.state),
                "origin" => origin(a).cmp(&origin(b)),
                "older" => a.older.len().cmp(&b.older.len()),
                _ => a.walls.len().cmp(&b.walls.len()),
            }
        });
        let group = |grid: &Grid, row: usize| groups.get(*grid.order.get(row)?);
        let shown = self.group.clone();
        let look = |grid: &Grid, row: usize| {
            let group = group(grid, row);
            RowLook {
                selected: group.is_some_and(|group| Some(&group.id) == shown.as_ref()),
                strong: group.is_some_and(|group| group.is_chosen),
                label: group.map_or_else(String::new, |group| group.name.get(language).to_owned()),
                hint: group
                    .map(|group| group.note.get(language).to_owned())
                    .filter(|note| !note.is_empty()),
                ..RowLook::default()
            }
        };
        let table = TableView {
            name: ListTab::Details.name(),
            label: texts::DETAIL_GROUPS.get(language),
            columns: &columns,
            footer: 0.0,
            theme,
            language,
        };
        let count = |cell: &CellPlace<'_>, walls: usize| {
            if walls > 0 {
                cell.text(&walls.to_string());
            }
        };
        let act = table.show(ui, grid, look, |grid, row, cell| {
            let Some(group) = group(grid, row) else {
                return;
            };
            match cell.column.key {
                "name" => {
                    let icon = if group.is_chosen {
                        Icon::ChooseDetails
                    } else {
                        Icon::Wall
                    };
                    icon_and_text(cell, icon, group.name.get(language));
                }
                "state" if group.is_shipped => {}
                "state" => cell.text(&group.state.to_string()),
                "origin" => cell.text(&origin(group)),
                "older" => count(cell, group.older.len()),
                _ => count(cell, group.walls.len()),
            }
        });
        if let Some(Act::Go { row, .. } | Act::Toggle(row) | Act::Open(row)) = act {
            grid.go(row, false);
            let id = group(grid, row).map(|group| group.id.clone());
            if id != self.group {
                self.group = id;
                (self.detail, self.awaited) = (None, None);
                ui.request_discard("another group of details is shown");
            }
        }
    }

    /// What can be done with the whole group, its name and its layers.
    fn of_group(
        &mut self,
        ui: &mut Ui,
        group: &DetailGroupView,
        around: Around<'_>,
        missed: &mut Option<Message>,
    ) -> Option<Request> {
        let Around {
            snapshot,
            theme,
            language,
        } = around;
        let name = group.name.get(language);
        let request = |id, more: &[(&str, Value)]| {
            let mut params = Map::new();
            params.insert("name".to_owned(), json!(name));
            let more = more.iter();
            params.extend(more.map(|(name, value)| ((*name).to_owned(), value.clone())));
            Request {
                id,
                params: Value::Object(params),
            }
        };
        let build = |elements: Vec<u64>| Request {
            id: "wall.edit",
            params: json!({"elements": elements, "details": name}),
        };
        let mut wanted = None;
        bar(ui, |ui| {
            let mut button = |ui: &mut Ui, label: &str, request: &dyn Fn() -> Request| {
                if widgets::text_button(ui, theme, label, None, false).clicked() {
                    wanted = Some(request());
                }
            };
            let older = snapshot.walls.iter();
            let older = older.filter(|wall| {
                let number = u32::try_from(wall.id);
                number.is_ok_and(|number| group.older.contains(&number))
            });
            let older: Vec<u64> = older.flat_map(|wall| wall.elements()).copied().collect();
            if !older.is_empty() {
                let label = texts::renew_walls(group.older.len(), language);
                button(ui, &label, &|| build(older.clone()));
            }
            // One can be named, also if it has no timbers.
            let roofs = match group.older_roofs.as_slice() {
                [] => None,
                [only] => Some(json!({"roof": only, "details": name})),
                several => {
                    let all = snapshot.roofs.iter();
                    let older = all.filter(|roof| {
                        let number = u32::try_from(roof.number);
                        number.is_ok_and(|number| several.contains(&number))
                    });
                    let older: Vec<u64> = older.flat_map(|roof| &roof.elements).copied().collect();
                    Some(json!({"elements": older, "details": name}))
                }
            };
            if let Some(params) = roofs {
                let label = texts::renew_roofs(group.older_roofs.len(), language);
                button(ui, &label, &|| Request {
                    id: "roof.edit",
                    params: params.clone(),
                });
            }
            let is_selected = |id: &u64| snapshot.selection.binary_search(id).is_ok();
            let selected = snapshot.walls.iter();
            let selected = selected.filter(|wall| wall.elements().iter().any(is_selected));
            let selected = selected.filter(|wall| {
                let own = wall.group.as_ref();
                let is_same = |own: &GroupMark| {
                    own.id == group.id && own.state == group.state && !own.is_changed()
                };
                !own.is_some_and(is_same)
            });
            let selected: Vec<u64> = selected.flat_map(|wall| wall.elements()).copied().collect();
            if !selected.is_empty() {
                let label = texts::FOR_SELECTED_WALLS.get(language);
                button(ui, label, &|| build(selected.clone()));
            }
            if group.in_drawing && !group.in_profile && !group.is_shipped {
                let label = texts::KEEP_GROUP.get(language);
                button(ui, label, &|| request(SAVE, &[]));
            }
            button(ui, texts::GROUP_TO_FILE.get(language), &|| Request {
                id: "file.export_details",
                params: json!({"names": name}),
            });
            if !group.is_shipped
                && let Some(delete) = snapshot.spec("detail.delete")
            {
                button(ui, delete.label.get(language), &|| request(delete.id, &[]));
            }
            let label = texts::FOR_NEW_WALLS.get(language);
            let is_chosen = Some(group.is_chosen);
            if widgets::checkbox(ui, theme, label, is_chosen, true).clicked() {
                let name = if group.is_chosen { "none" } else { name };
                wanted = Some(Request {
                    id: "detail.choose",
                    params: json!({"name": name}),
                });
            }
        });
        let said = |text: &Message| text.get(language).to_owned();
        // The layers of a wall are a long text, so each of the two has a line of its own.
        let layers = |key, label: Text, layers: &Option<Message>| {
            let room = room_behind(ui, label.get(language));
            let layers = layers.as_ref().map(said).unwrap_or_default();
            fields::text(key, label, room.max(300.0), &layers)
        };
        let fields = [
            fields::text("new_name", texts::NAME, 170.0, name),
            fields::text("note", texts::COMMENT, 260.0, &said(&group.note)),
            layers("layers", texts::OUTER_WALLS, &group.layers),
            layers("inner_layers", texts::INNER_WALLS, &group.inner_layers),
        ];
        let owner = (texts::DETAIL_GROUP.get(language), &group.id);
        let of_group = &mut self.of_group;
        let left = bar(ui, |ui| of_group.show(ui, owner, &fields, theme, language));
        let changed = left.and_then(|(key, text)| {
            let value = of_group.read((SAVE, key), &text, (snapshot, language), missed)?;
            Some(request(SAVE, &[(key, value)]))
        });
        wanted.or(changed)
    }

    /// A card for every detail. A click opens its values below.
    fn cards(
        &mut self,
        ui: &mut Ui,
        group: &DetailGroupView,
        pictures: &[DetailPicture],
        around: Around<'_>,
    ) {
        let (detail, reveal) = (&mut self.detail, &mut self.reveal);
        let awaited = &mut self.awaited;
        bar(ui, |ui| {
            for (at, own) in group.details.iter().enumerate() {
                let is_open = *detail == Some(at);
                if card(ui, own, pictures.get(at), is_open, around).clicked() {
                    *detail = (!is_open).then_some(at);
                    *reveal = !is_open;
                    *awaited = None;
                }
            }
        });
    }

    /// The values of the detail that is open, and what can be done with it.
    fn of_detail(
        &mut self,
        ui: &mut Ui,
        group: &DetailGroupView,
        around: Around<'_>,
        missed: &mut Option<Message>,
    ) -> Option<Request> {
        let Around {
            snapshot,
            theme,
            language,
        } = around;
        let rule = snapshot.spec(RULE)?;
        let name = group.name.get(language);
        let request = |situation: &str, detail: Option<&str>, key: &str, value: Value| Request {
            id: RULE,
            params: {
                let mut params = Map::new();
                params.insert("name".to_owned(), json!(name));
                params.insert("situation".to_owned(), json!(situation));
                params.extend(detail.map(|detail| ("detail".to_owned(), json!(detail))));
                params.insert(key.to_owned(), value);
                Value::Object(params)
            },
        };
        let Some(detail) = self.detail.and_then(|at| group.details.get(at)) else {
            return self.more_situations(ui, group, rule, around, &request);
        };
        let (fields, awaited) = (&mut self.of_detail, &mut self.awaited);
        // The usual one needs no name, and what the program ships has one in every language.
        let own = (!detail.is_usual).then(|| detail.name.get(language));
        let change = |key: &str, value: Value| request(detail.situation, own, key, value);
        let top = ui.cursor().top();
        let changed = bar(ui, |ui| {
            let mut wanted = None;
            let values = rule.params.iter();
            let values = values.filter_map(|param| Some((param, detail.params.get(param.name)?)));
            for (param, value) in values.clone() {
                let ParamKind::Choice(choices) = param.kind else {
                    continue;
                };
                let label = texts::short_label(param, language);
                let of = |choice: &frato_command::Choice| choice.label.get(language);
                let shown = choices.iter().find(|choice| *value == choice.key);
                let shown = shown.map_or("", of);
                let names = choices.iter().map(of);
                let chosen = choose_labelled(ui, (param.name, label), shown, names, theme);
                let choice = chosen.and_then(|at| choices.get(at));
                wanted = choice
                    .map(|choice| change(param.name, json!(choice.key)))
                    .or(wanted);
            }
            let mut present: Vec<fields::Field> = values
                .clone()
                .filter(|(param, _)| !matches!(param.kind, ParamKind::Choice(_)))
                .filter_map(|(param, value)| fields::of_param(param, value, language))
                .collect();
            present.push(fields::text("detail", texts::ANOTHER_DETAIL, 150.0, ""));
            let title = detail.title.get(language);
            let place = format!("{} {} {}", group.id, detail.situation, detail.name.en);
            let left = fields.show(ui, (title, place), &present, theme, language);
            let changed = left.and_then(|(key, text)| {
                let value = fields.read((RULE, key), &text, (snapshot, language), missed)?;
                if key == "detail" {
                    // With a name alone it begins as a copy of the usual one.
                    *awaited = Some((detail.situation, text.clone()));
                    return Some(request(detail.situation, None, key, value));
                }
                Some(change(key, value))
            });
            wanted = changed.or(wanted);
            for (param, value) in values {
                if let (ParamKind::Flag, Some(state)) = (param.kind, value.as_bool()) {
                    let label = texts::short_label(param, language);
                    if widgets::checkbox(ui, theme, label, Some(state), true).clicked() {
                        wanted = Some(change(param.name, json!(!state)));
                    }
                }
            }
            if walls::SCREWED
                .iter()
                .any(|(key, _)| *key == detail.situation)
            {
                let is_on = detail.params.get(SCREW).is_some();
                let label = texts::SCREW_TOGETHER.get(language);
                let tick = widgets::checkbox(ui, theme, label, Some(is_on), true);
                let why = texts::SCREW_TOGETHER_WHY.get(language);
                if tick.on_hover_text(why).clicked() {
                    let screw = if is_on { "none" } else { "usual" };
                    wanted = Some(change(SCREW, json!(screw)));
                }
            }
            if detail.situation == "foot" {
                let is_on = detail.params.get(BATTEN).is_some();
                let label = texts::FIXING_BATTEN.get(language);
                let tick = widgets::checkbox(ui, theme, label, Some(is_on), true);
                let why = texts::FIXING_BATTEN_WHY.get(language);
                if tick.on_hover_text(why).clicked() {
                    let mut again = change(BATTEN, json!(if is_on { "none" } else { "60x60" }));
                    if !is_on {
                        // As the groups that come with the program have it.
                        if let Some(own) = again.params.as_object_mut() {
                            own.insert(BATTEN_ON.to_owned(), json!("floor"));
                        }
                    }
                    wanted = Some(again);
                }
            }
            if !detail.is_usual {
                let label = texts::MAKE_USUAL.get(language);
                if widgets::text_button(ui, theme, label, None, false).clicked() {
                    wanted = Some(change("usual", json!(true)));
                }
            }
            for id in [SAMPLE, DRAW] {
                let spec = snapshot.spec(id);
                let Some(spec) = spec.filter(|spec| can_be_drawn(spec, detail.situation)) else {
                    continue;
                };
                let label = spec.label.get(language);
                if !widgets::text_button(ui, theme, label, None, false).clicked() {
                    continue;
                }
                let mut params = Map::new();
                params.insert("name".to_owned(), json!(name));
                params.insert("situation".to_owned(), json!(detail.situation));
                let is_drawn = !detail.parts.is_empty();
                if id == SAMPLE {
                    params.extend(own.map(|own| ("detail".to_owned(), json!(own))));
                } else {
                    // What is made by rules stays, and what is drawn is a detail beside it.
                    let drawn = if is_drawn {
                        detail.name.get(language)
                    } else {
                        texts::DRAWN.get(language)
                    };
                    params.insert("detail".to_owned(), json!(drawn));
                    *awaited = Some((detail.situation, drawn.to_owned()));
                    if !snapshot.selection.is_empty() {
                        params.insert("elements".to_owned(), json!(snapshot.selection));
                    }
                }
                let params = Value::Object(params);
                wanted = Some(Request {
                    id: spec.id,
                    params,
                });
            }
            let label = texts::REMOVE_DETAIL.get(language);
            if widgets::text_button(ui, theme, label, None, false).clicked() {
                wanted = Some(change("remove", json!(true)));
            }
            wanted
        });
        if std::mem::take(&mut self.reveal) {
            let values = Rect::from_x_y_ranges(ui.max_rect().x_range(), top..=ui.cursor().top());
            ui.scroll_to_rect(values, Some(egui::Align::Max));
        }
        let of_parts = snapshot
            .spec(PART)
            .and_then(|spec| parts(ui, spec, (name, own), detail, around));
        changed.or(of_parts)
    }

    /// Situations for which the group has no detail yet.
    fn more_situations(
        &mut self,
        ui: &mut Ui,
        group: &DetailGroupView,
        rule: &frato_command::CommandSpec,
        around: Around<'_>,
        request: &Rule<'_>,
    ) -> Option<Request> {
        let language = around.language;
        let mut params = rule.params.iter();
        let situations = params.find_map(|param| match param.kind {
            ParamKind::Choice(choices) if param.name == "situation" => Some(choices),
            _ => None,
        })?;
        let is_there = |key: &str| group.details.iter().any(|detail| detail.situation == key);
        let missing = situations.iter().filter(|choice| !is_there(choice.key));
        let missing: Vec<_> = missing.collect();
        if missing.is_empty() {
            return None;
        }
        bar(ui, |ui| {
            let label = texts::MORE_PLACES.get(language);
            ui.label(egui::RichText::new(label).color(around.theme.ink_quiet));
            let names = missing.iter().map(|choice| choice.label.get(language));
            let chosen = choose(ui, "more situations", label, "", names, 170.0)?;
            let choice = missing.get(chosen)?;
            Some(request(choice.key, None, "usual", json!(true)))
        })
    }
}

/// Whether this command is for the situation: not all of them can be drawn.
fn can_be_drawn(spec: &frato_command::CommandSpec, situation: &str) -> bool {
    let mut params = spec.params.iter();
    params.any(|param| match param.kind {
        ParamKind::Choice(choices) if param.name == "situation" => {
            choices.iter().any(|choice| choice.key == situation)
        }
        _ => false,
    })
}

/// The parts of a drawn detail: a sentence that says how each is held, and what says it otherwise. A
/// detail that is not the usual one has its name.
fn parts(
    ui: &mut Ui,
    spec: &frato_command::CommandSpec,
    (group, own): (&str, Option<&str>),
    detail: &DetailView,
    around: Around<'_>,
) -> Option<Request> {
    let Around {
        theme, language, ..
    } = around;
    let mut wanted = None;
    for part in &detail.parts {
        let request = |key: &str, value: Value| Request {
            id: spec.id,
            params: {
                let mut params = Map::new();
                params.insert("name".to_owned(), json!(group));
                params.insert("situation".to_owned(), json!(detail.situation));
                params.extend(own.map(|own| ("detail".to_owned(), json!(own))));
                params.insert("part".to_owned(), json!(part.part));
                params.insert(key.to_owned(), value);
                Value::Object(params)
            },
        };
        bar(ui, |ui| {
            ui.label(egui::RichText::new(part.held.get(language)).color(theme.ink));
            ui.end_row();
            for (key, way) in ["along", "up", "across"].into_iter().zip(part.ways) {
                let param = spec.params.iter().find(|param| param.name == key);
                let Some((param, ParamKind::Choice(choices))) = param.map(|own| (own, own.kind))
                else {
                    continue;
                };
                // Only an opening has a middle.
                let is_opening = matches!(detail.situation, "window" | "door");
                let has_middle = key == "along" && is_opening;
                let choices = choices.iter();
                let choices = choices.filter(|choice| has_middle || choice.key != "middle");
                let choices: Vec<_> = choices.collect();
                let shown = choices.iter().find(|choice| choice.key == way);
                let shown = shown.map_or("", |choice| choice.label.get(language));
                let label = texts::short_label(param, language);
                let called = format!("{label} ({})", part.part);
                let id = format!("{key} {}", part.part);
                let names = choices.iter().map(|choice| choice.label.get(language));
                let width = 190.0;
                let room = width + 2.0 * ui.spacing().button_padding.x;
                let chosen = with_label(ui, label, room, theme, |ui| {
                    choose(ui, &id, &called, shown, names, width)
                });
                if let Some(choice) = chosen.and_then(|at| choices.get(at)) {
                    wanted = Some(request(key, json!(choice.key)));
                }
            }
            let label = texts::REMOVE_PART.get(language);
            if widgets::text_button(ui, theme, label, None, false).clicked() {
                wanted = Some(request("remove", json!(true)));
            }
        });
    }
    wanted
}

/// A detail as a picture with its name.
fn card(
    ui: &mut Ui,
    detail: &DetailView,
    picture: Option<&DetailPicture>,
    is_open: bool,
    around: Around<'_>,
) -> egui::Response {
    let Around {
        theme, language, ..
    } = around;
    if CARD.x > ui.available_size_before_wrap().x {
        ui.end_row();
    }
    let (rect, response) = ui.allocate_exact_size(CARD, Sense::click());
    let painter = ui.painter_at(rect);
    let ground = if is_open {
        theme.selection
    } else if response.hovered() {
        theme.raised
    } else {
        theme.panel
    };
    painter.rect_filled(rect, size::CORNER, ground);
    let (width, color) = if response.has_focus() {
        (stroke::FOCUS, theme.rule_ink)
    } else if is_open {
        (stroke::FOCUS, theme.selection_mark)
    } else {
        (stroke::LINE, theme.line)
    };
    let edge = Stroke::new(width, color);
    painter.rect_stroke(rect, size::CORNER, edge, StrokeKind::Inside);
    let place = Rect::from_min_size(rect.min + Vec2::splat(space::S), Vec2::splat(PICTURE));
    painter.rect_filled(place, 0, theme.field);
    match picture.filter(|picture| !picture.shapes.is_empty()) {
        Some(picture) => draw(&painter, place, picture, theme),
        None => {
            let words = texts::NO_PICTURE.get(language).to_owned();
            let ink = theme.ink_quiet;
            let words = painter.layout(words, theme::small(), ink, PICTURE - 2.0 * space::M);
            let corner = Align2::CENTER_CENTER.align_size_within_rect(words.size(), place);
            painter.galley(corner.min, words, ink);
        }
    }
    let title = detail.title.get(language);
    let name = detail.name.get(language);
    let line = Rect::from_min_max(
        pos2(rect.left() + space::M, place.bottom() + space::HAIR),
        pos2(rect.right() - space::S, place.bottom() + 20.0),
    );
    let left = Align2::LEFT_CENTER;
    let strong = theme::strong(theme::text::BODY);
    widgets::text_in(&painter, line, left, title, strong, theme.ink);
    let is_plain = detail.is_usual && title == name;
    if !is_plain {
        let below = line.translate(vec2(0.0, 17.0));
        widgets::text_in(&painter, below, left, name, theme::small(), theme.ink_quiet);
    }
    response.widget_info(|| {
        let name = if is_plain {
            title.to_owned()
        } else {
            format!("{title}: {name}")
        };
        WidgetInfo::selected(Role::Button, true, is_open, name)
    });
    response.on_hover_cursor(CursorIcon::PointingHand)
}

/// As a carpenter draws it: a cut timber has a cross, a sheet is filled, what lies behind has only a
/// thin line.
fn draw(painter: &Painter, place: Rect, picture: &DetailPicture, theme: &Theme) {
    let [low, high] = [picture.low, picture.high].map(|[x, y]| DVec2::new(x, y));
    let size = high - low;
    let scale = f64::from(place.width()) / size.max_element().max(1.0);
    let middle = (low + high) / 2.0;
    let at = |point: &[f64; 2]| {
        let from = (DVec2::from(*point) - middle) * scale;
        // Pictures are a few points wide.
        #[expect(clippy::cast_possible_truncation)]
        let from = vec2(from.x as f32, -from.y as f32);
        place.center() + from
    };
    let painter = painter.with_clip_rect(place);
    for shape in &picture.shapes {
        let PictureShape {
            outline,
            is_cut,
            is_timber,
        } = shape;
        let corners: Vec<egui::Pos2> = outline.iter().map(at).collect();
        let (fill, edge) = match (is_timber, is_cut) {
            (true, true) => (theme.raised, theme.ink),
            (true, false) => (theme.field, theme.ink_quiet),
            (false, _) => (theme.outline.gamma_multiply(0.6), theme.outline),
        };
        let edge = Stroke::new(stroke::LINE, edge);
        if *is_timber
            && *is_cut
            && let [a, b, c, d] = corners.as_slice()
        {
            let (a, b, c, d) = (*a, *b, *c, *d);
            let ground = PathStroke::from(edge);
            painter.add(Shape::convex_polygon(corners, fill, ground));
            let thin = Stroke::new(0.7, theme.ink_quiet);
            painter.line_segment([a, c], thin);
            painter.line_segment([b, d], thin);
        } else {
            painter.add(Shape::convex_polygon(corners, fill, PathStroke::from(edge)));
        }
    }
}
