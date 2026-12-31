//! The settings of a list of one's own, at the left of its rows: the columns with ticks and their order, sorting,
//! subtotals and which parts it takes. Every change is one `list.layout`, so the rows beside it are the result.
//! Specification: `docs/specs/lists.md`, section 1.

use frato_command::{LayoutColumn, LayoutView, ParamKind};

use super::*;

const SET: &str = "list.layout";
/// What the id of a list of one's own begins with.
const OWN: &str = "own:";
/// How wide the settings are.
pub(super) const WIDTH: f32 = 430.0;
/// How wide the list of the columns is, beside what is set for one of them.
const COLUMN_LIST: f32 = 190.0;

const LAYOUT: Text = Text::new("Own list", "Eigene Liste");
const DELIVERED: Text = Text::new(
    "This list came with the program. Give it a name to make one of your own from it.",
    "Diese Liste ist mitgeliefert. Gib ihr einen Namen, dann wird daraus eine eigene.",
);
const FIXED: Text = Text::new(
    "This list always has the same columns. Choose another one above.",
    "Diese Liste hat immer dieselben Spalten. Wähle oben eine andere.",
);
const NEW_NAME: Text = Text::new("Name", "Name");
const MAKE: Text = Text::new("Make own list", "Eigene Liste anlegen");
const COPY: Text = Text::new("Copy", "Kopie anlegen");
const DOUBLE: Text = Text::new("Once more", "Noch einmal");
const WORK_OUT: Text = Text::new("Formula from it", "Formel daraus");
const FORMULA: Text = Text::new("Formula", "Formel");
const UP: Text = Text::new("Up", "Nach oben");
const DOWN: Text = Text::new("Down", "Nach unten");
const UNIT: Text = Text::new("Unit", "Einheit");
const DECIMALS: Text = Text::new("Decimals", "Nachkommastellen");
const HEADING: Text = Text::new("Heading", "Überschrift");
const USUAL: Text = Text::new("as usual", "wie üblich");
const SORT: Text = Text::new("Sorted by", "Sortiert nach");
const THEN: Text = Text::new("Then by", "Dann nach");
const FALLING: Text = Text::new("Largest first", "Größtes zuerst");
const ALSO_FALLING: Text = Text::new("Here too the largest first", "Auch hier Größtes zuerst");
const SUBTOTALS: Text = Text::new("Subtotals for each", "Zwischensummen je");
const NOTHING: Text = Text::new("nothing", "nichts");
const MERGE: Text = Text::new("Equal parts in one row", "Gleiche Teile in einer Zeile");
const TOTAL: Text = Text::new("Grand total", "Gesamtsumme");
const ONLY: Text = Text::new(
    "Only these parts (empty: all; a * stands for any text; several with ;)",
    "Nur diese Teile (leer: alle; ein * steht für beliebigen Text; mehrere mit ;)",
);
const DELETE: Text = Text::new("Delete list", "Liste löschen");
const KEEP: Text = Text::new("Keep it", "Behalten");
const FOR_GOOD: Text = Text::new(
    "The list is for all drawings. “Undo” does not bring it back.",
    "Die Liste gilt für alle Zeichnungen. „Rückgängig“ bringt sie nicht zurück.",
);
const HAND_ON: Text = Text::new("Save for a colleague …", "Für Kollegen speichern …");
const READ: Text = Text::new("Read lists …", "Listen einlesen …");
const TAKEN: Text = Text::new(
    "There is a list of this name already.",
    "Eine Liste mit diesem Namen gibt es schon.",
);

/// What of the settings is shown. The names of all stand above it, so that nobody has to look for the rest.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
enum Page {
    #[default]
    Columns,
    Order,
    Only,
    File,
}

impl Page {
    const ALL: [(Self, Text); 4] = [
        (Self::Columns, Text::new("Columns", "Spalten")),
        (Self::Order, Text::new("Sorting, sums", "Sortieren, Summen")),
        (Self::Only, Text::new("Which parts", "Auswahl")),
        (Self::File, Text::new("Name, file", "Name, Datei")),
    ];
}

#[derive(Debug, Default)]
pub(super) struct Layouts {
    pub is_open: bool,
    page: Page,
    /// The list whose settings were shown last.
    of: String,
    /// The place of the column whose unit, decimals and heading are shown.
    column: usize,
    /// Somebody wants to delete the list and has not said yes yet.
    is_leaving: bool,
    /// A name that is typed for a new list.
    name: String,
    fields: Fields,
}

