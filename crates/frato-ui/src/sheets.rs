//! The dialog for what every sheet says besides what is drawn on it: the project and its changes, which belong to the
//! drawing, and the firm and the title blocks, which are kept for all drawings. Whatever is changed is a command and
//! counts at once. Specification: `docs/specs/part-sheets.md`, "Title block".

use std::cell::Cell;
use std::collections::BTreeMap;

use egui::{
    Align, Color32, ColorImage, ComboBox, Context, Layout, Rect, Role, ScrollArea, Sense, Stroke,
    TextureHandle, TextureOptions, Ui, UiBuilder, pos2, vec2,
};
use frato_command::{
    CommandHost, Language, Message, SheetPicture, SheetView, Text, TitleBlockView, TitleFieldView,
    TitleFormView, TitleKind, TitleRowView,
};
use serde_json::{Value, json};

use crate::{
    dialogs, input,
    prompt::Request,
    texts,
    theme::{self, Theme, size, space},
    widgets::{self, FieldLook, choice},
};

const WIDTH: f32 = 1120.0;
const HEIGHT: f32 = 680.0;
const LABELS: f32 = 170.0;
/// Lines of one's own in a project.
const LINES: usize = 6;
/// Lines of the address of the firm.
const ADDRESS: usize = 4;
/// Fields in a row, and one below the other in one place.
const MOST_CELLS: usize = 8;
const MOST_UNDER: usize = 4;
/// The highest row, and the most that all rows but the table of changes have together.
const HIGHEST: f64 = 30.0;
const MOST_HEIGHT: f64 = 100.0;
/// The table of changes, which needs a row of its own.
const TABLE: &str = "changes";
/// The height of a capital letter and the place of the base line, as shares of the type size.
const CAPITAL: f64 = 0.698;
const ASCENT: f32 = 1.025;

const TITLE: Text = Text::new("Sheets and title block", "Blätter und Schriftfeld");
const PROJECT: Text = Text::new("Project", "Projekt");
const CHANGES: Text = Text::new("Changes", "Änderungen");
const FIRM: Text = Text::new("Firm", "Firma");
const BLOCK: Text = Text::new("Title block", "Schriftfeld");
const IN_DRAWING: Text = Text::new(
    "This belongs to the drawing. Whatever stays empty is left out on the sheets.",
    "Das gehört zur Zeichnung. Was leer bleibt, fehlt auf den Blättern.",
);
const FOR_ALL: Text = Text::new(
    "This counts for all drawings on this computer. A drawing that you hand on does not contain it, a sheet does.",
    "Das gilt für alle Zeichnungen auf diesem Rechner. Eine Zeichnung, die du weitergibst, enthält es nicht, ein Blatt schon.",
);
const OF_CHANGES: Text = Text::new(
    "This belongs to the drawing. Plans show the five newest changes, the sheet of a part shows the newest.",
    "Das gehört zur Zeichnung. Pläne zeigen die fünf neuesten Änderungen, ein Einzelteilblatt zeigt die neueste.",
);
const OF_PROJECT: [(&str, Text); 10] = [
    ("name", Text::new("Project", "Projekt")),
    ("number", Text::new("Number", "Nummer")),
    ("client", Text::new("Client", "Auftraggeber")),
    ("site", Text::new("Building site", "Bauort")),
    ("parcel", Text::new("Parcel", "Flurstück")),
    (
        "designer",
        Text::new("Author of the design", "Entwurfsverfasser"),
    ),
    ("drawn_by", Text::new("Drawn by", "Gezeichnet von")),
    ("checked_by", Text::new("Checked by", "Geprüft von")),
    ("remark", Text::new("Remark", "Bemerkung")),
    ("north", Text::new("North", "Norden")),
];
const OF_NORTH: Text = Text::new(
    "Degrees, clockwise: 0 is up on the plan, 90 is right",
    "Grad im Uhrzeigersinn: 0 ist oben im Plan, 90 rechts",
);
const OWN_LINES: Text = Text::new("Lines of your own", "Eigene Zeilen");
const HEADING: Text = Text::new("Heading", "Überschrift");
const CONTENT: Text = Text::new("Text", "Text");
const WHAT: Text = Text::new("What changed", "Was sich geändert hat");
const INDEX: Text = Text::new("Index", "Index");
const NEXT: Text = Text::new("next", "nächster");
const ENTER: Text = Text::new("Enter change", "Änderung eintragen");
const NO_CHANGES: Text = Text::new(
    "There are no changes yet. The first one you enter gets the letter A and the date of today.",
    "Es gibt noch keine Änderungen. Die erste, die du einträgst, bekommt den Buchstaben A und das Datum von heute.",
);
const DELETE: Text = Text::new("Delete", "Löschen");
const NAME: Text = Text::new("Name", "Name");
const ADDRESS_LINES: Text = Text::new("Address", "Anschrift");
const LOGO: Text = Text::new("Logo", "Logo");
const CHOOSE_LOGO: Text = Text::new("Choose file …", "Datei wählen …");
const NO_LOGO: Text = Text::new("Without logo", "Ohne Logo");
const PUNCH: Text = Text::new("Margin for holes", "Rand zum Lochen");
const PUNCHES: [(&str, Text); 3] = [
    ("none", Text::new("none", "keiner")),
    ("left", Text::new("left", "links")),
    ("top", Text::new("top", "oben")),
];
const USED: Text = Text::new("On the sheets", "Auf den Blättern");
const USE: Text = Text::new("Use this one", "Dieses verwenden");
const NEW_NAME: Text = Text::new("Name of the new one", "Name des neuen");
const COPY: Text = Text::new("Make a copy", "Kopie anlegen");
const REPLACE: Text = Text::new("Replace that one", "Das andere ersetzen");
const IS_TAKEN: Text = Text::new(
    "There is one of that name.",
    "Eines mit diesem Namen gibt es schon.",
);
const DELETE_NOW: Text = Text::new("Delete for good", "Endgültig löschen");
const KEEP: Text = Text::new("Keep it", "Behalten");
/// On a smaller page the picture of the block and its rows stand one below the other.
const ROOMY: [f32; 2] = [860.0, 430.0];
const DELIVERED: Text = Text::new(
    "This title block came with the program. Give a name and make a copy to change it.",
    "Dieses Schriftfeld ist mitgeliefert. Gib einen Namen ein und leg eine Kopie an, um es zu ändern.",
);
const WRITE: Text = Text::new("Write to file …", "In Datei …");
const READ: Text = Text::new("Read from file …", "Aus Datei …");
const PARTS: Text = Text::new("Sheets of parts", "Einzelteilblätter");
const PLANS: Text = Text::new("Plans", "Pläne");
const PERMIT: Text = Text::new("Building permit", "Bauantrag");
const UNDER_ALL: Text = Text::new(
    "Put the foot for the permit under every plan",
    "Fuß für den Bauantrag unter alle Pläne setzen",
);
const USE_UNDER_ALL: Text = Text::new(
    "Use this title block and put its foot for the permit under every plan",
    "Dieses Schriftfeld verwenden und seinen Fuß für den Bauantrag unter alle Pläne setzen",
);
const BEGINS: Text = Text::new("Begin with", "Beginnen mit");
const BEGINS_ANEW: Text = Text::new("Replace your changes by", "Änderungen ersetzen durch");
const EXAMPLES: Text = Text::new(
    "What is still empty shows an example here and is left out on the sheet.",
    "Was noch leer ist, zeigt hier ein Beispiel und fehlt auf dem Blatt.",
);
const TO_FILL: Text = Text::new(
    "What is still empty shows an example here. On the plan its heading stays, with room to write by hand.",
    "Was noch leer ist, zeigt hier ein Beispiel. Auf dem Plan bleibt die Überschrift stehen, mit Platz zum Eintragen von Hand.",
);
const ROW: Text = Text::new("Row", "Zeile");
const HIGH: Text = Text::new("Height", "Höhe");
const WIDE: Text = Text::new("Width", "Breite");
const SHARE: Text = Text::new("Share of the width", "Anteil an der Breite");
const LARGE: Text = Text::new("Large", "Groß");
const BESIDE: Text = Text::new("Beside, if there is room", "Daneben, wenn Platz ist");
const FIELD: Text = Text::new("Field", "Feld");
const ADD_FIELD: Text = Text::new("+ Field", "+ Feld");
const ADD_ROW: Text = Text::new("+ Row", "+ Zeile");
const LEFT: Text = Text::new("To the left", "Nach links");
const RIGHT: Text = Text::new("To the right", "Nach rechts");
const UP: Text = Text::new("Up", "Nach oben");
const DOWN: Text = Text::new("Down", "Nach unten");
const FIELD_UP: Text = Text::new("Field up", "Feld nach oben");
const FIELD_DOWN: Text = Text::new("Field down", "Feld nach unten");
const UNDER: Text = Text::new("Below the field on the left", "Unter das linke Feld");
const REMOVE: Text = Text::new("Remove field", "Feld entfernen");
const REMOVE_ROW: Text = Text::new("Remove row", "Zeile entfernen");

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum Tab {
    #[default]
    Project,
    Changes,
    Firm,
    Block,
}

