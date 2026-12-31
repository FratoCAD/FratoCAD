//! The lists of the parts by layout, for one group or all, and the cutting plan.

use frato_command::ParamKind;

use super::*;

pub(crate) const CUTTING: &str = "list.cutting";
pub(crate) const BOARDS: &str = "list.boards";
pub(crate) const INSULATION: &str = "list.insulation";
/// The notes above a list are not higher than this.
const NOTES: f32 = 72.0;
/// The least width of the rows beside the settings of a list.
const LEAST_ROWS: f32 = 370.0;
/// The width of the fields and notes beside the rows of the plans for bars and boards: at the usual height of the lists
/// there is no room for them above the rows.
const BESIDE: [f32; 2] = [250.0, 320.0];
/// In a lower place than this the rows go first: what narrows a list down waits behind a button.
const LOW: f32 = 300.0;
/// In a low place that is narrower than this the plans wait there as well, or the buttons take two lines.
const NARROW: f32 = 900.0;
/// The least width of the notes behind the buttons.
const LEAST_NOTES: f32 = 60.0;

/// What was typed for one of the plans.
enum Typed {
    Cutting(CuttingChoice),
    Insulation(InsulationChoice),
}

/// The same, or why it cannot be read.
type Bars = Result<Typed, Message>;

impl Lists {
    pub(super) fn part_lists(
        &mut self,
        ui: &mut Ui,
        snapshot: &mut Snapshot,
        host: &dyn CommandHost,
        desk: &mut Desk<'_>,
        theme: &Theme,
        language: Language,
    ) -> Done {
        let known = |id: &String| snapshot.lists.iter().any(|list| list.id == *id);
        // One of one's own that is not here is asked for all the same: the session says what it gives instead.
        if !known(&desk.choice.layout)
            && layouts::own_name(&desk.choice.layout).is_none()
            && let Some(first) = snapshot.lists.first()
        {
            desk.choice.layout.clone_from(&first.id);
        }
        let mut done = Done::default();
        let is_low = ui.available_height() < LOW;
        let (request, begins, line) = self.part_bar(ui, is_low, (snapshot, desk), theme, language);
        done.requests.extend(request);
        done.begins = begins;
        let mut left = ui.available_rect_before_wrap();
        let [least, most] = BESIDE;
        // At the usual width all columns of the bars have room then, also with "not placed" in one, and no line to move
        // them takes a row.
        let width = (left.width() * 0.25).clamp(least, most);
        let is_beside = self.cutting.is_some() && left.width() - width >= LEAST_ROWS;
        let mut side = None;
        if is_beside {
            let area;
            (area, left) = left.split_left_right_at_x(left.left() + width);
            let line = Stroke::new(stroke::LINE, theme.line);
            ui.painter().vline(left.left(), left.y_range(), line);
            let mut part = ui.new_child(egui::UiBuilder::new().max_rect(area));
            part.set_clip_rect(area.intersect(ui.clip_rect()));
            side = Some(part);
        }
        let place = side.as_mut().unwrap_or(&mut *ui);
        let mut pending = desk.choice.clone();
        let (request, bars) = self.plan_bar(
            place,
            (snapshot, desk.usual_stock),
            &mut pending,
            theme,
            language,
        );
        let whole = ui.available_rect_before_wrap();
        if !is_beside {
            left = whole;
        }
        if self.layouts.is_open {
            // In a narrow place they stand above the rows.
            let is_wide = left.width() >= layouts::WIDTH + LEAST_ROWS;
            let area;
            (area, left) = if is_wide {
                left.split_left_right_at_x(left.left() + layouts::WIDTH)
            } else {
                left.split_top_bottom_at_fraction(0.6)
            };
            let mut part = ui.new_child(egui::UiBuilder::new().max_rect(area));
            part.set_clip_rect(area.intersect(ui.clip_rect()));
            let (own, missed) = (&mut self.layouts, &mut self.missed);
            let layout = &mut desk.choice.layout;
            let asked = own.show(&mut part, layout, snapshot, theme, language, missed);
            done.requests.extend(asked);
            let line = Stroke::new(stroke::LINE, theme.line);
            if is_wide {
                ui.painter().vline(left.left(), left.y_range(), line);
            } else {
                ui.painter().hline(left.x_range(), left.top(), line);
            }
        }
        let mut rest = ui.new_child(egui::UiBuilder::new().max_rect(left));
        rest.set_clip_rect(left.intersect(ui.clip_rect()));
        // A list with a new name is there when its command has run.
        if !done.requests.is_empty() {
            ui.advance_cursor_after_rect(whole);
            return done;
        }
        let is_of_drawing = bars.is_some() || is_of_the_drawing(&desk.choice.layout);
        let view = snapshot.list_view().map(str::to_owned);
        let only = PartFilter {
            group: self.group.as_deref(),
            storey: self.storey.as_deref(),
            view: view.as_deref().filter(|_| is_of_drawing),
            among: if self.only_visible && is_of_drawing {
                Among::Visible
            } else {
                Among::All
            },
            by_element: self.by_element && has_elements(&desk.choice.layout),
            by_assembly: self.by_assembly
                && has_elements(&desk.choice.layout)
                && !snapshot.assemblies.is_empty(),
        };
        let planned = bars.is_some();
        let list = match bars {
            None => snapshot.list(host, &desk.choice.layout, only),
            Some(Ok(Typed::Cutting(bars))) => match host.check_cutting(&bars).into_iter().next() {
                Some((_, reason)) => Rc::new(Err(reason)),
                None => snapshot.cutting(host, &bars, only),
            },
            Some(Ok(Typed::Insulation(choice))) => snapshot.insulation(host, &choice, only),
            Some(Err(reason)) => {
                widgets::empty_state(&mut rest, reason.get(language), theme);
                ui.advance_cursor_after_rect(whole);
                return done;
            }
        };
        if !self
            .shown
            .as_ref()
            .is_some_and(|shown| Rc::ptr_eq(shown, &list))
        {
            self.parts.order.clear();
            self.bars.order.clear();
            self.shown = Some(Rc::clone(&list));
        }
        match &*list {
            Ok(list) => {
                if planned {
                    pending.layout.clone_from(&desk.choice.layout);
                    *desk.choice = pending;
                }
                done.requests.extend(request);
                match (&mut side, line) {
                    (Some(side), _) => notes_beside(side, list, theme, language),
                    (None, Some(line)) => notes_in(ui, line, &list.notes, theme, language),
                    (None, None) => notes_above(&mut rest, &list.notes, theme, language),
                }
                let sums = !is_beside;
                let rows = self.part_rows(&mut rest, list, sums, (snapshot, theme, language));
                done.requests.extend(rows.requests);
                done.look_at = rows.look_at;
            }
            Err(reason) => {
                if request.is_some() {
                    self.missed = Some(reason.clone());
                }
                widgets::empty_state(&mut rest, reason.get(language), theme);
            }
        }
        ui.advance_cursor_after_rect(whole);
        done
    }