/// The name in the id of a list of one's own.
pub(super) fn own_name(id: &str) -> Option<&str> {
    id.strip_prefix(OWN)
}

/// The parameter of `list.export` that names this list.
pub(super) fn named(id: &str) -> (String, Value) {
    match own_name(id) {
        Some(name) => ("own".to_owned(), json!(name)),
        None => ("layout".to_owned(), json!(id)),
    }
}

/// The columns as the command takes them.
fn written(columns: &[LayoutColumn]) -> String {
    let one = |column: &LayoutColumn| {
        let decimals = column.decimals.map(|number| number.to_string());
        let decimals = decimals.unwrap_or_default();
        // An entry ends with a semicolon.
        let heading = column.heading.replace(';', ",");
        let text = format!("{}:{}:{decimals}:{heading}", column.field, column.unit);
        text.trim_end_matches(':').to_owned()
    };
    columns.iter().map(one).collect::<Vec<_>>().join("; ")
}

/// The fields to sort by, each with whether it falls.
fn sort_keys(text: &str) -> Vec<(String, bool)> {
    let entries = text.split(';').map(str::trim).filter(|key| !key.is_empty());
    let keys = entries.map(|key| match key.strip_suffix(" down") {
        Some(key) => (key.to_owned(), true),
        None => (key.to_owned(), false),
    });
    keys.collect()
}

fn sort_text(keys: &[(String, bool)]) -> String {
    let one = |(key, falls): &(String, bool)| format!("{key}{}", if *falls { " down" } else { "" });
    keys.iter().map(one).collect::<Vec<_>>().join("; ")
}

/// Scrolls if the place is lower than what is in it.
fn scrolled<R>(ui: &mut Ui, id: &str, add: impl FnOnce(&mut Ui) -> R) -> R {
    ScrollArea::vertical()
        .id_salt(id)
        .auto_shrink([false, false])
        .show(ui, add)
        .inner
}

impl Layouts {
    /// Returns what was changed. `layout` is the list that is shown, and becomes another one with a new name.
    pub fn show(
        &mut self,
        ui: &mut Ui,
        layout: &mut String,
        snapshot: &Snapshot,
        theme: &Theme,
        language: Language,
        missed: &mut Option<Message>,
    ) -> Vec<Request> {
        if self.of != *layout {
            self.of.clone_from(layout);
            (self.column, self.is_leaving) = (0, false);
        }
        let now = snapshot.layouts.iter().find(|own| own.id == *layout);
        if let Some(now) = now.filter(|now| now.is_own) {
            bar(ui, |ui| {
                for (page, label) in Page::ALL {
                    let label = label.get(language);
                    if ui.selectable_label(self.page == page, label).clicked() {
                        self.page = page;
                    }
                }
            });
            let look = (theme, language);
            return match self.page {
                Page::Columns => self.columns(ui, now, snapshot, look, missed),
                Page::Order => scrolled(ui, "order of the list", |ui| {
                    self.order(ui, now, snapshot, look)
                }),
                Page::Only => scrolled(ui, "parts of the list", |ui| {
                    self.only(ui, now, snapshot, look)
                }),
                Page::File => scrolled(ui, "name of the list", |ui| {
                    let mut requests = Vec::new();
                    requests.extend(self.named(ui, now, layout, snapshot, look, missed));
                    requests.extend(self.copied(ui, now, layout, snapshot, look, missed));
                    requests.extend(files(ui, Some(now.name.get(language)), look));
                    requests.extend(self.deleted(ui, now, layout, look));
                    requests
                }),
            };
        }
        scrolled(ui, "a delivered list", |ui| {
            let hint = if now.is_some() { DELIVERED } else { FIXED };
            bar(ui, |ui| {
                ui.add(egui::Label::new(hint.get(language)).wrap());
            });
            let look = (theme, language);
            let mut requests = Vec::new();
            if let Some(now) = now {
                requests.extend(self.copied(ui, now, layout, snapshot, look, missed));
            }
            requests.extend(files(ui, None, look));
            requests
        })
    }