impl Tab {
    /// The page that a command without values is about.
    pub fn of(command: &str) -> Option<Self> {
        Some(match command {
            "project.data" => Self::Project,
            "project.change" => Self::Changes,
            "sheet.firm" => Self::Firm,
            "sheet.title" | "sheet.setup" => Self::Block,
            _ => return None,
        })
    }
}

/// The picture of a title block with the textures of its logo.
struct Shown {
    name: String,
    kind: TitleKind,
    picture: SheetPicture,
    logos: Vec<TextureHandle>,
}

#[derive(Default)]
pub(crate) struct Dialog {
    pub open: Option<Tab>,
    view: Option<SheetView>,
    shown: Option<Shown>,
    /// What stands in the fields while somebody writes, by their names.
    written: BTreeMap<String, String>,
    /// What has just been taken out of them for a command. It comes back if that is refused.
    sent: BTreeMap<String, String>,
    /// The title block that was looked at when a copy was asked for.
    looked_at: Option<String>,
    /// The page that somebody has just closed, for the same reason.
    closed: Option<Tab>,
    /// Whether a command of this frame was refused already.
    is_refused: bool,
    /// The title block of which somebody has asked to delete it.
    doomed: Option<String>,
    /// The title block that is looked at; the one in use if nobody chose another.
    block: Option<String>,
    kind: TitleKind,
    chosen: Option<Spot>,
    /// Why the last change was refused. Messages in the corner of the window lie behind the dialog.
    trouble: Option<Message>,
}

/// What the pages need all the time.
#[derive(Clone, Copy)]
struct Around<'a> {
    theme: &'a Theme,
    language: Language,
}

impl Dialog {
    /// What is shown has changed.
    pub fn expire(&mut self) {
        self.view = None;
        self.shown = None;
    }

    /// Takes the reason why a command was refused, or that the last one worked.
    pub fn answer(&mut self, trouble: Option<&Message>) {
        let Some(trouble) = trouble else {
            // One that worked does not hide why the one before it did not.
            if !self.is_refused {
                self.trouble = None;
            }
            return;
        };
        if self.open.is_none() && !self.sent.is_empty() {
            self.open = self.closed.take();
        }
        if self.open.is_some() {
            if self.sent.contains_key("new") {
                self.block = self.looked_at.take();
            }
            self.written.append(&mut self.sent);
            self.trouble = Some(trouble.clone());
            self.is_refused = true;
        }
    }