    /// Which list, which group and storey, and what to do with it. In a low place all that narrows a list down waits
    /// behind a button, and the place that is left on the line is for the notes.
    fn part_bar(
        &mut self,
        ui: &mut Ui,
        is_low: bool,
        (snapshot, desk): (&mut Snapshot, &mut Desk<'_>),
        theme: &Theme,
        language: Language,
    ) -> (Option<Request>, Option<&'static str>, Option<egui::Rect>) {
        let is_open = &mut self.filters_open;
        let is_shown = *is_open || !is_low;
        let is_narrow = is_low && ui.available_width() < NARROW;
        let has_plans = *is_open || !is_narrow;
        // As wide open as closed, so that the button behind it stays under the pointer.
        let list_width = if is_narrow { 150.0 } else { 200.0 };
        let mut line = None;
        let choice = &mut *desk.choice;
        let mut request = None;
        let mut begins = None;
        let mut chosen_view = snapshot.list_view().map(str::to_owned);
        let (group, storey, view) = (&mut self.group, &mut self.storey, &mut chosen_view);
        let (by_element, by_assembly) = (&mut self.by_element, &mut self.by_assembly);
        let (each, only_visible) = (&mut self.each, &mut self.only_visible);
        let cutting = &mut self.cutting;
        let layouts = &mut self.layouts.is_open;
        bar(ui, |ui| {
            let mut lists = snapshot.lists.iter();
            let here = lists.find(|list| list.id == choice.layout);
            let own = layouts::own_name(&choice.layout).unwrap_or_default();
            let here = here.map_or(own, |list| list.title.get(language));
            let names = snapshot.lists.iter().map(|list| list.title.get(language));
            let label = texts::PART_LISTS.get(language);
            if let Some(index) = choose(ui, "layout", label, here, names, list_width)
                && let Some(list) = snapshot.lists.get(index)
            {
                choice.layout.clone_from(&list.id);
            }
            let has_view = is_of_the_drawing(&choice.layout);
            let is_of_drawing = has_view || cutting.is_some();
            let is_choice = cutting.is_none() && has_elements(&choice.layout);
            let has_assemblies = is_choice && !snapshot.assemblies.is_empty();
            // Only the written list has several tables.
            let is_split = has_view && cutting.is_none();
            let mut wants_list = false;
            if is_low {
                // What is written and the button that opens the rest stand first, so that they never leave the line.
                let export = texts::EXPORT_LIST.get(language);
                wants_list = widgets::text_button(ui, theme, export, None, false).clicked();
                let names = snapshot.views.iter().map(|view| view.name.clone());
                forget_gone(&snapshot.storeys, storey);
                forget_gone(&groups(snapshot), group);
                forget_gone(&names.collect::<Vec<_>>(), view);
                let kinds = tables_each(snapshot, [&*storey, &*group, &*view], is_split);
                let tables = kinds.iter().find(|(key, _)| Some(*key) == *each);
                let of_plans = !has_plans;
                let ticks = [
                    (is_of_drawing && *only_visible, texts::ONLY_VISIBLE),
                    (is_choice && *by_element, texts::BY_ELEMENT),
                    (has_assemblies && *by_assembly, texts::BY_ASSEMBLY),
                ];
                let plans = [
                    (*layouts, texts::OWN_LIST),
                    (
                        of_plans && *cutting == Some(Plan::Bars),
                        texts::CUTTING_PLAN,
                    ),
                    (
                        of_plans && *cutting == Some(Plan::Boards),
                        texts::BOARD_PLAN,
                    ),
                    (
                        of_plans && *cutting == Some(Plan::Insulation),
                        texts::INSULATION_LIST,
                    ),
                ];
                let on = |(is_on, label): (bool, Text)| is_on.then(|| label.get(language));
                let mut chosen: Vec<&str> = Vec::new();
                chosen.extend(storey.as_deref());
                chosen.extend(group.as_deref());
                chosen.extend(view.as_deref().filter(|_| is_of_drawing));
                chosen.extend(ticks.into_iter().filter_map(on));
                chosen.extend(tables.map(|(_, label)| label.get(language)));
                chosen.extend(plans.into_iter().filter_map(on));
                // Open, the filters themselves say what is on, and the button keeps its size.
                chosen.retain(|_| !*is_open);
                let label = filters(has_plans && !*is_open, &chosen, language);
                let button = widgets::text_button(ui, theme, &label, None, false);
                if (button.on_hover_text(texts::FILTERS_WHY.get(language))).clicked() {
                    *is_open = !*is_open;
                }
            }
            let titles = [texts::STOREY, texts::ALL_STOREYS].map(|text| text.get(language));
            choose_only(ui, "storey", titles, &snapshot.storeys, storey, is_shown);
            let titles = [texts::GROUP, texts::ALL_GROUPS].map(|text| text.get(language));
            choose_only(ui, "group", titles, &groups(snapshot), group, is_shown);
            if is_of_drawing {
                let titles = [texts::LIST_VIEW, texts::ALL_VIEWS].map(|text| text.get(language));
                let views = snapshot.views.iter().map(|view| view.name.clone());
                choose_only(
                    ui,
                    "view",
                    titles,
                    &views.collect::<Vec<_>>(),
                    view,
                    is_shown,
                );
            }
            // The tick stays while it is on, also if nothing is hidden any more.
            let is_hiding = snapshot.elements.iter().any(|element| !element.visible);
            let ticks = [
                (
                    is_of_drawing && (is_hiding || *only_visible),
                    texts::ONLY_VISIBLE,
                    texts::ONLY_VISIBLE_WHY,
                    &mut *only_visible,
                ),
                (
                    is_choice,
                    texts::BY_ELEMENT,
                    texts::BY_ELEMENT_WHY,
                    &mut *by_element,
                ),
                (
                    has_assemblies,
                    texts::BY_ASSEMBLY,
                    texts::BY_ASSEMBLY_WHY,
                    &mut *by_assembly,
                ),
            ];
            for (is_there, label, why, is_on) in ticks {
                if !is_there || !is_shown {
                    continue;
                }
                let tick = widgets::checkbox(ui, theme, label.get(language), Some(*is_on), true);
                if tick.on_hover_text(why.get(language)).clicked() {
                    *is_on = !*is_on;
                }
            }
            // What is narrowed down to one of a kind has none for each.
            let kinds = tables_each(snapshot, [&*storey, &*group, &*view], is_split);
            *each = each.filter(|each| kinds.iter().any(|(key, _)| key == each));
            if !kinds.is_empty() {
                let labels = || kinds.iter().map(|(_, label)| label.get(language));
                let shown = kinds.iter().find(|(key, _)| Some(*key) == *each);
                let all = texts::ONE_TABLE.get(language);
                let shown = shown.map_or(all, |(_, label)| label.get(language));
                let entries = std::iter::once(all).chain(labels());
                let label = texts::EACH_TABLE.get(language);
                if is_shown && let Some(index) = choose(ui, "each", label, shown, entries, 130.0) {
                    let chosen = index.checked_sub(1).and_then(|index| kinds.get(index));
                    *each = chosen.map(|(key, _)| *key);
                }
            }
            let export = texts::EXPORT_LIST.get(language);
            if !is_low {
                wants_list = widgets::text_button(ui, theme, export, None, false).clicked();
            }
            for id in of_loads(&choice.layout) {
                let Some(spec) = snapshot.spec(id) else {
                    continue;
                };
                let label = format!("{} …", spec.label.get(language));
                let button = widgets::text_button(ui, theme, &label, None, false);
                if button.on_hover_text(spec.help.get(language)).clicked() {
                    begins = Some(spec.id);
                }
            }
            if snapshot.spec("list.layout").is_some() && is_shown {
                let label = texts::OWN_LIST.get(language);
                if widgets::checkbox(ui, theme, label, Some(*layouts), true).clicked() {
                    *layouts = !*layouts;
                    // Both want the place of the rows.
                    *cutting = cutting.filter(|_| !*layouts);
                }
            }
            let plans = [
                (Plan::Bars, CUTTING, texts::CUTTING_PLAN, None),
                (
                    Plan::Boards,
                    BOARDS,
                    texts::BOARD_PLAN,
                    Some(texts::BOARD_PLAN_WHY),
                ),
                (
                    Plan::Insulation,
                    INSULATION,
                    texts::INSULATION_LIST,
                    Some(texts::INSULATION_LIST_WHY),
                ),
            ];
            for (plan, id, label, why) in plans {
                if snapshot.spec(id).is_none() || !has_plans {
                    continue;
                }
                let is_on = *cutting == Some(plan);
                let label = label.get(language);
                let mut tick = widgets::checkbox(ui, theme, label, Some(is_on), true);
                if let Some(why) = why {
                    tick = tick.on_hover_text(why.get(language));
                }
                if tick.clicked() {
                    *cutting = (!is_on).then_some(plan);
                    *layouts &= is_on;
                }
            }
            if wants_list {
                let mut params = Map::new();
                params.extend([layouts::named(&choice.layout)]);
                params.extend(only_these(
                    group,
                    storey,
                    view.as_deref().filter(|_| has_view),
                    has_view && *only_visible,
                ));
                if is_choice && *by_element {
                    params.insert("by_element".to_owned(), json!(true));
                }
                if has_assemblies && *by_assembly {
                    params.insert("by_assembly".to_owned(), json!(true));
                }
                if let Some(each) = each {
                    params.insert("each".to_owned(), json!(each));
                }
                request = Some(Request {
                    id: "list.export",
                    params: Value::Object(params),
                });
            }
            if !is_low {
                return;
            }
            let width = ui.available_size_before_wrap().x;
            if width >= LEAST_NOTES {
                let place = ui.allocate_exact_size(vec2(width, size::BUTTON), egui::Sense::hover());
                line = Some(place.0);
            }
        });
        snapshot.choose_list_view(chosen_view.as_deref());
        (request, begins, line)
    }

    /// The settings of the plan for bars or boards, and the button that writes it.
    fn plan_bar(
        &mut self,
        ui: &mut Ui,
        (snapshot, usual_stock): (&Snapshot, Option<&str>),
        choice: &mut ListChoice,
        theme: &Theme,
        language: Language,
    ) -> (Option<Request>, Option<Bars>) {
        if self.cutting == Some(Plan::Insulation) {
            return self.insulation_bar(ui, snapshot, choice, theme, language);
        }
        let (group, storey, view) = (&self.group, &self.storey, snapshot.list_view());
        let cutting = &self.cutting;
        let mut request = None;
        let mut missed = None;
        let mut bars = None;
        let of_boards = *cutting == Some(Plan::Boards);
        let command = if of_boards { BOARDS } else { CUTTING };
        if cutting.is_some()
            && let Some(spec) = snapshot.spec(command)
        {
            // A material row of one's own goes before the setting, and the setting before what ships.
            let usual_stock = match usual_stock {
                _ if of_boards => format!("{} 2500x1250", texts::USUAL_STOCK.get(language)),
                Some(setting) => format!("{} {setting}", texts::OWN_STOCK.get(language)),
                None => format!("{} 13000", texts::USUAL_STOCK.get(language)),
            };
            let param = |name: &str| spec.params.iter().find(|param| param.name == name);
            let mut trouble = None;
            let mut trim = 0.0;
            bar(ui, |ui| {
                let mut params = Map::new();
                params.extend(only_these(group, storey, view, self.only_visible));
                let (stock, kerf) = if of_boards {
                    (&mut choice.boards, &mut choice.board_kerf)
                } else {
                    (&mut choice.stock, &mut choice.kerf)
                };
                // Boards have no trims.
                for (param, text, width, usual) in [
                    (param("stock"), stock, 320.0, Some(usual_stock)),
                    (param("kerf"), kerf, 80.0, None),
                    (param("trim"), &mut choice.trim, 80.0, None),
                    (param("trim_end"), &mut choice.trim_end, 80.0, None),
                ] {
                    let Some(param) = param else { continue };
                    // The end is trimmed like the start if nobody says otherwise.
                    let as_start = params.get("trim").and_then(Value::as_f64);
                    if let ("trim", Fallback::Number(own)) = (param.name, param.fallback) {
                        trim = own;
                    }
                    let usual = usual.or(match param.fallback {
                        _ if param.name == "trim_end" => {
                            Some(format::decimal(as_start.unwrap_or(trim), 1, language))
                        }
                        Fallback::Number(usual) => Some(format::decimal(usual, 1, language)),
                        _ => None,
                    });
                    let usual = (text, usual.as_deref());
                    let value = setting(
                        ui,
                        (command, param),
                        usual,
                        width,
                        (snapshot, theme, language),
                    );
                    match value {
                        Ok(value) => {
                            params.extend(value.map(|value| (param.name.to_owned(), value)))
                        }
                        Err(reason) => trouble = Some(reason),
                    }
                }
                let stock = params.get("stock").and_then(Value::as_str);
                let number = |name: &str| params.get(name).and_then(Value::as_f64);
                bars = Some(match &trouble {
                    Some(reason) => Err(reason.clone()),
                    None => Ok(Typed::Cutting(CuttingChoice {
                        boards: of_boards,
                        stock: stock.map(str::to_owned),
                        kerf: number("kerf"),
                        trim: number("trim"),
                        trim_end: number("trim_end"),
                    })),
                });
                let label = if of_boards {
                    texts::EXPORT_BOARDS
                } else {
                    texts::EXPORT_CUTTING
                };
                let label = label.get(language);
                if widgets::text_button(ui, theme, label, None, false).clicked() {
                    match trouble.take() {
                        Some(reason) => missed = Some(reason),
                        None => {
                            request = Some(Request {
                                id: command,
                                params: Value::Object(params),
                            });
                        }
                    }
                }
            });
        }
        if missed.is_some() {
            self.missed = missed;
        }
        (request, bars)
    }

    /// The same for the insulation and the membranes.
    fn insulation_bar(
        &mut self,
        ui: &mut Ui,
        snapshot: &Snapshot,
        choice: &mut ListChoice,
        theme: &Theme,
        language: Language,
    ) -> (Option<Request>, Option<Bars>) {
        let Some(spec) = snapshot.spec(INSULATION) else {
            return (None, None);
        };
        let by = &mut self.insulation_by;
        let (group, storey, view) = (&self.group, &self.storey, snapshot.list_view());
        let is_only_visible = self.only_visible;
        let param = |name: &str| spec.params.iter().find(|param| param.name == name);
        let mut params = Map::new();
        params.extend(only_these(group, storey, view, is_only_visible));
        let mut trouble = None;
        let mut wants_list = false;
        bar(ui, |ui| {
            if let Some(param) = param("by")
                && let ParamKind::Choice(kinds) = param.kind
            {
                let label = texts::short_label(param, language);
                let shown = kinds.iter().find(|kind| kind.key == by.key());
                let shown = shown.map_or("", |kind| kind.label.get(language));
                let names = kinds.iter().map(|kind| kind.label.get(language));
                if let Some(index) = choose(ui, param.name, label, shown, names, 190.0)
                    && let Some(kind) = kinds.get(index)
                    && let Some(own) = InsulationBy::ALL.iter().find(|own| own.key() == kind.key)
                {
                    *by = *own;
                }
            }
            for (name, text) in [
                ("roll", &mut choice.roll),
                ("overlap", &mut choice.overlap),
                ("oversize", &mut choice.oversize),
                ("waste", &mut choice.waste),
            ] {
                let Some(param) = param(name) else { continue };
                // Without a width there is only the area; the hint shows what can be typed.
                let (usual, width) = match param.fallback {
                    Fallback::Number(usual) => (format::decimal(usual, 1, language), 80.0),
                    _ => (texts::ROLL_HINT.get(language).to_owned(), 120.0),
                };
                let usual = (text, Some(usual.as_str()));
                match setting(
                    ui,
                    (INSULATION, param),
                    usual,
                    width,
                    (snapshot, theme, language),
                ) {
                    Ok(value) => params.extend(value.map(|value| (name.to_owned(), value))),
                    Err(reason) => trouble = Some(reason),
                }
            }
            let label = texts::EXPORT_INSULATION.get(language);
            wants_list = widgets::text_button(ui, theme, label, None, false).clicked();
        });
        if let Some(reason) = trouble {
            if wants_list {
                self.missed = Some(reason.clone());
            }
            return (None, Some(Err(reason)));
        }
        let number = |name: &str| params.get(name).and_then(Value::as_f64);
        let typed = InsulationChoice {
            by: *by,
            roll: number("roll"),
            overlap: number("overlap"),
            oversize: number("oversize"),
            waste: number("waste"),
        };
        if *by != InsulationBy::default() {
            params.insert("by".to_owned(), json!(by.key()));
        }
        let request = wants_list.then_some(Request {
            id: INSULATION,
            params: Value::Object(params),
        });
        (request, Some(Ok(Typed::Insulation(typed))))
    }

    fn part_rows(
        &mut self,
        ui: &mut Ui,
        list: &ListView,
        has_sums: bool,
        (snapshot, theme, language): (&Snapshot, &Theme, Language),
    ) -> Done {
        let is_plan = self.cutting.is_some();
        if list.rows.is_empty() {
            let empty = match self.cutting {
                Some(Plan::Bars) => texts::NO_CUTTING,
                Some(Plan::Boards) => texts::NO_BOARDS,
                Some(Plan::Insulation) => texts::NO_INSULATION,
                None => texts::EMPTY_PART_LIST,
            };
            widgets::empty_state(ui, empty.get(language), theme);
            return Done::default();
        }
        let units: Vec<String> = list
            .columns
            .iter()
            .map(|column| unit(&column.unit))
            .collect();
        let columns: Vec<Column<'_>> = (0..list.columns.len())
            .filter_map(|index| part_column(list, index, units.get(index)?, language))
            .collect();
        let place = |key: &str| list.columns.iter().position(|column| column.key == key);
        let cell_at = |row: usize, key: &str| list.rows.get(row)?.cells.get(place(key)?);

        let shown = |row: &ListRow, index: usize| {
            let (column, cell) = (list.columns.get(index)?, row.cells.get(index)?);
            let text = format::cell_in(column, cell, language);
            Some(
                if row.is_number_proposed && format::field_of(&column.key) == "number" {
                    format!("({text})")
                } else {
                    text
                },
            )
        };
        let grid = if is_plan {
            &mut self.bars
        } else {
            &mut self.parts
        };
        let resort = grid.header(ui, &columns, theme, language);
        if resort || grid.order.is_empty() {
            // Sums belong to the order in which the rows were made.
            let sorted = grid.sort.is_some();
            let rows = list.rows.iter().enumerate();
            let shown = rows.filter(|(_, row)| !(sorted && row.is_subtotal));
            grid.order = shown.map(|(index, _)| index).collect();
            grid.arrange(grid.order.len(), |a, b, key| {
                match (cell_at(a, key), cell_at(b, key)) {
                    (Some(a), Some(b)) => compare_cells(a, b),
                    _ => Ordering::Equal,
                }
            });
        }
        let view = TableView {
            name: ListTab::Parts.name(),
            label: match self.cutting {
                Some(Plan::Bars) => texts::CUTTING_PLAN,
                Some(Plan::Boards) => texts::BOARD_PLAN,
                Some(Plan::Insulation) => texts::INSULATION_LIST,
                None => texts::PART_LISTS,
            }
            .get(language),
            columns: &columns,
            footer: if list.totals.is_empty() || !has_sums {
                0.0
            } else {
                table::TOTALS
            },
            theme,
            language,
        };
        let row_of = |grid: &Grid, row: usize| list.rows.get(*grid.order.get(row)?);
        let look = |grid: &Grid, row: usize| {
            let Some(row) = row_of(grid, row) else {
                return RowLook::default();
            };
            let is_selected = |id: &&u64| snapshot.selection.binary_search(id).is_ok();
            let selected = row.elements.iter().filter(is_selected).count();
            let texts = (0..row.cells.len()).filter_map(|index| shown(row, index));
            let label = texts.collect::<Vec<_>>().join(" ");
            RowLook {
                selected: selected > 0 && selected == row.elements.len(),
                partly: selected > 0,
                strong: row.is_subtotal,
                // The pieces of a bar are often more than the place is wide.
                hint: is_plan.then(|| label.clone()),
                label,
                ..RowLook::default()
            }
        };
        let act = view.show(ui, grid, look, |grid, row, cell| {
            let content = place(cell.column.key).zip(row_of(grid, row));
            if let Some(text) = content.and_then(|(index, row)| shown(row, index)) {
                cell.text(&text);
            }
        });
        if view.footer > 0.0 {
            let total = texts::TOTAL.get(language).to_owned();
            let sums = list.totals.iter().enumerate();
            let sums = sums.map(|(index, cell)| match cell {
                // The list says it with a sign.
                Cell::Text(_) if index == 0 => total.clone(),
                Cell::Empty if index == 0 => total.clone(),
                cell => match list.columns.get(index) {
                    Some(column) => format::cell_in(column, cell, language),
                    None => String::new(),
                },
            });
            table::totals(ui, grid, &sums.collect::<Vec<_>>(), &columns, theme);
        }
        let elements = |grid: &Grid, row| row_of(grid, row).map(|row| row.elements.clone());
        let elements = |grid: &Grid, row| elements(grid, row).unwrap_or_default();
        answer(act, grid, elements, snapshot)
    }
}

/// The button for what narrows a list down, with what of it is on: nobody shall miss that parts are left out.
fn filters(is_only: bool, chosen: &[&str], language: Language) -> String {
    /// So many letters of it, and the button stays on the line.
    const MOST: usize = 32;
    if chosen.is_empty() {
        let name = if is_only {
            texts::FILTERS
        } else {
            texts::FILTERS_AND_PLANS
        };
        return format!("{} …", name.get(language));
    }
    let name = texts::FILTERS.get(language);
    let chosen = chosen.join(", ");
    match chosen.char_indices().nth(MOST) {
        Some((end, _)) => format!("{name}: {} …", chosen.get(..end).unwrap_or_default()),
        None => format!("{name}: {chosen}"),
    }
}

/// The notes on one line behind the buttons. What does not fit is there under the pointer.
fn notes_in(ui: &mut Ui, line: egui::Rect, notes: &[Message], theme: &Theme, language: Language) {
    if notes.is_empty() {
        return;
    }
    let notes = notes
        .iter()
        .map(|note| texts::in_quotes(note.get(language), language));
    let text = notes.collect::<Vec<_>>().join(" ");
    let text = egui::RichText::new(text).color(theme.ink);
    let middle = egui::Layout::left_to_right(egui::Align::Center);
    let mut place = ui.new_child(egui::UiBuilder::new().max_rect(line).layout(middle));
    place.add(egui::Label::new(text).truncate());
}

/// What there is to say about a list, before anybody reads its rows. Much of it scrolls, so that there is room for them.
fn notes_above(ui: &mut Ui, notes: &[Message], theme: &Theme, language: Language) {
    if notes.is_empty() {
        return;
    }
    let around = egui::Margin::symmetric(BAR_SIDE, 6);
    egui::Frame::new().inner_margin(around).show(ui, |ui| {
        let area = egui::ScrollArea::vertical().id_salt("notes of the list");
        // In a low place the rows go first.
        let most = (ui.available_height() * 0.2).clamp(24.0, NOTES);
        let area = area.max_height(most).auto_shrink([false, true]);
        area.show(ui, |ui| {
            each_note(ui, notes, theme, language);
        });
    });
}

/// The same beside the rows, with the sums of the list first: the rows have the whole height.
fn notes_beside(ui: &mut Ui, list: &ListView, theme: &Theme, language: Language) {
    let sums = list.columns.iter().zip(&list.totals).skip(1);
    let sums = sums.filter(|(_, cell)| **cell != Cell::Empty);
    let sums = sums.map(|(column, cell)| {
        let value = format::cell_in(column, cell, language);
        let text = format!(
            "{} {value} {}",
            column.label.get(language),
            unit(&column.unit)
        );
        text.trim_end().to_owned()
    });
    let sums = sums.collect::<Vec<_>>().join(", ");
    let around = egui::Margin::symmetric(BAR_SIDE, 0);
    egui::Frame::new().inner_margin(around).show(ui, |ui| {
        let area = egui::ScrollArea::vertical().id_salt("notes beside the list");
        area.auto_shrink([false, false]).show(ui, |ui| {
            if !list.rows.is_empty() && !sums.is_empty() {
                let text = format!("{}: {sums}", texts::TOTAL.get(language));
                let font = theme::strong(theme::text::BODY);
                let text = egui::RichText::new(text).font(font).color(theme.ink);
                ui.add(egui::Label::new(text).wrap());
            }
            each_note(ui, &list.notes, theme, language);
        });
    });
}

fn each_note(ui: &mut Ui, notes: &[Message], theme: &Theme, language: Language) {
    for note in notes {
        let text =
            egui::RichText::new(texts::in_quotes(note.get(language), language)).color(theme.ink);
        ui.add(egui::Label::new(text).wrap());
    }
}

/// What the written list can have a table for each of; what is narrowed down to one of a kind has none.
fn tables_each(
    snapshot: &Snapshot,
    [storey, group, view]: [&Option<String>; 3],
    is_split: bool,
) -> Vec<(&'static str, Text)> {
    if !is_split {
        return Vec::new();
    }
    let kinds = [
        (
            "storey",
            texts::EACH_STOREY,
            storey.is_none() && !snapshot.storeys.is_empty(),
        ),
        (
            "group",
            texts::EACH_GROUP,
            group.is_none() && !groups(snapshot).is_empty(),
        ),
        (
            "view",
            texts::EACH_VIEW,
            view.is_none() && !snapshot.views.is_empty(),
        ),
    ];
    let kinds = kinds.into_iter().filter(|(_, _, is_there)| *is_there);
    kinds.map(|(key, label, _)| (key, label)).collect()
}

/// A name that is gone would leave an empty list behind.
fn forget_gone(names: &[String], only: &mut Option<String>) {
    if only.as_ref().is_some_and(|only| !names.contains(only)) {
        *only = None;
    }
}

/// All or one of the names that are in use, if there are any.
fn choose_only(
    ui: &mut Ui,
    id: &str,
    [label, all]: [&str; 2],
    names: &[String],
    only: &mut Option<String>,
    is_shown: bool,
) {
    forget_gone(names, only);
    if names.is_empty() || !is_shown {
        return;
    }
    let shown = only.as_deref().unwrap_or(all);
    let entries = std::iter::once(all).chain(names.iter().map(String::as_str));
    if let Some(index) = choose(ui, id, label, shown, entries, 150.0) {
        let index = index.checked_sub(1);
        *only = index.and_then(|index| names.get(index)).cloned();
    }
}

/// Whether the rows of a list are parts, which can be in an element. Those of the elements and rooms are not.
fn has_elements(layout: &str) -> bool {
    !matches!(
        layout,
        "elements" | "rooms" | "loads" | "drawings" | "element_screws"
    )
}

/// Whether a list is about what is drawn, of which a saved view can show a part. Rooms and lorries are not.
fn is_of_the_drawing(layout: &str) -> bool {
    !matches!(layout, "rooms" | "loads")
}

/// What there is to do about lorries beside this list.
fn of_loads(layout: &str) -> &'static [&'static str] {
    match layout {
        "elements" => &["load.plan"],
        // And about drawings.
        "drawings" => &["sheet.part", "sheet.plan", "sheet.plans"],
        "loads" => &["load.plan", "load.move", "load.delete", "load.sheets"],
        _ => &[],
    }
}

