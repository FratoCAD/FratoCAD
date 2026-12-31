//! The bar beside a plan: a button for everything that somebody can put on it. A button types the word of its command,
//! so the bar, the command line and the search all lead to the same place.

use egui::{
    CursorIcon, Popup, Rect, Response, Role, ScrollArea, Sense, Ui, WidgetInfo, pos2, vec2,
};
use frato_command::{DrawnSheet, DrawnView, Text};
use serde_json::Value;

use super::{Act, Around, Board, Place};
use crate::icons::{self, Icon};
use crate::input::FURTHER;
use crate::theme::{self, size, space, stroke};
use crate::widgets;

/// How wide the bar is with words, and with icons alone beside a plan that is narrower than this.
const WIDE: f32 = 128.0;
const NARROW: f32 = size::BUTTON + 2.0 * space::S;
const LEAST: f32 = 720.0;

struct Tool {
    label: Text,
    icon: Icon,
    /// One of the [`FURTHER`] words.
    word: &'static str,
}

const fn tool(en: &'static str, de: &'static str, icon: Icon, word: &'static str) -> Tool {
    Tool {
        label: Text::new(en, de),
        icon,
        word,
    }
}

const TOOLS: [Tool; 14] = [
    tool("Line", "Linie", Icon::LineOnDrawing, "linie"),
    tool("Arrow", "Pfeil", Icon::ArrowOnDrawing, "pfeil"),
    tool("Rectangle", "Rechteck", Icon::ShapeOnDrawing, "rechteck"),
    tool("Circle", "Kreis", Icon::CircleOnDrawing, "kreis"),
    tool("Arc", "Bogen", Icon::ArcOnDrawing, "bogen"),
    tool("Cloud", "Wolke", Icon::CloudOnDrawing, "wolke"),
    tool("Face", "Fläche", Icon::AreaOnDrawing, "schraffur"),
    tool("Text", "Text", Icon::TextOnDrawing, "text"),
    tool("Note", "Hinweis", Icon::NoteOnDrawing, "hinweis"),
    tool("Height", "Höhenkote", Icon::HeightOnDrawing, "höhenkote"),
    tool("North", "Nordpfeil", Icon::SignOnDrawing, "nordpfeil"),
    tool(
        "Scale bar",
        "Maßstabsleiste",
        Icon::BarOnDrawing,
        "maßstabsleiste",
    ),
    tool("Bolt", "Bolzen", Icon::BoltOnDrawing, "bolzenzeichen"),
    tool("Picture", "Bild", Icon::PictureOnDrawing, "bild einfügen"),
];

const SYMBOL: Text = Text::new("Symbol", "Symbol");
const NO_SYMBOL: Text = Text::new(
    "No symbol is kept yet. Choose what you drew on a plan and click “Keep as a symbol”.",
    "Noch ist kein Symbol gemerkt. Wähl Gezeichnetes auf einem Plan und klick „Als Symbol merken“.",
);
/// Its place among the buttons.
const AT_SYMBOL: usize = TOOLS.len();

/// The command that a word stands for, and the value it says as well.
fn meaning(word: &str) -> Option<(&'static str, Option<(&'static str, &'static str)>)> {
    let (_, meaning) = FURTHER.iter().find(|(own, _)| *own == word)?;
    Some(match meaning.split_once(' ') {
        Some((id, value)) => (id, value.split_once('=')),
        None => (*meaning, None),
    })
}

/// Whether a command puts something on a plan that can stand on the sheet as well as in a view.
pub(crate) fn is_drawn(id: &str) -> bool {
    matches!(
        id,
        "drawing.line"
            | "drawing.shape"
            | "drawing.area"
            | "drawing.text"
            | "drawing.note"
            | "drawing.sign"
            | "drawing.picture"
            | "drawing.symbol_put"
    )
}

/// The sheet as a view of its own: a point of it is its place on the paper.
pub(super) fn sheet_view(sheet: &DrawnSheet) -> DrawnView {
    DrawnView {
        scale: 1.0,
        high: sheet.size,
        right: [1.0, 0.0, 0.0],
        up: [0.0, 1.0, 0.0],
        ..DrawnView::default()
    }
}

/// The nearest place that is whole millimetres of the paper away from `from`, or from the origin of the view. A little
/// off the straight way from there it stays level or plumb.
pub(super) fn on_grid(view: &DrawnView, at: Place, from: Option<Place>, reach: f64) -> Place {
    let base = from.unwrap_or_else(|| view.to_paper([0.0; 3]));
    let ([x, y], [base_x, base_y]) = (at, base);
    let own = |value: f64, base: f64| {
        let way = value - base;
        let is_level = from.is_some() && way.abs() < reach;
        if is_level { base } else { base + way.round() }
    };
    [own(x, base_x), own(y, base_y)]
}