    pub fn show(
        &mut self,
        ctx: &Context,
        host: &dyn CommandHost,
        theme: &Theme,
        language: Language,
    ) -> Vec<Request> {
        self.sent.clear();
        self.is_refused = false;
        self.closed = None;
        let Some(tab) = self.open else {
            return Vec::new();
        };
        let view = self.view.take().unwrap_or_else(|| host.sheet_view());
        let around = Around { theme, language };
        let mut requests = Vec::new();
        let screen = ctx.content_rect();
        let width = WIDTH.min(screen.width() - 60.0);
        let height = HEIGHT.min(screen.height() - 100.0);
        let shown = dialogs::modal("frato sheets", theme).show(ctx, |ui| {
            ui.set_width(width);
            ui.set_height(height);
            let title = egui::RichText::new(TITLE.get(language));
            ui.label(
                title
                    .font(theme::strong(theme::text::INPUT))
                    .color(theme.ink),
            );
            ui.add_space(space::S);
            ui.horizontal(|ui| {
                for (own, label) in [
                    (Tab::Project, PROJECT),
                    (Tab::Changes, CHANGES),
                    (Tab::Firm, FIRM),
                    (Tab::Block, BLOCK),
                ] {
                    if choice(ui, label.get(language), own == tab, Role::Tab, theme) {
                        self.open = Some(own);
                    }
                }
            });
            ui.add_space(space::M);
            let body = ui.available_rect_before_wrap();
            let body = body.with_max_y(body.bottom() - size::BUTTON - space::L);
            ui.scope_builder(UiBuilder::new().max_rect(body), |ui| {
                ui.set_clip_rect(body.expand(3.0).intersect(ui.clip_rect()));
                if tab == Tab::Block {
                    self.block(ui, host, &view, around, &mut requests);
                    return;
                }
                ScrollArea::vertical()
                    .id_salt(("sheets", tab as u8))
                    .auto_shrink(false)
                    .show(ui, |ui| match tab {
                        Tab::Project => self.project(ui, &view, around, &mut requests),
                        Tab::Changes => self.changes(ui, &view, around, &mut requests),
                        Tab::Firm => self.firm(ui, &view, around, &mut requests),
                        Tab::Block => {}
                    });
            });
            let below = ui.max_rect().with_min_y(body.bottom() + space::L);
            let layout = Layout::right_to_left(Align::Center);
            ui.scope_builder(UiBuilder::new().max_rect(below).layout(layout), |ui| {
                let done = texts::DONE.get(language);
                if widgets::text_button(ui, theme, done, Some("Esc"), true).clicked() {
                    self.open = None;
                }
                if let Some(trouble) = &self.trouble {
                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                        let text = egui::RichText::new(trouble.get(language));
                        ui.add(egui::Label::new(text.color(theme.error)).wrap());
                    });
                }
            });
        });
        if shown.should_close() {
            self.open = None;
        }
        self.view = Some(view);
        if self.open.is_none() {
            *self = Self {
                sent: std::mem::take(&mut self.sent),
                closed: Some(tab),
                ..Self::default()
            };
        }
        requests
    }

    /// A field whose text counts once somebody leaves it.
    fn field(
        &mut self,
        ui: &mut Ui,
        key: &str,
        (now, name, hint): (&str, &str, &str),
        width: f32,
        around: Around<'_>,
    ) -> Option<String> {
        let mut text = self.written.get(key).cloned();
        let mut shown = text.clone().unwrap_or_else(|| now.to_owned());
        let look = FieldLook {
            name,
            hint,
            unit: "",
            failed: false,
        };
        let field = ui.push_id(key, |ui| {
            widgets::text_field(ui, &mut shown, width, look, around.theme)
        });
        if field.inner.changed() {
            self.written.insert(key.to_owned(), shown.clone());
            text = Some(shown);
        }
        if field.inner.lost_focus() {
            self.written.remove(key);
            let text = text.filter(|text| text != now)?;
            self.sent.insert(key.to_owned(), text.clone());
            return Some(text);
        }
        None
    }

    fn project(
        &mut self,
        ui: &mut Ui,
        view: &SheetView,
        around: Around<'_>,
        requests: &mut Vec<Request>,
    ) {
        let language = around.language;
        quiet(ui, IN_DRAWING, around);
        let own = &view.project;
        let north = own.north.map(|degrees| degrees.to_string());
        let mut north = north.unwrap_or_default();
        if language == Language::German {
            north = north.replace('.', ",");
        }
        let now = [
            own.name.as_str(),
            &own.number,
            &own.client,
            &own.site,
            &own.parcel,
            &own.designer,
            &own.drawn_by,
            &own.checked_by,
            &own.remark,
            &north,
        ];
        for ((name, label), now) in OF_PROJECT.into_iter().zip(now) {
            let label = label.get(language);
            let hint = if name == "north" {
                OF_NORTH.get(language)
            } else {
                ""
            };
            line(ui, label, around, |ui| {
                let width = ui.available_width();
                if let Some(text) = self.field(ui, name, (now, label, hint), width, around) {
                    if name == "north" && !text.trim().is_empty() {
                        let context = input::Context {
                            language,
                            ..Default::default()
                        };
                        if let Err(error) =
                            input::field_value(input::FieldKind::Angle, &text, &context)
                        {
                            self.sent.remove(name);
                            self.trouble = Some(error.message);
                            return;
                        }
                    }
                    requests.push(request("project.data", json!({ name: text })));
                }
            });
        }
        for at in 0..LINES {
            let label = if at == 0 { OWN_LINES.get(language) } else { "" };
            let [heading, text] = own.lines.get(at).cloned().unwrap_or_default();
            line(ui, label, around, |ui| {
                let whole = ui.available_width() - space::M;
                for (part, now, name, share) in
                    [(0, &heading, HEADING, 0.35), (1, &text, CONTENT, 0.65)]
                {
                    let name = name.get(language);
                    let key = format!("line {at} {part}");
                    let hint = (now.as_str(), name, name);
                    if let Some(text) = self.field(ui, &key, hint, whole * share, around) {
                        let lines = with_line(view, (at, part), &text);
                        requests.push(request("project.data", json!({ "lines": lines })));
                    }
                }
            });
        }
    }

    fn changes(
        &mut self,
        ui: &mut Ui,
        view: &SheetView,
        around: Around<'_>,
        requests: &mut Vec<Request>,
    ) {
        let Around { theme, language } = around;
        quiet(ui, OF_CHANGES, around);
        let mut text = self.written.remove("what").unwrap_or_default();
        let mut index = self.written.remove("index").unwrap_or_default();
        ui.horizontal(|ui| {
            let look = |name: Text, hint: Text| FieldLook {
                name: name.get(language),
                hint: hint.get(language),
                unit: "",
                failed: false,
            };
            let first = ui.push_id("index", |ui| {
                widgets::text_field(ui, &mut index, 90.0, look(INDEX, NEXT), theme)
            });
            let width = (ui.available_width() - 190.0).max(160.0);
            let field = ui.push_id("what", |ui| {
                widgets::text_field(ui, &mut text, width, look(WHAT, WHAT), theme)
            });
            let is_entered = (first.inner.lost_focus() || field.inner.lost_focus())
                && ui.input(|input| input.key_pressed(egui::Key::Enter));
            let label = ENTER.get(language);
            let button = widgets::text_button(ui, theme, label, None, false);
            if (button.clicked() || is_entered) && !text.trim().is_empty() {
                let params = match index.trim() {
                    "" => json!({ "text": text }),
                    index => json!({ "text": text, "index": index }),
                };
                requests.push(request("project.change", params));
                for (key, text) in [("what", &mut text), ("index", &mut index)] {
                    self.sent.insert(key.to_owned(), std::mem::take(text));
                }
            }
        });
        for (key, text) in [("what", text), ("index", index)] {
            if !text.is_empty() {
                self.written.insert(key.to_owned(), text);
            }
        }
        ui.add_space(space::L);
        if view.project.changes.is_empty() {
            quiet(ui, NO_CHANGES, around);
        }
        for change in &view.project.changes {
            ui.horizontal(|ui| {
                let strong = egui::RichText::new(&change.index);
                let strong = strong
                    .font(theme::strong(theme::text::BODY))
                    .color(theme.ink);
                ui.add_sized([60.0, size::BUTTON], egui::Label::new(strong).truncate());
                let date = egui::RichText::new(&change.date).color(theme.ink);
                ui.add_sized([100.0, size::BUTTON], egui::Label::new(date).truncate());
                let layout = Layout::right_to_left(Align::Center);
                ui.with_layout(layout, |ui| {
                    ui.push_id(&change.index, |ui| {
                        let label = DELETE.get(language);
                        if widgets::text_button(ui, theme, label, None, false).clicked() {
                            let params = json!({ "index": change.index });
                            requests.push(request("project.change_delete", params));
                        }
                    });
                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                        let text = egui::RichText::new(&change.text).color(theme.ink);
                        ui.add(egui::Label::new(text).truncate());
                    });
                });
            });
        }
    }

    fn firm(
        &mut self,
        ui: &mut Ui,
        view: &SheetView,
        around: Around<'_>,
        requests: &mut Vec<Request>,
    ) {
        let Around { theme, language } = around;
        quiet(ui, FOR_ALL, around);
        let label = NAME.get(language);
        line(ui, label, around, |ui| {
            let width = ui.available_width();
            if let Some(text) = self.field(ui, "firm", (&view.firm, label, ""), width, around) {
                requests.push(request("sheet.firm", json!({ "name": text })));
            }
        });
        for at in 0..ADDRESS {
            let name = ADDRESS_LINES.get(language);
            let now = view.address.get(at).map_or("", String::as_str);
            line(ui, if at == 0 { name } else { "" }, around, |ui| {
                let width = ui.available_width();
                let key = format!("address {at} 0");
                if let Some(text) = self.field(ui, &key, (now, name, ""), width, around) {
                    let address = with_address(view, at, &text);
                    requests.push(request("sheet.firm", json!({ "address": address })));
                }
            });
        }
        line(ui, LOGO.get(language), around, |ui| {
            let label = CHOOSE_LOGO.get(language);
            if widgets::text_button(ui, theme, label, None, false).clicked() {
                requests.push(request("sheet.logo", json!({})));
            }
            if let Some([width, height]) = view.logo {
                let label = NO_LOGO.get(language);
                if widgets::text_button(ui, theme, label, None, false).clicked() {
                    requests.push(request("sheet.logo_delete", json!({})));
                }
                let pixels = format!("{width} × {height}");
                ui.label(egui::RichText::new(pixels).color(theme.ink_quiet));
            }
        });
    }

    fn block(
        &mut self,
        ui: &mut Ui,
        host: &dyn CommandHost,
        view: &SheetView,
        around: Around<'_>,
        requests: &mut Vec<Request>,
    ) {
        let named = |name: &str| view.titles.iter().find(|own| own.name.de == name);
        let used = view.titles.iter().find(|own| own.is_used);
        let chosen = self.block.as_deref().and_then(named);
        let Some(block) = chosen.or(used).or(view.titles.first()) else {
            return;
        };
        let is_roomy = ui.available_width() >= ROOMY[0] && ui.available_height() >= ROOMY[1];
        if is_roomy {
            self.block_head(ui, view, block, around, requests);
            if !block.is_own {
                self.sample(ui, host, view, block, around, requests);
                return;
            }
            // The picture stays in sight while somebody works on the rows beside it.
            let place = ui.available_rect_before_wrap();
            let (left, right) = place.split_left_right_at_fraction(0.54);
            let left = left.with_max_x(left.right() - space::L);
            ui.scope_builder(UiBuilder::new().max_rect(left), |ui| {
                self.sample(ui, host, view, block, around, requests);
            });
            ui.scope_builder(UiBuilder::new().max_rect(right), |ui| {
                let rows = ScrollArea::vertical().id_salt("rows").auto_shrink(false);
                rows.show(ui, |ui| self.block_rows(ui, view, block, around, requests));
            });
            return;
        }
        let all = ScrollArea::vertical().id_salt("block").auto_shrink(false);
        all.show(ui, |ui| {
            self.block_head(ui, view, block, around, requests);
            self.sample(ui, host, view, block, around, requests);
            if block.is_own {
                self.block_rows(ui, view, block, around, requests);
            }
        });
    }

    /// Which block it is, and what can be done with the whole of it.
    fn block_head(
        &mut self,
        ui: &mut Ui,
        view: &SheetView,
        block: &TitleBlockView,
        around: Around<'_>,
        requests: &mut Vec<Request>,
    ) {
        let Around { theme, language } = around;
        let button = |ui: &mut Ui, label: Text| {
            widgets::text_button(ui, theme, label.get(language), None, false).clicked()
        };
        wrapped_line(ui, BLOCK.get(language), around, |ui| {
            let now = block.name.get(language);
            let list = ComboBox::from_id_salt("title block")
                .width(240.0)
                .selected_text(now)
                .show_ui(ui, |ui| {
                    for own in &view.titles {
                        let label = own.name.get(language);
                        if ui.selectable_label(own.name == block.name, label).clicked() {
                            self.block = Some(own.name.de.clone());
                            self.chosen = None;
                        }
                    }
                });
            list.response.accessible_name(BLOCK.get(language));
            if block.is_used {
                ui.label(egui::RichText::new(USED.get(language)).color(theme.ink_quiet));
            } else if button(ui, USE) {
                requests.push(request("sheet.setup", json!({ "title": block.name.de })));
            }
            if !block.is_own {
                return;
            }
            let params = json!({ "name": block.name.de });
            if button(ui, WRITE) {
                requests.push(request("file.export_titles", params.clone()));
            }
            // It cannot be undone, so it takes a second click.
            if self.doomed.as_ref() != Some(&block.name.de) {
                if button(ui, DELETE) {
                    self.doomed = Some(block.name.de.clone());
                }
                return;
            }
            if button(ui, KEEP) {
                self.doomed = None;
            }
            if button(ui, DELETE_NOW) {
                requests.push(request("sheet.title_delete", params));
                self.block = None;
                self.doomed = None;
            }
        });
        wrapped_line(ui, "", around, |ui| {
            let mut name = self.written.remove("new").unwrap_or_default();
            let look = FieldLook {
                name: NEW_NAME.get(language),
                hint: NEW_NAME.get(language),
                unit: "",
                failed: false,
            };
            ui.push_id("new", |ui| {
                widgets::text_field(ui, &mut name, 240.0, look, theme)
            });
            let wanted = name.trim().to_lowercase();
            let mut titles = view
                .titles
                .iter()
                .filter(|own| own.is_own && own.name != block.name);
            let is_taken = titles.any(|own| own.name.de.to_lowercase() == wanted);
            let copies = button(ui, COPY);
            let replaces = is_taken && {
                ui.label(egui::RichText::new(IS_TAKEN.get(language)).color(theme.ink));
                button(ui, REPLACE)
            };
            if (copies || replaces) && !wanted.is_empty() {
                let mut params = json!({ "name": name.trim(), "from": block.name.de });
                if let Some(params) = params.as_object_mut() {
                    if replaces {
                        params.insert("replace".to_owned(), true.into());
                    }
                    if !block.is_own {
                        // Whoever makes one from the delivered block wants to see it on the sheets.
                        params.insert("use".to_owned(), true.into());
                    }
                }
                requests.push(request("sheet.title", params));
                self.looked_at = self.block.replace(name.trim().to_owned());
                self.chosen = None;
                self.sent
                    .insert("new".to_owned(), std::mem::take(&mut name));
            }
            if !name.is_empty() {
                self.written.insert("new".to_owned(), name);
            }
            if button(ui, READ) {
                requests.push(request("file.import_titles", json!({})));
            }
        });
        wrapped_line(ui, PUNCH.get(language), around, |ui| {
            for (key, label) in PUNCHES {
                let is_on = view.punch == key;
                if choice(ui, label.get(language), is_on, Role::RadioButton, theme) {
                    requests.push(request("sheet.setup", json!({ "punch": key })));
                }
            }
        });
    }

    /// The rows of an own block, and the command for what somebody changes there.
    fn block_rows(
        &mut self,
        ui: &mut Ui,
        view: &SheetView,
        block: &TitleBlockView,
        around: Around<'_>,
        requests: &mut Vec<Request>,
    ) {
        let own = block.form(self.kind);
        let mut changed = None;
        // One click takes a delivered form, also when this one was changed. That cannot be undone, so the label says it.
        if self.kind == TitleKind::Permit {
            let delivered = view.titles.iter().filter(|title| !title.is_own);
            let is_changed = delivered.clone().all(|title| title.permit != *own);
            let begins = if is_changed { BEGINS_ANEW } else { BEGINS };
            ui.horizontal_wrapped(|ui| {
                let Around { theme, language } = around;
                ui.label(egui::RichText::new(begins.get(language)).color(theme.ink));
                for title in delivered {
                    let label = title.name.get(language);
                    let is_on = title.permit == *own;
                    if choice(ui, label, is_on, Role::RadioButton, theme) && !is_on {
                        changed = Some(title.permit.clone());
                        self.chosen = None;
                    }
                }
            });
        }
        if let Some(form) = self.rows(ui, own, &view.fields, around).or(changed) {
            let (rows, width) = match self.kind {
                TitleKind::Part => ("part", "part_width"),
                TitleKind::Plan => ("plan", "plan_width"),
                TitleKind::Permit => ("permit", "permit_width"),
            };
            let mut params = json!({ "name": block.name.de });
            if let Some(params) = params.as_object_mut() {
                params.insert(rows.to_owned(), written(&form).into());
                params.insert(width.to_owned(), form.width.into());
            }
            requests.push(request("sheet.title", params));
        }
    }

    /// The block as it is printed, for one kind of sheets.
    fn sample(
        &mut self,
        ui: &mut Ui,
        host: &dyn CommandHost,
        view: &SheetView,
        block: &TitleBlockView,
        around: Around<'_>,
        requests: &mut Vec<Request>,
    ) {
        let Around { theme, language } = around;
        ui.horizontal(|ui| {
            for (kind, label) in [
                (TitleKind::Part, PARTS),
                (TitleKind::Plan, PLANS),
                (TitleKind::Permit, PERMIT),
            ] {
                let is_on = self.kind == kind;
                if choice(ui, label.get(language), is_on, Role::Tab, theme) {
                    self.kind = kind;
                    self.chosen = None;
                }
            }
        });
        self.picture(ui, host, block, theme);
        if self.kind == TitleKind::Permit {
            // It is about the foot in the picture above it.
            let is_on = view.plans_for_permit && block.is_used;
            let (label, params) = if is_on {
                (UNDER_ALL, json!({ "plans": "plan" }))
            } else if block.is_used {
                (UNDER_ALL, json!({ "plans": "permit" }))
            } else {
                let title = &block.name.de;
                (USE_UNDER_ALL, json!({ "plans": "permit", "title": title }))
            };
            if widgets::checkbox(ui, theme, label.get(language), Some(is_on), true).clicked() {
                requests.push(request("sheet.setup", params));
            }
        }
        let hint = match (block.is_own, self.kind) {
            (false, _) => DELIVERED,
            (true, TitleKind::Permit) => TO_FILL,
            (true, _) => EXAMPLES,
        };
        quiet(ui, hint, around);
    }

    fn picture(
        &mut self,
        ui: &mut Ui,
        host: &dyn CommandHost,
        block: &TitleBlockView,
        theme: &Theme,
    ) {
        let name = &block.name.de;
        let is_there = |shown: &&Shown| shown.name == *name && shown.kind == self.kind;
        if self.shown.as_ref().filter(is_there).is_none() {
            let picture = host.title_picture(name, self.kind).unwrap_or_default();
            let logos = picture.images.iter().filter_map(|image| {
                let [width, height] = image.pixels.map(usize::try_from);
                let (width, height) = (width.ok()?, height.ok()?);
                if image.rgba.len() != width.checked_mul(height)?.checked_mul(4)? {
                    return None;
                }
                let pixels = ColorImage::from_rgba_unmultiplied([width, height], &image.rgba);
                let options = TextureOptions::LINEAR;
                Some(ui.ctx().load_texture("logo on a sheet", pixels, options))
            });
            self.shown = Some(Shown {
                name: name.to_owned(),
                kind: self.kind,
                logos: logos.collect(),
                picture,
            });
        }
        let Some(shown) = &self.shown else {
            return;
        };
        let picture = &shown.picture;
        let [across, up] = picture.size.map(single);
        if across <= 0.0 || up <= 0.0 {
            return;
        }
        let margin = 8.0;
        let zoom = ((ui.available_width() - 2.0 * margin) / across).min(3.6);
        let wanted = vec2(ui.available_width(), up * zoom + 2.0 * margin);
        let (place, _) = ui.allocate_exact_size(wanted, Sense::hover());
        let painter = ui.painter().with_clip_rect(place.intersect(ui.clip_rect()));
        painter.rect_filled(place, widgets::CORNER, Color32::WHITE);
        let edge = Stroke::new(theme::stroke::LINE, theme.outline);
        painter.rect_stroke(place, widgets::CORNER, edge, egui::StrokeKind::Inside);
        let corner = pos2(
            place.center().x - across * zoom / 2.0,
            place.bottom() - margin,
        );
        let at = |[x, y]: [f64; 2]| corner + vec2(single(x), -single(y)) * zoom;
        for (width, points) in &picture.lines {
            let stroke = Stroke::new((single(*width) * zoom).max(0.6), Color32::BLACK);
            for pair in points.windows(2) {
                if let [from, to] = pair {
                    painter.line_segment([at(*from), at(*to)], stroke);
                }
            }
        }
        for (image, logo) in picture.images.iter().zip(&shown.logos) {
            let [x, y] = image.at;
            let [width, height] = image.size;
            let rect = Rect::from_two_pos(at([x, y]), at([x + width, y + height]));
            let whole = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
            painter.image(logo.id(), rect, whole, Color32::WHITE);
        }
        for text in &picture.texts {
            let size = single(text.height / CAPITAL) * zoom;
            let font = if text.is_bold {
                theme::strong(size)
            } else {
                egui::FontId::new(size, theme::body().family)
            };
            let words = painter.layout_no_wrap(text.text.clone(), font, Color32::BLACK);
            let base = at(text.at);
            painter.galley(base - vec2(0.0, size * ASCENT), words, Color32::BLACK);
        }
    }

    /// The rows with their fields. The answer is the block as somebody has just changed it.
    fn rows(
        &mut self,
        ui: &mut Ui,
        form: &TitleFormView,
        fields: &[TitleFieldView],
        around: Around<'_>,
    ) -> Option<TitleFormView> {
        let Around { theme, language } = around;
        let mut next = form.clone();
        let label_of = |key: &str| {
            let field = fields.iter().find(|field| field.key == key);
            field.map_or(key.to_owned(), |field| field.label.get(language).to_owned())
        };
        let kind = self.kind;
        let offered = || {
            let fits = move |field: &&TitleFieldView| match kind {
                TitleKind::Part => field.on_parts,
                TitleKind::Plan => field.on_plans,
                TitleKind::Permit => field.on_permits,
            };
            fields.iter().filter(fits)
        };
        let trouble = Cell::new(None);
        let context = input::Context {
            language,
            ..Default::default()
        };
        let number = |ui: &mut Ui,
                      value: &mut f64,
                      range: std::ops::RangeInclusive<f64>,
                      name: Text,
                      unit: &str| {
            let mut changed = *value;
            let rejected = Cell::new(false);
            let drag = egui::DragValue::new(&mut changed)
                .range(range)
                .speed(0.25)
                .custom_formatter(|value, _| {
                    let text = format!("{:.1}", value);
                    let text = text.strip_suffix(".0").unwrap_or(&text);
                    match language {
                        Language::German => text.replace('.', ","),
                        Language::English => text.to_owned(),
                    }
                })
                .custom_parser(|text| {
                    match input::field_value(input::FieldKind::Length, text, &context) {
                        Ok(value) => value.as_f64(),
                        Err(error) => {
                            rejected.set(true);
                            trouble.set(Some(error.message));
                            None
                        }
                    }
                })
                .max_decimals(1);
            let answer = ui.add(drag.suffix(unit)).on_hover_text(name.get(language));
            let answer = answer.accessible_name(name.get(language));
            // While it is dragged the block would be written at every step.
            let id = ui.scope_id().with(name.en);
            if rejected.get() {
                ui.data_mut(|data| data.remove::<f64>(id));
                return;
            }
            let held = ui.data(|data| data.get_temp::<f64>(id));
            if answer.changed() {
                ui.data_mut(|data| data.insert_temp(id, changed));
            }
            if answer.drag_stopped()
                || answer.lost_focus()
                || (answer.changed() && !answer.dragged() && !answer.has_focus())
            {
                ui.data_mut(|data| data.remove::<f64>(id));
                *value = if answer.changed() {
                    changed
                } else {
                    held.unwrap_or(changed)
                };
            }
        };
        ui.add_space(space::S);
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new(WIDE.get(language)).color(theme.ink));
            number(ui, &mut next.width, 90.0..=190.0, WIDE, " mm");
        });
        let mut chosen = self.chosen;
        let count = next.rows.len();
        let mut to_do = None;
        let least = |row: &TitleRowView| least_height(row, kind, fields);
        let is_possible = |spot: Spot, step: FieldStep| {
            let mut next = form.clone();
            moved(&mut next, spot, step).is_some() && has_room(&next, kind, fields)
        };
        for (at, row) in next.rows.iter_mut().enumerate() {
            ui.push_id(("row", at), |ui| {
                ui.horizontal_wrapped(|ui| {
                    let name = format!("{} {}", ROW.get(language), at + 1);
                    ui.label(egui::RichText::new(name).color(theme.ink_quiet));
                    let lowest = least(row).min(HIGHEST);
                    number(ui, &mut row.height, lowest..=HIGHEST, HIGH, " mm");
                    let large =
                        widgets::checkbox(ui, theme, LARGE.get(language), Some(row.large), true);
                    if large.clicked() {
                        row.large = !row.large;
                        row.height = row.height.max(least(row).min(HIGHEST));
                    }
                    if widgets::checkbox(ui, theme, BESIDE.get(language), Some(row.beside), true)
                        .clicked()
                    {
                        row.beside = !row.beside;
                    }
                    if at > 0 && small(ui, "↑", UP, around) {
                        to_do = Some(RowStep::Swap(at - 1));
                        chosen = None;
                    }
                    if at + 1 < count && small(ui, "↓", DOWN, around) {
                        to_do = Some(RowStep::Swap(at));
                        chosen = None;
                    }
                    if count > 1 && small(ui, "×", REMOVE_ROW, around) {
                        to_do = Some(RowStep::Remove(at));
                        chosen = None;
                    }
                });
                ui.horizontal_wrapped(|ui| {
                    ui.add_space(space::XL);
                    for (place, (keys, _)) in row.cells.iter().enumerate() {
                        for (level, key) in keys.split('/').enumerate() {
                            let spot = Spot {
                                row: at,
                                place,
                                level,
                            };
                            let mut label = label_of(key);
                            if level > 0 {
                                label.insert_str(0, "↳ ");
                            }
                            let is_on = chosen == Some(spot);
                            // Straight into the row, or it would not go on in the next line where this one is full.
                            if choice(ui, &label, is_on, Role::RadioButton, theme) {
                                chosen = Some(spot);
                            }
                        }
                    }
                    let has_table = is_table(row);
                    if row.cells.len() < MOST_CELLS && !has_table {
                        let picked =
                            pick_field(ui, "add", ADD_FIELD.get(language), offered(), language);
                        // The table of changes needs a row of its own.
                        if let Some(key) = picked.filter(|key| key != TABLE) {
                            let count = u32::try_from(row.cells.len()).unwrap_or(1).max(1);
                            let whole: f64 = row.cells.iter().map(|(_, width)| width).sum();
                            row.cells
                                .push((key, (whole / f64::from(count)).round().max(1.0)));
                            chosen = Some(Spot {
                                row: at,
                                place: row.cells.len() - 1,
                                level: 0,
                            });
                        }
                    }
                });
                if let Some(spot) = chosen.filter(|own| own.row == at) {
                    ui.horizontal_wrapped(|ui| {
                        ui.add_space(space::XL);
                        let is_one = row.cells.len() == 1;
                        if let Some((keys, width)) = row.cells.get_mut(spot.place) {
                            let mut stack = stack_of(keys);
                            let is_one = is_one && stack.len() == 1;
                            if let Some(key) = stack.get_mut(spot.level) {
                                let now = label_of(key);
                                let other = pick_field(ui, FIELD.en, &now, offered(), language);
                                if let Some(other) = other.filter(|key| key != TABLE || is_one) {
                                    *key = other;
                                    *keys = stack.join("/");
                                }
                            }
                            number(ui, width, 1.0..=1000.0, SHARE, " %");
                        }
                        for (sign, name, step) in FIELD_STEPS {
                            // Only what can be done from here is offered.
                            if is_possible(spot, step) && small(ui, sign, name, around) {
                                to_do = Some(RowStep::Field(spot, step));
                            }
                        }
                    });
                }
                ui.add_space(space::S);
            });
        }
        let new_row = pick_field(ui, "new row", ADD_ROW.get(language), offered(), language);
        if let Some(key) = new_row {
            next.rows.push(TitleRowView {
                height: if kind == TitleKind::Permit { 10.0 } else { 7.0 },
                cells: vec![(key, 100.0)],
                ..TitleRowView::default()
            });
        }
        match to_do {
            Some(RowStep::Swap(upper)) => next.rows.swap(upper, upper + 1),
            Some(RowStep::Remove(at)) => {
                next.rows.remove(at);
            }
            Some(RowStep::Field(spot, step)) => {
                if let Some(now) = moved(&mut next, spot, step) {
                    chosen = (step != FieldStep::Remove).then_some(now);
                }
            }
            None => {}
        }
        if next != *form {
            for row in &mut next.rows {
                row.height = row.height.max(least(row).min(HIGHEST));
            }
        }
        if let Some(reason) = trouble.into_inner() {
            self.trouble = Some(reason);
        }
        self.chosen = chosen;
        (next != *form).then_some(next)
    }
}

