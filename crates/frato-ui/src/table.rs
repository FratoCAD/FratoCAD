//! A table with a head to sort by, rows to choose with mouse and keyboard, and totals. It draws only
//! the rows in view and does not know what they stand for.

use std::cmp::Ordering;

use egui::{
    Align2, Color32, CursorIcon, EventFilter, FontId, Id, Key, Modifiers, Painter, Rect, Response,
    Role, Sense, Stroke, Ui, Vec2, WidgetInfo, pos2, vec2,
};
use frato_command::Language;

use crate::{
    icons::{self, Icon},
    texts,
    theme::{self, Theme, size, space, stroke},
    widgets::{self, Rows},
};

/// One table with its sorting and its place for the keyboard.
#[derive(Debug, Default)]
pub(crate) struct Grid {
    pub sort: Option<(String, bool)>,
    /// Which entry stands in which row.
    pub order: Vec<usize>,
    /// The row the arrow keys start from, and the other end of a range.
    pub cursor: usize,
    pub anchor: usize,
    pub rows: Rows,
    /// How far the columns are moved to the left, if they are wider than the place.
    shift: f32,
    /// The keyboard goes to the rows once they are drawn.
    take_focus: bool,
}

pub(crate) struct Column<'a> {
    pub key: &'a str,
    pub label: &'a str,
    pub unit: &'a str,
    pub least: f32,
    /// Share of the space left over.
    pub grow: f32,
    pub right: bool,
}

/// What somebody did in a table.
pub(crate) enum Act {
    /// To this row; with Shift from the anchor.
    Go {
        row: usize,
        extend: bool,
    },
    /// Adds the row to the selection or takes it out.
    Toggle(usize),
    /// To this row, and shows what it stands for in the model.
    Open(usize),
    /// Turns the switch of this row over, see [`SWITCH`].
    Switch(usize),
    All,
}

/// The key of a column that holds a switch.
pub(crate) const SWITCH: &str = "switch";

#[derive(Default)]
pub(crate) struct RowLook {
    pub selected: bool,
    /// Some of the elements behind the row are selected.
    pub partly: bool,
    pub quiet: bool,
    /// A sum of the rows above it.
    pub strong: bool,
    pub label: String,
    /// The whole text of a row that may be cut.
    pub hint: Option<String>,
}

pub(crate) const HEADER: f32 = 26.0;
/// Room for the scroll bar beside the rows.
const SCROLL_BAR: f32 = 10.0;
/// The line that moves the columns sideways.
pub(crate) const SIDEWAYS: f32 = 18.0;
/// How far one key moves them.
const KEY_STEP: f32 = 80.0;
/// The line with the totals.
pub(crate) const TOTALS: f32 = size::ROW + 2.0;

impl Column<'_> {
    pub fn align(&self) -> Align2 {
        if self.right {
            Align2::RIGHT_CENTER
        } else {
            Align2::LEFT_CENTER
        }
    }
}