/// What was chosen, as parameters of a command.
fn only_these(
    group: &Option<String>,
    storey: &Option<String>,
    view: Option<&str>,
    only_visible: bool,
) -> Vec<(String, Value)> {
    let given = [
        ("group", group.as_deref()),
        ("storey", storey.as_deref()),
        ("view", view),
    ]
    .into_iter();
    let given = given.filter_map(|(name, only)| Some((name.to_owned(), json!(only?))));
    let visible = only_visible.then(|| ("parts".to_owned(), json!("visible")));
    given.chain(visible).collect()
}

/// The groups that are in use, in the order of the letters.
fn groups(snapshot: &Snapshot) -> Vec<String> {
    let groups = snapshot.elements.iter().map(|element| &element.group);
    let groups = groups.filter(|group| !group.trim().is_empty());
    groups
        .collect::<BTreeSet<_>>()
        .into_iter()
        .cloned()
        .collect()
}

/// A field for a value of a command, and what is in it. Nothing if it is empty.
fn setting(
    ui: &mut Ui,
    (command, param): (&str, &ParamSpec),
    (text, usual): (&mut String, Option<&str>),
    width: f32,
    view: (&Snapshot, &Theme, Language),
) -> Result<Option<Value>, Message> {
    let (snapshot, theme, language) = view;
    let label = texts::short_label(param, language);
    let width = fitting(ui, label, width);
    let id = ui.scope_id().with((command, param.name));
    let mut draft = ui
        .data_mut(|data| data.remove_temp::<String>(id))
        .unwrap_or_else(|| text.clone());
    let context = snapshot.context(language, None);
    let read = |draft: &str| {
        if draft.trim().is_empty() {
            Ok(None)
        } else {
            let field = input::FieldKind::Param(command, param);
            input::field_value(field, draft, &context)
                .map(Some)
                .map_err(|error| error.message)
        }
    };
    let unit = format::unit(param.kind);
    let response = with_label(ui, label, width, theme, |ui| {
        let look = widgets::FieldLook {
            name: label,
            hint: usual.unwrap_or(texts::placeholder(param, false).get(language)),
            unit,
            failed: read(&draft).is_err(),
        };
        ui.push_id(param.name, |ui| {
            widgets::text_field(ui, &mut draft, width, look, theme)
        })
        .inner
    });
    let value = read(&draft);
    if response.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Escape)) {
        return read(text);
    }
    if draft != *text {
        if !response.has_focus() && value.is_ok() {
            text.clone_from(&draft);
        }
        // Keep the draft if the complete plan refuses it further down.
        ui.data_mut(|data| data.insert_temp(id, draft));
    }
    value
}