/// What happens to the rows once all of them are drawn.
enum RowStep {
    /// This one and the one below it change places.
    Swap(usize),
    Remove(usize),
    Field(Spot, FieldStep),
}

/// Where a field stands: its row, the place in it from the left, and how many fields are above it there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Spot {
    row: usize,
    place: usize,
    level: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FieldStep {
    Left,
    Right,
    Up,
    Down,
    /// Below the field on its left, into the same place.
    Under,
    Remove,
}

const FIELD_STEPS: [(&str, Text, FieldStep); 6] = [
    ("←", LEFT, FieldStep::Left),
    ("→", RIGHT, FieldStep::Right),
    ("↑", FIELD_UP, FieldStep::Up),
    ("↓", FIELD_DOWN, FieldStep::Down),
    ("↙", UNDER, FieldStep::Under),
    ("×", REMOVE, FieldStep::Remove),
];

fn stack_of(keys: &str) -> Vec<String> {
    keys.split('/').map(str::to_owned).collect()
}

fn is_table(row: &TitleRowView) -> bool {
    row.cells.iter().any(|(key, _)| key == TABLE)
}

/// What a row needs at least, so that each of its fields has room for a line of text.
fn least_height(row: &TitleRowView, kind: TitleKind, fields: &[TitleFieldView]) -> f64 {
    let one = match (kind, row.large) {
        (TitleKind::Permit, false) => 8.0,
        (TitleKind::Permit, true) => 10.0,
        (_, false) => 6.0,
        (_, true) => 9.0,
    };
    let levels_of = |key: &str| {
        let field = fields.iter().find(|field| field.key == key);
        field.map_or(1.0, |field| field.levels)
    };
    let shared = row.cells.iter().filter(|(keys, _)| keys.contains('/'));
    let levels = shared.map(|(keys, _)| keys.split('/').map(levels_of).sum::<f64>());
    one * levels.fold(1.0, f64::max)
}