    /// A new list that begins with this one.
    fn copied(
        &mut self,
        ui: &mut Ui,
        now: &LayoutView,
        layout: &mut String,
        snapshot: &Snapshot,
        (theme, language): (&Theme, Language),
        missed: &mut Option<Message>,
    ) -> Option<Request> {
        let label = if now.is_own { COPY } else { MAKE };
        bar(ui, |ui| {
            let name = format!("{}: {}", label.get(language), NEW_NAME.get(language));
            let look = widgets::FieldLook {
                name: &name,
                hint: NEW_NAME.get(language),
                unit: "",
                failed: false,
            };
            widgets::text_field(ui, &mut self.name, 170.0, look, theme);
            let is_asked = widgets::text_button(ui, theme, label.get(language), None, false);
            let typed = self.name.trim().to_owned();
            if !is_asked.clicked() || typed.is_empty() {
                return None;
            }
            if is_taken(snapshot, &typed) {
                *missed = Some(TAKEN.into());
                return None;
            }
            let from = own_name(&now.id).unwrap_or(&now.id);
            *layout = format!("{OWN}{typed}");
            self.name.clear();
            Some(Request {
                id: SET,
                params: json!({"name": typed, "from": from}),
            })
        })
    }

    fn named(
        &mut self,
        ui: &mut Ui,
        now: &LayoutView,
        layout: &mut String,
        snapshot: &Snapshot,
        (theme, language): (&Theme, Language),
        missed: &mut Option<Message>,
    ) -> Option<Request> {
        let name = now.name.get(language);
        let all = [fields::text("new_name", NEW_NAME, 200.0, name)];
        let (_, new) = bar(ui, |ui| {
            let of = (LAYOUT.get(language), format!("{} name", now.id));
            self.fields.show(ui, of, &all, theme, language)
        })?;
        let is_other = new.to_lowercase() != name.to_lowercase();
        if is_other && is_taken(snapshot, &new) {
            *missed = Some(TAKEN.into());
        }
        if new.is_empty() || (is_other && is_taken(snapshot, &new)) {
            self.fields.forget();
            return None;
        }
        *layout = format!("{OWN}{new}");
        change(now, language, [("new_name", json!(new))])
    }

    /// The list is no part of the drawing, so nothing brings it back: this asks first.
    fn deleted(
        &mut self,
        ui: &mut Ui,
        now: &LayoutView,
        layout: &mut String,
        (theme, language): (&Theme, Language),
    ) -> Option<Request> {
        if !self.is_leaving {
            bar(ui, |ui| {
                let delete = DELETE.get(language);
                self.is_leaving = widgets::text_button(ui, theme, delete, None, false).clicked();
            });
            return None;
        }
        bar(ui, |ui| {
            ui.add(egui::Label::new(FOR_GOOD.get(language)).wrap());
        });
        bar(ui, |ui| {
            let mut asks = |label: Text| {
                widgets::text_button(ui, theme, label.get(language), None, false).clicked()
            };
            let (deletes, keeps) = (asks(DELETE), asks(KEEP));
            self.is_leaving = !deletes && !keeps;
            deletes.then(|| {
                "production".clone_into(layout);
                Request {
                    id: "list.layout_delete",
                    params: json!({ "name": now.name.get(language) }),
                }
            })
        })
    }

    /// Which parts the list takes.
    fn only(
        &mut self,
        ui: &mut Ui,
        now: &LayoutView,
        snapshot: &Snapshot,
        (theme, language): (&Theme, Language),
    ) -> Vec<Request> {
        let mut changes = Vec::new();
        bar(ui, |ui| {
            let words = egui::RichText::new(ONLY.get(language)).color(theme.ink_quiet);
            ui.add(egui::Label::new(words).wrap());
        });
        bar(ui, |ui| {
            for kind in sections(snapshot) {
                // Without any of them the list takes all.
                let is_on = now.only_sections.is_empty() || now.only_sections.contains(&kind.key);
                let label = kind.label.get(language);
                if widgets::checkbox(ui, theme, label, Some(is_on), true).clicked() {
                    let all = sections(snapshot).iter().map(|kind| kind.key);
                    let keys = all.filter(|key| {
                        let was = now.only_sections.is_empty() || now.only_sections.contains(key);
                        was != (*key == kind.key)
                    });
                    changes.push(("only_sections", json!(keys.collect::<Vec<_>>())));
                }
            }
        });
        let all = [
            fields::text("only_names", texts::NAME, 200.0, &now.only_names),
            fields::text("only_groups", texts::GROUP, 200.0, &now.only_groups),
            fields::text(
                "only_materials",
                texts::MATERIAL,
                200.0,
                &now.only_materials,
            ),
        ];
        let left = bar(ui, |ui| {
            let of = (LAYOUT.get(language), format!("{} only", now.id));
            self.fields.show(ui, of, &all, theme, language)
        });
        changes.extend(left.map(|(key, text)| (key, json!(text))));
        change(now, language, changes).into_iter().collect()
    }