impl Board {
    /// Which command runs that puts something on the plan, and what it was told.
    pub fn begun(&mut self, begun: Option<(&'static str, Value)>) {
        self.begun = begun;
    }

    /// Which button stays pressed.
    fn tool(&self) -> Option<usize> {
        let (id, params) = self.begun.as_ref()?;
        if *id == "drawing.symbol_put" {
            return Some(AT_SYMBOL);
        }
        let fits = |says: bool| {
            TOOLS.iter().position(|tool| {
                let Some((own, said)) = meaning(tool.word) else {
                    return false;
                };
                let is_said = said.is_none_or(|(name, key)| {
                    params.get(name).and_then(Value::as_str) == Some(key)
                });
                own == *id && said.is_some() == says && is_said
            })
        };
        fits(true).or_else(|| fits(false))
    }

    /// Room for the plan and, at its left, for the bar.
    pub fn beside_bar(place: Rect) -> (Rect, Rect) {
        let width = if place.width() < LEAST { NARROW } else { WIDE };
        place.split_left_right_at_x(place.left() + width.min(place.width() / 2.0))
    }

    /// Draws the bar.
    pub fn bar(&self, ui: &mut Ui, symbols: &[String], around: Around<'_>) -> Vec<Act> {
        let Around { theme, language } = around;
        let whole = ui.max_rect();
        let painter = ui.painter().with_clip_rect(whole);
        painter.rect_filled(whole, 0, theme.panel);
        let edge = egui::Stroke::new(stroke::LINE, theme.line);
        painter.vline(whole.right() - 0.5, whole.y_range(), edge);
        let is_wide = whole.width() >= WIDE;
        let now = self.tool();
        let mut acts = Vec::new();
        ScrollArea::vertical()
            .id_salt("tools of a plan")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                ui.add_space(space::S);
                let tools = TOOLS
                    .iter()
                    .map(|tool| (tool.label, tool.icon, Some(tool.word)));
                let symbol = (SYMBOL, Icon::SymbolOnDrawing, None);
                let is_of_part = self.is_of_part();
                let tools = tools.chain([symbol]).enumerate();
                let tools = tools.filter(|(_, (_, _, word))| {
                    let is_height = || {
                        word.is_some_and(|word| {
                            meaning(word).is_some_and(|(id, _)| id == "drawing.level")
                        })
                    };
                    !(is_of_part && is_height())
                });
                for (index, (label, icon, word)) in tools {
                    let label = label.get(language);
                    let wanted = vec2(ui.available_width() - 1.0, size::BUTTON);
                    let (rect, response) = ui.allocate_exact_size(wanted, Sense::click());
                    let is_on = now == Some(index);
                    let painter = ui.painter();
                    if is_on {
                        widgets::selected_ground(painter, rect, theme);
                    } else if response.hovered() {
                        painter.rect_filled(rect, 0, theme.raised);
                    }
                    if response.has_focus() {
                        widgets::focus_frame(painter, rect, theme);
                    }
                    let middle = pos2(rect.left() + NARROW / 2.0, rect.center().y);
                    let square = Rect::from_center_size(middle, vec2(size::ICON, size::ICON));
                    icons::paint(painter, square, icon, theme.ink);
                    if is_wide {
                        let room = rect.with_min_x(rect.left() + NARROW);
                        let align = egui::Align2::LEFT_CENTER;
                        widgets::text_in(painter, room, align, label, theme::body(), theme.ink);
                    }
                    let role = Role::Button;
                    response.widget_info(|| WidgetInfo::selected(role, true, is_on, label));
                    let response = response.on_hover_cursor(CursorIcon::PointingHand);
                    let response = if is_wide {
                        response
                    } else {
                        response.on_hover_text(label)
                    };
                    if response.clicked() && is_on {
                        acts.push(Act::Leave);
                    } else if let Some(word) = word {
                        acts.extend(response.clicked().then_some(Act::Tool(word)));
                    } else if symbols.is_empty() {
                        acts.extend(response.clicked().then_some(Act::Say(NO_SYMBOL.into())));
                    } else if !is_on {
                        acts.extend(choose_symbol(&response, symbols, around).map(Act::Symbol));
                    }
                }
            });
        acts
    }
}

/// The kept symbols beside their button.
fn choose_symbol(
    button: &Response,
    symbols: &[String],
    Around { theme, .. }: Around<'_>,
) -> Option<String> {
    let answer = Popup::menu(button).show(|ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        let mut clicked = None;
        let rows = ScrollArea::vertical().max_height(12.0 * size::BUTTON);
        rows.show(ui, |ui| {
            for name in symbols {
                let wanted = vec2(230.0, size::BUTTON);
                let (rect, response) = ui.allocate_exact_size(wanted, Sense::click());
                let painter = ui.painter();
                if response.hovered() {
                    painter.rect_filled(rect, widgets::CORNER, theme.raised);
                }
                if response.has_focus() {
                    widgets::focus_frame(painter, rect, theme);
                }
                let room = rect.shrink2(vec2(space::M, 0.0));
                let align = egui::Align2::LEFT_CENTER;
                widgets::text_in(painter, room, align, name, theme::body(), theme.ink);
                response.widget_info(|| WidgetInfo::labeled(Role::Button, true, name));
                if response.clicked() {
                    clicked = Some(name.clone());
                    ui.close();
                }
            }
        });
        clicked
    });
    answer?.inner
}