/// Whether its rows can be as high as their fields need.
fn has_room(form: &TitleFormView, kind: TitleKind, fields: &[TitleFieldView]) -> bool {
    let rows = form.rows.iter().filter(|row| !is_table(row));
    let mut heights = rows.map(|row| (least_height(row, kind, fields), row.height));
    let whole: f64 = heights.clone().map(|(least, own)| own.max(least)).sum();
    whole <= MOST_HEIGHT && heights.all(|(least, _)| least <= HIGHEST)
}

/// Without the last digits that adding and halving leave behind.
fn tidy(share: f64) -> f64 {
    (share * 1e6).round() / 1e6
}

/// Moves a field one step and says where it is then. Nothing happens and the answer is `None` if it cannot go there.
fn moved(form: &mut TitleFormView, spot: Spot, step: FieldStep) -> Option<Spot> {
    let count = form.rows.len();
    let row = form.rows.get_mut(spot.row)?;
    let is_full = row.cells.len() >= MOST_CELLS;
    let (keys, width) = row.cells.get(spot.place)?.clone();
    let mut stack = stack_of(&keys);
    if spot.level >= stack.len() {
        return None;
    }
    let is_alone = stack.len() == 1;
    let swapped = match step {
        FieldStep::Up if spot.level > 0 => Some(spot.level - 1),
        FieldStep::Down if spot.level + 1 < stack.len() => Some(spot.level + 1),
        _ => None,
    };
    if let Some(level) = swapped {
        stack.swap(spot.level, level);
        row.cells.get_mut(spot.place)?.0 = stack.join("/");
        return Some(Spot { level, ..spot });
    }
    if step == FieldStep::Remove {
        if count == 1 && row.cells.len() == 1 && is_alone {
            return None;
        }
        take(form, spot)?;
        return Some(spot);
    }
    if is_table(row) {
        return None;
    }
    match step {
        FieldStep::Left | FieldStep::Right if is_alone => {
            let place = if step == FieldStep::Left {
                spot.place.checked_sub(1)?
            } else {
                spot.place + 1
            };
            if place >= row.cells.len() {
                return None;
            }
            row.cells.swap(spot.place, place);
            Some(Spot { place, ..spot })
        }
        FieldStep::Left | FieldStep::Right => {
            if is_full {
                return None;
            }
            // Out of the stack: both share the width it had. A share has at least 1, so small ones are doubled, all alike.
            let zoom = if width < 2.0 { 2.0 } else { 1.0 };
            for (_, share) in &mut row.cells {
                *share *= zoom;
            }
            let half = (width * zoom / 2.0).round();
            let key = stack.remove(spot.level);
            let rest = tidy(width * zoom - half);
            *row.cells.get_mut(spot.place)? = (stack.join("/"), rest);
            let place = spot.place + usize::from(step == FieldStep::Right);
            row.cells.insert(place, (key, half));
            Some(Spot {
                place,
                level: 0,
                ..spot
            })
        }
        FieldStep::Under => {
            let place = spot.place.checked_sub(1).filter(|_| is_alone)?;
            let left = row.cells.get_mut(place)?;
            let level = left.0.split('/').count();
            if level >= MOST_UNDER {
                return None;
            }
            *left = (format!("{}/{keys}", left.0), tidy(left.1 + width));
            row.cells.remove(spot.place);
            Some(Spot {
                place,
                level,
                ..spot
            })
        }
        FieldStep::Up | FieldStep::Down => {
            let is_up = step == FieldStep::Up;
            let at = if is_up {
                spot.row.checked_sub(1)?
            } else {
                spot.row + 1
            };
            let other = form.rows.get(at)?;
            if is_table(other) || other.cells.len() >= MOST_CELLS {
                return None;
            }
            let key = stack.get(spot.level)?.clone();
            let is_gone = take(form, spot)?;
            let at = if is_gone && !is_up { at - 1 } else { at };
            let other = form.rows.get_mut(at)?;
            let place = spot.place.min(other.cells.len());
            other.cells.insert(place, (key, width));
            Some(Spot {
                row: at,
                place,
                level: 0,
            })
        }
        FieldStep::Remove => None,
    }
}