/// How wide the columns are at least.
fn least(columns: &[Column<'_>]) -> f32 {
    columns.iter().map(|column| column.least).sum()
}

/// Where each column begins and ends, seen from the left edge of the place. What does not fit lies outside of it.
fn places(columns: &[Column<'_>], width: f32, shift: f32) -> Vec<(f32, f32)> {
    let grow: f32 = columns.iter().map(|column| column.grow).sum();
    let left_over = (width - least(columns)).max(0.0);
    let mut start = -shift;
    let places = columns.iter().map(|column| {
        let share = if grow > 0.0 { column.grow / grow } else { 0.0 };
        let end = start + column.least + left_over * share;
        let place = (start, end);
        start = end;
        place
    });
    places.collect()
}

impl Grid {
    /// Sorts the entries, unless they still stand right. Most changes of the model are only another
    /// selection.
    pub fn arrange(&mut self, count: usize, compare: impl Fn(usize, usize, &str) -> Ordering) {
        if self.order.len() != count {
            self.order = (0..count).collect();
        }
        let sort = self.sort.clone();
        let by = |a: &usize, b: &usize| {
            let order = match &sort {
                Some((key, false)) => compare(*a, *b, key),
                Some((key, true)) => compare(*b, *a, key),
                None => Ordering::Equal,
            };
            order.then(a.cmp(b))
        };
        if !self
            .order
            .is_sorted_by(|a, b| by(a, b) != Ordering::Greater)
        {
            self.order.sort_by(by);
        }
        let last = count.saturating_sub(1);
        self.cursor = self.cursor.min(last);
        self.anchor = self.anchor.min(last);
    }

    /// Moves the cursor and returns the rows that are chosen now.
    pub fn go(&mut self, row: usize, extend: bool) -> std::ops::RangeInclusive<usize> {
        if !extend {
            self.anchor = row;
        }
        self.cursor = row;
        self.rows.reveal(row);
        row.min(self.anchor)..=row.max(self.anchor)
    }

    /// Draws the headings. A click sorts by the column, a second one turns the order round, a third
    /// one goes back to the order of the model. Returns true if the order has to change.
    pub fn header(
        &mut self,
        ui: &mut Ui,
        columns: &[Column<'_>],
        theme: &Theme,
        language: Language,
    ) -> bool {
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), HEADER), Sense::hover());
        let before = self.sort.clone();
        let width = rect.width() - SCROLL_BAR;
        self.shift = self.shift.min(least(columns) - width).max(0.0);
        let seen = rect.with_max_x(rect.left() + width);
        for (column, (start, end)) in columns.iter().zip(places(columns, width, self.shift)) {
            let place = Rect::from_min_max(
                pos2(rect.left() + start, rect.top()),
                pos2(rect.left() + end, rect.bottom()),
            );
            let in_sight = place.intersect(seen);
            if in_sight.width() < 1.0 {
                continue;
            }
            let response = ui.interact(in_sight, ui.scope_id().with(column.key), Sense::CLICK);
            let sorted = self.sort.as_ref().filter(|(key, _)| key == column.key);
            let sorted = sorted.map(|(_, falling)| *falling);
            let painter = ui.painter_at(in_sight);
            if response.hovered() {
                painter.rect_filled(place, 0, theme.raised);
            }
            let mut inside = place.shrink2(vec2(space::M, 0.0));
            if let Some(falling) = sorted {
                let arrow = Rect::from_center_size(
                    pos2(inside.right() - 5.0, inside.center().y),
                    Vec2::splat(12.0),
                );
                let icon = if falling { Icon::Down } else { Icon::Up };
                icons::paint(&painter, arrow, icon, theme.ink);
                inside.max.x = arrow.left() - 2.0;
            }
            let text = if column.unit.is_empty() {
                column.label.to_owned()
            } else {
                format!("{} {}", column.label, column.unit)
            };
            let color = if sorted.is_some() {
                theme.ink
            } else {
                theme.ink_quiet
            };
            let font = theme::narrow(12.0);
            widgets::text_in(&painter, inside, column.align(), &text, font, color);
            response.widget_info(|| {
                let order = match sorted {
                    None => "",
                    Some(false) => texts::RISING.get(language),
                    Some(true) => texts::FALLING.get(language),
                };
                let label = format!("{} {order}", column.label);
                WidgetInfo::labeled(Role::ColumnHeader, true, label.trim())
            });
            if response.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                self.sort = match sorted {
                    None => Some((column.key.to_owned(), false)),
                    Some(false) => Some((column.key.to_owned(), true)),
                    Some(true) => None,
                };
                // Whoever sorts goes on in the list, also with the keyboard.
                self.take_focus = true;
            }
        }
        let line = Stroke::new(stroke::LINE, theme.line);
        ui.painter().hline(rect.x_range(), rect.bottom(), line);
        self.sort != before
    }

    fn keys(&self, ui: &Ui) -> Option<Act> {
        let last = self.order.len().checked_sub(1)?;
        let page = self.rows.page(size::ROW);
        ui.input_mut(|input| {
            if input.consume_key(Modifiers::COMMAND, Key::A) {
                return Some(Act::All);
            }
            let space = input.consume_key(Modifiers::COMMAND, Key::Space)
                || input.consume_key(Modifiers::NONE, Key::Space);
            if space {
                return Some(Act::Toggle(self.cursor));
            }
            if input.consume_key(Modifiers::NONE, Key::Enter) {
                return Some(Act::Open(self.cursor));
            }
            let targets = [
                (Key::ArrowDown, (self.cursor + 1).min(last)),
                (Key::ArrowUp, self.cursor.saturating_sub(1)),
                (Key::PageDown, (self.cursor + page).min(last)),
                (Key::PageUp, self.cursor.saturating_sub(page)),
                (Key::Home, 0),
                (Key::End, last),
            ];
            targets.into_iter().find_map(|(key, row)| {
                // With Shift first: without it, the plain key would match as well.
                let extend = input.consume_key(Modifiers::SHIFT, key);
                let pressed = extend || input.consume_key(Modifiers::NONE, key);
                pressed.then_some(Act::Go { row, extend })
            })
        })
    }
}