    /// The columns: those of the list in their order, then the other fields. Beside them stands what is set for the
    /// chosen one.
    fn columns(
        &mut self,
        ui: &mut Ui,
        now: &LayoutView,
        snapshot: &Snapshot,
        (theme, language): (&Theme, Language),
        missed: &mut Option<Message>,
    ) -> Vec<Request> {
        let mut columns = now.columns.clone();
        self.column = self.column.min(columns.len().saturating_sub(1));
        let formula_of = |key: &str| label_of(snapshot, key, language);
        let label_of = |own: &LayoutColumn| {
            let label = label_of(snapshot, &own.field, language);
            // Two columns of one field are told apart by what is different.
            let mut others = now.columns.iter().filter(|other| other.field == own.field);
            match (others.nth(1).is_some(), own.heading.as_str(), own.unit) {
                (true, "", "") => format!("{label} ({})", USUAL.get(language)),
                (true, "", more) | (true, more, _) => format!("{label} ({more})"),
                _ => label,
            }
        };
        let is_there = |key: &str| now.columns.iter().any(|own| own.field == key);
        let fields = snapshot.layout_fields.iter();
        let others = fields.filter(|field| !is_there(&field.key));
        let area = ui.available_rect_before_wrap();
        let (left, right) = area.split_left_right_at_x(area.left() + COLUMN_LIST);
        let part = |ui: &mut Ui, area: Rect| {
            let mut part = ui.new_child(egui::UiBuilder::new().max_rect(area));
            part.set_clip_rect(area.intersect(ui.clip_rect()));
            part
        };
        let mut changed = false;
        scrolled(&mut part(ui, left), "columns of the list", |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            let mut row = |ui: &mut Ui, at: usize, label: &str, is_on: bool| {
                let chosen = is_on && at == self.column;
                let row = ui.push_id((at, is_on), |ui| {
                    ui.horizontal(|ui| {
                        ui.add_space(space::M);
                        let tick = widgets::checkbox(ui, theme, "", Some(is_on), true);
                        let tick = tick.accessible_name(label).clicked();
                        (tick, ui.selectable_label(chosen, label).clicked())
                    })
                });
                let (is_ticked, is_named) = row.inner.inner;
                if is_named && is_on {
                    self.column = at;
                }
                is_ticked
            };
            for (at, own) in now.columns.iter().enumerate() {
                // A list without a column is none.
                if row(ui, at, &label_of(own), true) && columns.len() > 1 {
                    columns.remove(at);
                    changed = true;
                }
            }
            for (at, field) in others.enumerate() {
                if row(ui, at, field.label.get(language), false) {
                    columns.push(LayoutColumn {
                        field: field.key.clone(),
                        ..LayoutColumn::default()
                    });
                    changed = true;
                }
            }
        });
        if columns.len() > now.columns.len() {
            self.column = now.columns.len();
        }
        // What was ticked in this frame has no settings yet.
        if let Some(shown) = now.columns.get(self.column).filter(|_| !changed) {
            let at = self.column;
            scrolled(&mut part(ui, right), "settings of the column", |ui| {
                // One block, as the usual height of the lists leaves room for four lines.
                let left = bar(ui, |ui| {
                    let mut asks = |label: Text| {
                        widgets::text_button(ui, theme, label.get(language), None, false).clicked()
                    };
                    let (up, down) = (asks(UP), asks(DOWN));
                    let to = if up { at.checked_sub(1) } else { Some(at + 1) };
                    if let Some(to) = to.filter(|to| (up || down) && *to < columns.len()) {
                        columns.swap(at, to);
                        self.column = to;
                        changed = true;
                    }
                    ui.end_row();
                    let field = snapshot.layout_fields.iter();
                    let mut field = field.filter(|field| field.key == shown.field);
                    let field = field.next();
                    let units = field.map_or(&[][..], |field| field.units.as_slice());
                    if units.len() > 1 {
                        let usual = USUAL.get(language);
                        let now = if shown.unit.is_empty() {
                            usual
                        } else {
                            shown.unit
                        };
                        let names = std::iter::once(usual).chain(units.iter().copied());
                        let id = ("unit of the column", UNIT.get(language));
                        if let Some(chosen) = choose_labelled(ui, id, now, names, theme)
                            && let Some(own) = columns.get_mut(at)
                        {
                            let unit = chosen.checked_sub(1).and_then(|at| units.get(at));
                            own.unit = unit.copied().unwrap_or_default();
                            changed = true;
                        }
                        ui.end_row();
                    }
                    let decimals = shown.decimals.map(|number| number.to_string());
                    let mut all = vec![
                        fields::text("decimals", DECIMALS, 40.0, &decimals.unwrap_or_default()),
                        fields::text("heading", HEADING, 120.0, &shown.heading),
                    ];
                    if field.is_some_and(|field| !field.is_number) {
                        all.remove(0);
                    }
                    let is_formula = shown.field.starts_with('=');
                    if is_formula {
                        let text = formula_of(&shown.field);
                        all.insert(0, fields::text("formula", FORMULA, 160.0, &text));
                    }
                    let of = format!("{} {at} {}", now.id, shown.field);
                    let of = (LAYOUT.get(language), of);
                    let left = self.fields.show(ui, of, &all, theme, language);
                    ui.end_row();
                    let twice = DOUBLE.get(language);
                    if widgets::text_button(ui, theme, twice, None, false).clicked() {
                        columns.insert(at + 1, shown.clone());
                        self.column = at + 1;
                        changed = true;
                    }
                    // It begins as the field itself, and somebody goes on typing there.
                    let counts =
                        field.is_some_and(|field| field.is_number && !field.key.contains(':'));
                    if counts && !is_formula {
                        let formula = WORK_OUT.get(language);
                        if widgets::text_button(ui, theme, formula, None, false).clicked() {
                            let own = LayoutColumn {
                                field: format!("={}", shown.field),
                                ..LayoutColumn::default()
                            };
                            columns.insert(at + 1, own);
                            self.column = at + 1;
                            changed = true;
                        }
                    }
                    left
                });
                if let Some((key, text)) = left
                    && let Some(own) = columns.get_mut(at).filter(|_| !changed)
                {
                    if key == "heading" {
                        own.heading = text;
                    } else if key == "formula" {
                        // In the line of the columns these two end the entry; here a colon is a sign of division.
                        let text = text.replace(':', "/").replace(';', " ");
                        own.field = format!("={}", text.trim().trim_start_matches('='));
                    } else if text.is_empty() {
                        own.decimals = None;
                        self.fields.forget();
                    } else {
                        let context = snapshot.context(language, None);
                        let value = input::field_value(input::FieldKind::Unsigned, &text, &context);
                        self.fields.forget();
                        match value {
                            Ok(value) => {
                                own.decimals = value
                                    .as_u64()
                                    .and_then(|own| u8::try_from(own).ok())
                                    .filter(|number| *number <= 9);
                            }
                            Err(error) => {
                                *missed = Some(error.message);
                                return;
                            }
                        }
                    }
                    changed = true;
                }
            });
        }
        ui.advance_cursor_after_rect(area);
        let line = Stroke::new(stroke::LINE, theme.line);
        ui.painter().vline(right.left(), right.y_range(), line);
        let changed = changed.then(|| ("columns", json!(written(&columns))));
        change(now, language, changed).into_iter().collect()
    }

    /// What the list is sorted by and where it has subtotals.
    fn order(
        &mut self,
        ui: &mut Ui,
        now: &LayoutView,
        snapshot: &Snapshot,
        (theme, language): (&Theme, Language),
    ) -> Vec<Request> {
        let mut changes = Vec::new();
        let label_of = |key: &str| label_of(snapshot, key, language);
        let nothing = NOTHING.get(language).to_owned();
        // Only what the list shows: sorted by anything else it would look like none.
        let mut keys: Vec<&str> = Vec::new();
        for own in &now.columns {
            if !keys.contains(&own.field.as_str()) {
                keys.push(&own.field);
            }
        }
        let labels: Vec<String> = std::iter::once(nothing.clone())
            .chain(keys.iter().map(|key| label_of(key)))
            .collect();
        let names = || labels.iter().map(String::as_str);
        let picked = |at: usize| at.checked_sub(1).and_then(|at| keys.get(at));
        let mut sort = sort_keys(&now.sort);
        let mut changed = false;
        for (place, (label, falling)) in [(SORT, FALLING), (THEN, ALSO_FALLING)]
            .into_iter()
            .enumerate()
        {
            if place > sort.len() {
                break;
            }
            bar(ui, |ui| {
                let own = sort.get(place).cloned();
                let shown = own
                    .as_ref()
                    .map_or(nothing.clone(), |(key, _)| label_of(key));
                let label = label.get(language);
                if let Some(at) = choose_labelled(ui, (label, label), &shown, names(), theme) {
                    changed = true;
                    let falls = own.as_ref().is_some_and(|(_, falls)| *falls);
                    match picked(at) {
                        Some(key) if place < sort.len() => {
                            if let Some(slot) = sort.get_mut(place) {
                                *slot = ((*key).to_owned(), falls);
                            }
                        }
                        Some(key) => sort.push(((*key).to_owned(), false)),
                        None => sort.truncate(place),
                    }
                }
                if let Some((_, falls)) = own {
                    let label = falling.get(language);
                    let tick = widgets::checkbox(ui, theme, label, Some(falls), true);
                    if tick.clicked()
                        && let Some((_, own)) = sort.get_mut(place)
                    {
                        *own = !falls;
                        changed = true;
                    }
                }
            });
        }
        if changed {
            changes.push(("sort", json!(sort_text(&sort))));
        }
        bar(ui, |ui| {
            let mut all = now.subtotals.split(';').map(str::trim);
            let first = all.next().filter(|key| !key.is_empty());
            let shown = first.map_or(nothing.clone(), label_of);
            let label = SUBTOTALS.get(language);
            // What is worked out makes no groups.
            let keys: Vec<&str> = (keys.iter().copied())
                .filter(|key| !key.starts_with('='))
                .collect();
            let labels: Vec<String> = keys.iter().map(|key| label_of(key)).collect();
            let names = std::iter::once(nothing.as_str()).chain(labels.iter().map(String::as_str));
            if let Some(at) = choose_labelled(ui, (label, label), &shown, names, theme) {
                let key = at.checked_sub(1).and_then(|at| keys.get(at));
                let key = key.copied().unwrap_or_default();
                changes.push(("subtotals", json!(key)));
            }
        });
        bar(ui, |ui| {
            for (key, label, is_on) in [("merge", MERGE, now.merge), ("total", TOTAL, now.total)] {
                let label = label.get(language);
                if widgets::checkbox(ui, theme, label, Some(is_on), true).clicked() {
                    changes.push((key, json!(!is_on)));
                }
            }
        });
        change(now, language, changes).into_iter().collect()
    }
}