/// Takes a field out. The answer is whether its row went with it.
fn take(form: &mut TitleFormView, spot: Spot) -> Option<bool> {
    let row = form.rows.get_mut(spot.row)?;
    let (keys, _) = row.cells.get_mut(spot.place)?;
    let mut stack = stack_of(keys);
    stack.remove(spot.level);
    *keys = stack.join("/");
    if stack.is_empty() {
        row.cells.remove(spot.place);
    }
    let is_empty = row.cells.is_empty();
    if is_empty {
        form.rows.remove(spot.row);
    }
    Some(is_empty)
}

fn request(id: &'static str, params: Value) -> Request {
    Request { id, params }
}

/// A line of a page: its label, and what is behind it.
fn line(ui: &mut Ui, label: &str, around: Around<'_>, add: impl FnOnce(&mut Ui)) {
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(vec2(LABELS, size::BUTTON), Sense::hover());
        let (font, ink) = (theme::body(), around.theme.ink);
        let align = egui::Align2::LEFT_CENTER;
        widgets::text_in(ui.painter(), rect, align, label, font, ink);
        add(ui);
    });
    ui.add_space(space::S);
}

/// The same where the page may be too narrow for all of it: it goes on in the next line.
fn wrapped_line(ui: &mut Ui, label: &str, around: Around<'_>, add: impl FnOnce(&mut Ui)) {
    line(ui, label, around, |ui| {
        ui.horizontal_wrapped(add);
    });
}