pub(crate) fn table_id(name: &str) -> Id {
    Id::unique(("frato list", name))
}

/// How the rows of a table are drawn and used.
pub(crate) struct TableView<'a> {
    pub name: &'a str,
    pub label: &'a str,
    pub columns: &'a [Column<'a>],
    /// Height kept free below the rows.
    pub footer: f32,
    pub theme: &'a Theme,
    pub language: Language,
}

/// Where the content of one cell goes.
pub(crate) struct CellPlace<'a> {
    painter: &'a Painter,
    pub rect: Rect,
    pub column: &'a Column<'a>,
    ink: Color32,
    font: FontId,
}

impl CellPlace<'_> {
    pub fn text(&self, text: &str) {
        let align = self.column.align();
        widgets::text_in(
            self.painter,
            self.rect,
            align,
            text,
            self.font.clone(),
            self.ink,
        );
    }

    /// The rest of the cell, from here to the right.
    pub fn from(&self, left: f32) -> Self {
        Self {
            rect: self.rect.with_min_x(left),
            font: self.font.clone(),
            ..*self
        }
    }

    /// This cell and all behind it, for words that need more room than one column has.
    pub fn to_the_end(&self) -> Self {
        let end = self.painter.clip_rect().right() - space::M;
        Self {
            rect: self.rect.with_max_x(end.max(self.rect.right())),
            font: self.font.clone(),
            ..*self
        }
    }

    /// A small square in a colour of the model, before a text.
    pub fn swatch(&self, colour: Color32) -> Rect {
        let centre = pos2(self.rect.left() + 7.0, self.rect.center().y);
        let square = Rect::from_center_size(centre, Vec2::splat(14.0));
        // The edge shows white on white and black on black.
        let edge = Stroke::new(stroke::LINE, self.ink.gamma_multiply(0.5));
        let inside = egui::StrokeKind::Inside;
        self.painter.rect(square, 2.0, colour, edge, inside);
        square
    }

    /// In the ink of the row, unless it has a colour of its own.
    pub fn icon(&self, centre: egui::Pos2, icon: Icon, color: Option<Color32>) -> Rect {
        let square = Rect::from_center_size(centre, Vec2::splat(15.0));
        icons::paint(self.painter, square, icon, color.unwrap_or(self.ink));
        square
    }
}