/// The command that changes these values of a list.
fn change(
    now: &LayoutView,
    language: Language,
    changes: impl IntoIterator<Item = (&'static str, Value)>,
) -> Option<Request> {
    let changes = changes.into_iter();
    let mut params: Map<String, Value> = changes
        .map(|(key, value)| (key.to_owned(), value))
        .collect();
    if params.is_empty() {
        return None;
    }
    params.insert("name".to_owned(), json!(now.name.get(language)));
    Some(Request {
        id: SET,
        params: Value::Object(params),
    })
}

fn label_of(snapshot: &Snapshot, key: &str, language: Language) -> String {
    let field = snapshot.layout_fields.iter().find(|field| field.key == key);
    field
        .map_or(key, |field| field.label.get(language))
        .to_owned()
}

/// Files for colleagues: this list, if it is one of one's own, and theirs.
fn files(
    ui: &mut Ui,
    name: Option<&str>,
    (theme, language): (&Theme, Language),
) -> Option<Request> {
    bar(ui, |ui| {
        let mut asks = |label: Text| {
            widgets::text_button(ui, theme, label.get(language), None, false).clicked()
        };
        if let Some(name) = name.filter(|_| asks(HAND_ON)) {
            return Some(Request {
                id: "file.export_layouts",
                params: json!({ "name": name }),
            });
        }
        asks(READ).then(|| Request {
            id: "file.import_layouts",
            params: json!({}),
        })
    })
}

fn is_taken(snapshot: &Snapshot, name: &str) -> bool {
    let name = name.trim().to_lowercase();
    let mut all = snapshot.lists.iter();
    all.any(|list| {
        [&list.title.de, &list.title.en]
            .iter()
            .any(|own| own.to_lowercase() == name)
    })
}

/// The kinds of parts that a list can be about.
fn sections(snapshot: &Snapshot) -> &'static [frato_command::Choice] {
    let params = snapshot.spec(SET).map_or(&[][..], |spec| spec.params);
    let param = params.iter().find(|param| param.name == "only_sections");
    match param.map(|param| param.kind) {
        Some(ParamKind::Choices(choices)) => choices,
        _ => &[],
    }
}