fn quiet(ui: &mut Ui, text: Text, around: Around<'_>) {
    let text = egui::RichText::new(text.get(around.language)).color(around.theme.ink_quiet);
    ui.add(egui::Label::new(text).wrap());
    ui.add_space(space::M);
}

/// A button with a sign, and its meaning beside the pointer.
fn small(ui: &mut Ui, sign: &str, name: Text, around: Around<'_>) -> bool {
    let name = name.get(around.language);
    let button = egui::Button::new(egui::RichText::new(sign).color(around.theme.ink)).small();
    let answer = ui.push_id(name, |ui| ui.add(button)).inner;
    answer.widget_info(|| egui::WidgetInfo::labeled(Role::Button, true, name));
    answer.on_hover_text(name).clicked()
}

fn pick_field<'a>(
    ui: &mut Ui,
    id: &str,
    shown: &str,
    fields: impl Iterator<Item = &'a TitleFieldView>,
    language: Language,
) -> Option<String> {
    let mut picked = None;
    let list = ComboBox::from_id_salt(id)
        .selected_text(shown)
        .height(320.0)
        .show_ui(ui, |ui| {
            for field in fields {
                let label = field.label.get(language);
                if ui.selectable_label(label == shown, label).clicked() {
                    picked = Some(field.key.clone());
                }
            }
        });
    list.response.accessible_name(shown);
    picked
}