impl TableView<'_> {
    /// Draws the rows in view. The table has the keyboard as a whole, not row by row.
    pub fn show(
        &self,
        ui: &mut Ui,
        grid: &mut Grid,
        look: impl Fn(&Grid, usize) -> RowLook,
        cell: impl Fn(&Grid, usize, &CellPlace<'_>),
    ) -> Option<Act> {
        self.show_with(ui, grid, look, cell, (Sense::CLICK, |_, _| {}))
    }

    /// The same for rows that can do more than be chosen: `own` gets each row in sight as it was drawn.
    pub fn show_with(
        &self,
        ui: &mut Ui,
        grid: &mut Grid,
        look: impl Fn(&Grid, usize) -> RowLook,
        cell: impl Fn(&Grid, usize, &CellPlace<'_>),
        (sense, mut own): (Sense, impl FnMut(&Response, usize)),
    ) -> Option<Act> {
        let theme = self.theme;
        let id = table_id(self.name);
        let free = ui.available_rect_before_wrap();
        let width = free.width() - SCROLL_BAR;
        let is_wide = least(self.columns) > width + 0.5;
        let below = self.footer + if is_wide { SIDEWAYS } else { 0.0 };
        let area = free.with_max_y((free.bottom() - below).max(free.top()));
        let table = ui.interact(area, id, Sense::FOCUSABLE);
        table.widget_info(|| WidgetInfo::labeled(Role::Grid, true, self.label));
        if std::mem::take(&mut grid.take_focus) {
            table.request_focus();
        }
        let focused = table.has_focus();
        let mut act = None;
        if focused {
            let filter = EventFilter {
                vertical_arrows: true,
                horizontal_arrows: true,
                ..EventFilter::default()
            };
            ui.memory_mut(|memory| memory.set_focus_lock_filter(id, filter));
            act = grid.keys(ui);
            let pressed = |key| ui.input_mut(|input| input.consume_key(Modifiers::SHIFT, key));
            for (key, way) in [(Key::ArrowLeft, -KEY_STEP), (Key::ArrowRight, KEY_STEP)] {
                grid.shift += if pressed(key) { way } else { 0.0 };
            }
        }
        if is_wide {
            if ui.rect_contains_pointer(area) {
                grid.shift -= ui.input(|input| input.smooth_scroll_delta().x);
            }
            grid.shift = grid.shift.clamp(0.0, least(self.columns) - width);
            let line = area
                .with_min_y(area.bottom())
                .with_max_y(area.bottom() + SIDEWAYS);
            self.sideways(ui, line, &mut grid.shift);
        }
        let places = places(self.columns, width, grid.shift);
        let mut rows = std::mem::take(&mut grid.rows);
        let mut inner = ui.new_child(egui::UiBuilder::new().max_rect(area));
        inner.set_clip_rect(area.intersect(ui.clip_rect()));
        let count = grid.order.len();
        rows.show(&mut inner, self.name, size::ROW, count, |ui, row| {
            let desired = vec2(ui.available_width(), size::ROW);
            let (rect, response) = ui.allocate_exact_size(desired, sense);
            let look = look(grid, row);
            let painter = ui.painter_at(rect);
            if look.selected {
                widgets::selected_ground(&painter, rect, theme);
            } else {
                if response.hovered() {
                    painter.rect_filled(rect, 0, theme.raised);
                } else if look.strong {
                    painter.rect_filled(rect, 0, theme.ground);
                }
                if look.partly {
                    let bar = rect.with_max_x(rect.left() + 3.0);
                    painter.rect_filled(bar, 0, theme.selection_mark);
                }
                let line = Stroke::new(stroke::LINE, theme.line.gamma_multiply(0.6));
                painter.hline(rect.x_range(), rect.bottom() - 0.5, line);
            }
            if focused && row == grid.cursor {
                widgets::focus_frame(&painter, rect, theme);
            }
            for (column, (start, end)) in self.columns.iter().zip(&places) {
                if *end > 0.0 && *start < width {
                    let place = CellPlace {
                        painter: &painter,
                        rect: Rect::from_min_max(
                            pos2(rect.left() + start + space::M, rect.top()),
                            pos2(rect.left() + end - space::M, rect.bottom()),
                        ),
                        column,
                        font: if look.strong {
                            theme::strong(theme::text::BODY)
                        } else {
                            theme::body()
                        },
                        ink: if look.quiet {
                            theme.ink_quiet
                        } else {
                            theme.ink
                        },
                    };
                    cell(grid, row, &place);
                }
            }
            response
                .widget_info(|| WidgetInfo::selected(Role::Row, true, look.selected, &look.label));
            let response = match look.hint {
                Some(hint) => response.on_hover_text(hint),
                None => response,
            };
            if response.clicked() {
                let modifiers = ui.input(|input| input.modifiers);
                let at = response.interact_pointer_pos();
                let on_switch = at.is_some_and(|at| {
                    let mut columns = self.columns.iter().zip(&places);
                    columns.any(|(column, (start, end))| {
                        column.key == SWITCH && (*start..*end).contains(&(at.x - rect.left()))
                    })
                });
                act = Some(if on_switch {
                    Act::Switch(row)
                } else if response.double_clicked() && modifiers.is_none() {
                    Act::Open(row)
                } else if modifiers.command {
                    Act::Toggle(row)
                } else {
                    Act::Go {
                        row,
                        extend: modifiers.shift,
                    }
                });
                ui.memory_mut(|memory| memory.request_focus(id));
            }
            own(&response, row);
        });
        grid.rows = rows;
        ui.advance_cursor_after_rect(area.with_max_y(free.bottom() - self.footer));
        act
    }

    /// The line below the rows when the columns are wider than the place: it names those out of sight, and its bar
    /// moves them.
    fn sideways(&self, ui: &mut Ui, line: Rect, shift: &mut f32) {
        let theme = self.theme;
        let width = line.width() - SCROLL_BAR;
        let all = least(self.columns);
        let hidden = |is_out: &dyn Fn(f32, f32) -> bool| {
            let places = places(self.columns, width, *shift);
            let columns = self.columns.iter().zip(places);
            let out = columns.filter(|(_, (start, end))| is_out(*start, *end));
            let out = out.map(|(column, _)| column.label);
            out.collect::<Vec<_>>().join(", ")
        };
        let right = hidden(&|_, end| end > width + 1.0);
        let left = hidden(&|start, _| start < -1.0);
        let (words, names, end) = if right.is_empty() {
            (texts::MORE_LEFT, left, 0.0)
        } else {
            (texts::MORE_RIGHT, right, all - width)
        };
        let text = format!("{}: {names}", words.get(self.language));
        let (says, track) = line.split_left_right_at_fraction(0.6);
        let painter = ui.painter_at(line);
        painter.rect_filled(line, 0, theme.ground);
        let id = table_id(self.name);
        let button = ui.interact(says, id.with("more columns"), Sense::click());
        button.widget_info(|| WidgetInfo::labeled(Role::Button, true, &text));
        let ink = if button.hovered() {
            theme.ink
        } else {
            theme.ink_quiet
        };
        if button.has_focus() {
            widgets::focus_frame(&painter, says, theme);
        }
        let place = says.shrink2(vec2(space::M, 0.0));
        widgets::text_in(
            &painter,
            place,
            Align2::LEFT_CENTER,
            &text,
            theme::small(),
            ink,
        );
        let button = button.on_hover_text(&text);
        if button.on_hover_cursor(CursorIcon::PointingHand).clicked() {
            *shift = end;
        }

        let track = track.shrink2(vec2(space::S, 5.0));
        let bar = ui.interact(track, id.with("sideways"), Sense::click_and_drag());
        let handle = track.width() * width / all;
        let room = (track.width() - handle).max(1.0);
        if let Some(at) = bar.interact_pointer_pos()
            && (bar.dragged() || bar.clicked())
        {
            let start = (at.x - track.left() - handle / 2.0) / room;
            *shift = start.clamp(0.0, 1.0) * (all - width);
        }
        let start = track.left() + room * (*shift / (all - width).max(1.0)).clamp(0.0, 1.0);
        painter.rect_filled(track, 3.0, theme.raised);
        let handle = Rect::from_min_max(
            pos2(start, track.top()),
            pos2(start + handle, track.bottom()),
        );
        painter.rect_filled(handle, 3.0, theme.ink_quiet);
    }
}

/// The last line, below the rows. `sums` holds one text per column.
pub(crate) fn totals(
    ui: &mut Ui,
    grid: &Grid,
    sums: &[String],
    columns: &[Column<'_>],
    theme: &Theme,
) {
    let desired = vec2(ui.available_width(), TOTALS);
    let (rect, _) = ui.allocate_exact_size(desired, Sense::hover());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 0, theme.ground);
    let line = Stroke::new(stroke::LINE, theme.outline);
    painter.hline(rect.x_range(), rect.top() + 0.5, line);
    let places = places(columns, rect.width() - SCROLL_BAR, grid.shift);
    let cells = columns.iter().zip(sums).zip(places);
    for (order, ((column, text), (start, end))) in cells.enumerate() {
        let place = Rect::from_min_max(
            pos2(rect.left() + start + space::M, rect.top()),
            pos2(rect.left() + end - space::M, rect.bottom()),
        );
        let font = theme::strong(theme::text::BODY);
        if order == 0 {
            // The first column is often narrower than the word; the number beside it leaves room.
            let place = place.with_max_x(place.right() + 28.0);
            widgets::text_in(&painter, place, Align2::LEFT_CENTER, text, font, theme.ink);
        } else {
            widgets::text_in(&painter, place, column.align(), text, font, theme.ink);
        }
    }
}