fn unit(unit: &str) -> String {
    match unit {
        "m2" => "m²",
        "m3" => "m³",
        other => other,
    }
    .to_owned()
}

/// As wide as its longest text among the first rows.
fn part_column<'a>(
    list: &'a ListView,
    index: usize,
    unit: &'a str,
    language: Language,
) -> Option<Column<'a>> {
    let column = list.columns.get(index)?;
    let cells = list.rows.iter().filter(|row| !row.is_subtotal);
    let cells = cells.filter_map(|row| row.cells.get(index)).take(200);
    let letters = |text: &str| {
        let count = text.chars().count().min(40);
        f32::from(u8::try_from(count).unwrap_or(40))
    };
    // Digits are wider than letters. A column of numbers can hold a word, such as "not placed".
    let widest = cells
        .map(|cell| {
            let is_number = column.numeric && !matches!(cell, Cell::Text(_));
            letters(&format::cell_in(column, cell, language)) * if is_number { 7.9 } else { 7.0 }
        })
        .fold(0.0, f32::max);
    let label = column.label.get(language);
    let head = letters(label) + letters(unit) + 1.0;
    let right = column.numeric;
    // Long texts may be cut before a column has to go.
    let content = match column.key.as_str() {
        _ if right => widest,
        // One short word with wide letters, read first.
        "kind" => widest.min(90.0) + 24.0,
        _ => widest.min(90.0),
    };
    Some(Column {
        key: &column.key,
        label,
        unit,
        least: content.max(head * 7.0) + 2.0 * space::M,
        grow: match (right, column.key.as_str()) {
            (true, _) => 0.2,
            (false, "pieces") => 6.0,
            (false, _) => 1.0,
        },
        right,
    })
}