/// The rows as `sheet.title` reads them.
fn written(form: &TitleFormView) -> String {
    let rows = form.rows.iter().map(|row| {
        let cells = row
            .cells
            .iter()
            .map(|(key, width)| format!("{key} {width}"));
        let large = if row.large { " large" } else { "" };
        let beside = if row.beside { " beside" } else { "" };
        let cells = cells.collect::<Vec<_>>().join(", ");
        format!("{cells} @ {}{large}{beside}", row.height)
    });
    rows.collect::<Vec<_>>().join("; ")
}

/// The lines of one's own with another heading or text in one of them, as the command takes them.
fn with_line(view: &SheetView, (at, part): (usize, usize), text: &str) -> String {
    let mut lines = view.project.lines.clone();
    if lines.len() <= at {
        lines.resize(at + 1, <[String; 2]>::default());
    }
    if let Some(own) = lines.get_mut(at).and_then(|line| line.get_mut(part)) {
        // Both signs separate the entries.
        *own = if part == 0 {
            text.replace(':', " ")
        } else {
            text.to_owned()
        };
    }
    let lines = lines
        .iter()
        .map(|[heading, text]| [heading, text].map(|own| own.replace(';', ",")));
    let lines =
        lines.filter(|[heading, text]| !(heading.trim().is_empty() && text.trim().is_empty()));
    let lines = lines.map(|[heading, text]| format!("{heading}: {text}"));
    lines.collect::<Vec<_>>().join("; ")
}

fn with_address(view: &SheetView, at: usize, text: &str) -> String {
    let mut lines = view.address.clone();
    if lines.len() <= at {
        lines.resize(at + 1, String::new());
    }
    if let Some(own) = lines.get_mut(at) {
        *own = text.to_owned();
    }
    let lines = lines.iter().map(|line| line.replace(';', ","));
    lines.collect::<Vec<_>>().join("; ")
}

#[expect(clippy::cast_possible_truncation, reason = "a few hundred millimetres")]
fn single(value: f64) -> f32 {
    value as f32
}
