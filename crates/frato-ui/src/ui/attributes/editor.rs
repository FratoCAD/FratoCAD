//! The search and the two optional ends of a range. Keep a copy until Enter or Tab.
use super::{Focus, HEIGHT, Panel, Theme, focus_id, widgets};
use egui::{Id, Key, Ui};
use frato_command::{Language, Text};

pub(super) struct Editor {
    row: usize,
    saved: String,
}

impl Panel {
    pub(super) fn focus_editor(&self, ctx: &egui::Context) {
        let id = self
            .editor
            .as_ref()
            .map_or_else(focus_id, |e| focus_id().with(e.row));
        ctx.memory_mut(|m| m.request_focus(id));
    }

    pub(super) fn owns(&self, id: Id) -> bool {
        id == focus_id()
            || self
                .editor
                .as_ref()
                .is_some_and(|e| id == focus_id().with(e.row))
    }

    pub(super) fn fields(&self) -> usize {
        if self
            .preview
            .attributes
            .iter()
            .any(|a| a.key == self.active && a.measure)
        {
            3
        } else {
            1
        }
    }

    pub(super) fn filter(&mut self) {
        let query = self.search.trim().to_lowercase();
        self.matches.clear();
        self.matches
            .extend(self.preview.values.iter().enumerate().filter_map(|(i, v)| {
                (query.is_empty() || v.label.to_lowercase().contains(&query)).then_some(i)
            }));
        self.cursor = self.cursor.min(self.fields() + self.matches.len() - 1);
    }

    fn text(&self, row: usize) -> String {
        if row == 0 {
            return self.search.clone();
        }
        self.current
            .clause(&self.active)
            .map(|c| {
                if row == 1 {
                    c.bounds.from.clone()
                } else {
                    c.bounds.to.clone()
                }
            })
            .unwrap_or_default()
    }

    fn put(&mut self, row: usize, text: String) {
        if row == 0 {
            self.search = text;
            self.filter();
            self.values.reveal(0);
            return;
        }
        let Some(a) = self
            .preview
            .attributes
            .iter()
            .find(|a| a.key == self.active && a.measure)
        else {
            return;
        };
        let clauses = &mut self.current.clauses;
        let c = if let Some(i) = clauses.iter().position(|c| c.attribute.key == self.active) {
            clauses.get_mut(i)
        } else {
            clauses.push(super::Clause {
                attribute: a.clone(),
                ticks: Vec::new(),
                bounds: super::Bounds::default(),
            });
            clauses.last_mut()
        };
        if let Some(c) = c {
            if row == 1 {
                c.bounds.from = text
            } else {
                c.bounds.to = text
            }
        }
        clauses.retain(|c| !c.ticks.is_empty() || !c.bounds.blank());
        self.stamp = None;
    }

    pub(super) fn edit(&mut self, row: usize) {
        self.focus = Focus::Values;
        self.cursor = row;
        self.editor = Some(Editor {
            row,
            saved: self.text(row),
        });
    }

    pub(super) fn end_edit(&mut self, key: Key, shift: bool) {
        let Some(editor) = self.editor.take() else {
            return;
        };
        if key == Key::Escape {
            self.put(editor.row, editor.saved);
        } else if key == Key::Tab {
            let next = if shift {
                editor.row.saturating_sub(1)
            } else {
                editor.row + 1
            };
            self.cursor = next.min(self.fields() + self.matches.len() - 1);
            if next < self.fields() {
                self.edit(next);
            } else {
                self.values.reveal(0);
            }
        }
    }

    pub(super) fn show_fields(&mut self, ui: &mut Ui, theme: &Theme, lang: Language) {
        let names = [
            Text::new("Search", "Suche"),
            Text::new("From", "Von"),
            Text::new("To", "Bis"),
        ];
        for (row, name) in names.into_iter().take(self.fields()).enumerate() {
            let mut text = self.text(row);
            let id = focus_id().with(row);
            let response = ui
                .horizontal(|ui| {
                    let label = ui.add_sized([48.0, HEIGHT], egui::Label::new(name.get(lang)));
                    let field = egui::TextEdit::singleline(&mut text)
                        .id(id)
                        .char_limit(256)
                        .lock_focus(true)
                        .desired_width(ui.available_width());
                    ui.add(field).labelled_by(label.id)
                })
                .inner;
            let editing = self.editor.as_ref().is_some_and(|e| e.row == row);
            if (response.clicked() || response.gained_focus()) && !editing {
                self.edit(row);
            }
            if response.changed() {
                self.put(row, text);
                ui.ctx().request_repaint();
            }
            if !editing && self.focused && self.focus == Focus::Values && self.cursor == row {
                widgets::focus_frame(ui.painter(), response.rect.expand(1.0), theme);
            }
        }
    }
}
