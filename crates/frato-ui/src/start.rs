//! What an empty drawing offers: four ways to begin, in the middle of the model. They go with the first part
//! or the first key and never take the keyboard, so nobody who types is held up by them.

use egui::{Align2, Area, Context, CursorIcon, Order, Rect, Role, Sense, Stroke, StrokeKind, Vec2};
use egui::{Ui, WidgetInfo, pos2, vec2};
use frato_command::{CommandSpec, Language, Text};

use crate::{
    icons::{self, Icon},
    snapshot::Snapshot,
    texts,
    theme::{self, Theme, size, space, stroke},
    widgets, window,
};

const CARD: Vec2 = vec2(300.0, 52.0);
const GAP: f32 = space::M;
const TITLE: f32 = 26.0;
const LANGUAGES: f32 = 24.0;

struct Start {
    command: &'static str,
    name: Text,
    tells: Text,
}

const STARTS: [Start; 4] = [
    Start {
        command: "beam.create",
        name: Text::new("Draw a beam", "Einen Balken zeichnen"),
        tells: Text::new(
            "Asks for start, length and section",
            "Fragt Anfang, Länge und Querschnitt",
        ),
    },
    Start {
        command: "wall.create",
        name: Text::new("Draw a wall", "Eine Wand zeichnen"),
        tells: Text::new(
            "With studs, sheets and openings",
            "Mit Ständern, Platten und Öffnungen",
        ),
    },
    Start {
        command: window::EXAMPLE,
        name: Text::new("Look at an example", "Ein Beispiel ansehen"),
        tells: Text::new(
            "The roof truss of the manual, to try things",
            "Der Binder aus dem Handbuch",
        ),
    },
    Start {
        command: window::LESSONS,
        name: Text::new("Practise", "Üben"),
        tells: Text::new(
            "Step by step to a first frame",
            "Schritt für Schritt zum ersten Rahmen",
        ),
    },
];

/// Returns the command that was clicked, which may be the one for the other language.
/// Nothing is shown where there is no room.
pub(crate) fn show(
    ctx: &Context,
    viewport: Rect,
    snapshot: &Snapshot,
    theme: &Theme,
    language: Language,
) -> Option<CommandSpec> {
    let starts = STARTS.iter();
    let starts: Vec<(&Start, &CommandSpec)> = starts
        .filter_map(|start| Some((start, snapshot.spec(start.command)?)))
        .collect();
    let count = f32::from(u8::try_from(starts.len()).unwrap_or(u8::MAX));
    let height = TITLE + count * (CARD.y + GAP);
    let has_room = viewport.width() >= CARD.x + 2.0 * space::XL && viewport.height() >= height;
    if starts.is_empty() || !has_room {
        return None;
    }
    let other = snapshot.spec(window::LANGUAGE);
    let other = other.filter(|_| viewport.height() >= height + LANGUAGES);
    let height = height + other.map_or(0.0, |_| LANGUAGES);
    let place = Align2::CENTER_CENTER.align_size_within_rect(vec2(CARD.x, height), viewport);
    let mut chosen = None;
    Area::new(egui::Id::unique("frato start"))
        .order(Order::Middle)
        .fixed_pos(place.min)
        .show(ctx, |ui| {
            ui.spacing_mut().item_spacing = vec2(0.0, GAP);
            let (title, _) = ui.allocate_exact_size(vec2(CARD.x, TITLE - GAP), Sense::hover());
            let font = theme::strong(theme::text::TITLE);
            let words = texts::HOW_TO_BEGIN.get(language);
            let align = Align2::CENTER_CENTER;
            // The axes of the model would run through the words.
            let ground = ui.painter().add(egui::Shape::Noop);
            let shown = widgets::text_in(ui.painter(), title, align, words, font, theme.ink);
            let shown = shown.expand2(vec2(space::M, space::HAIR));
            let shape = egui::Shape::rect_filled(shown, widgets::CORNER, theme.panel);
            ui.painter().set(ground, shape);
            for (start, spec) in starts {
                if card(ui, start, theme, language) {
                    chosen = Some(*spec);
                }
            }
            if let Some(other) = other
                && languages(ui, theme, language)
            {
                chosen = Some(*other);
            }
        });
    chosen
}

/// Both languages, the present one underlined, for whoever begins with the wrong one. Returns whether the other
/// one was clicked.
fn languages(ui: &mut Ui, theme: &Theme, language: Language) -> bool {
    let (row, _) = ui.allocate_exact_size(vec2(CARD.x, LANGUAGES), Sense::hover());
    let middle = row.center().x;
    let ground = Rect::from_center_size(row.center(), vec2(164.0, LANGUAGES));
    let painter = ui.painter();
    painter.rect_filled(ground, widgets::CORNER, theme.panel);
    let line = Stroke::new(stroke::LINE, theme.outline);
    painter.vline(middle, row.shrink(6.0).y_range(), line);
    let mut is_other = false;
    for (name, own, half) in [
        ("Deutsch", Language::German, ground.with_max_x(middle)),
        ("English", Language::English, ground.with_min_x(middle)),
    ] {
        let here = own == language;
        let response = ui.interact(half, ui.scope_id().with(name), Sense::CLICK);
        let (font, ink) = if here {
            (theme::strong(theme::text::BODY), theme.ink)
        } else if response.hovered() {
            (theme::body(), theme.ink)
        } else {
            (theme::body(), theme.ink_quiet)
        };
        let painter = ui.painter();
        let word = widgets::text_in(painter, half, Align2::CENTER_CENTER, name, font, ink);
        if here {
            let line = Stroke::new(stroke::ICON, theme.ink);
            painter.hline(word.x_range(), half.bottom() - 2.0, line);
        }
        response.widget_info(|| WidgetInfo::selected(Role::Button, true, here, name));
        is_other |= response.on_hover_cursor(CursorIcon::PointingHand).clicked() && !here;
    }
    is_other
}

fn card(ui: &mut Ui, start: &Start, theme: &Theme, language: Language) -> bool {
    // Not `Sense::click`: that could take the keyboard from the command line.
    let (rect, response) = ui.allocate_exact_size(CARD, Sense::CLICK);
    let painter = ui.painter();
    let (fill, line) = if response.hovered() {
        (theme.raised, theme.ink)
    } else {
        (theme.panel, theme.outline)
    };
    painter.rect_filled(rect, widgets::CORNER, fill);
    let line = Stroke::new(stroke::LINE, line);
    painter.rect_stroke(rect, widgets::CORNER, line, StrokeKind::Inside);
    let square = Rect::from_center_size(
        pos2(rect.left() + 28.0, rect.center().y),
        Vec2::splat(size::ICON * 1.4),
    );
    let icon = if start.command == window::EXAMPLE {
        Icon::House
    } else {
        Icon::of(start.command, "")
    };
    icons::paint(painter, square, icon, theme.ink);
    let words = rect
        .shrink2(vec2(0.0, space::S))
        .with_min_x(square.right() + space::L)
        .with_max_x(rect.right() - space::M);
    let (upper, lower) = words.split_top_bottom_at_fraction(0.52);
    let name = start.name.get(language);
    let font = theme::strong(theme::text::BODY);
    widgets::text_in(painter, upper, Align2::LEFT_CENTER, name, font, theme.ink);
    let (tells, ink) = (start.tells.get(language), theme.ink_quiet);
    let align = Align2::LEFT_CENTER;
    widgets::text_in(painter, lower, align, tells, theme::small(), ink);
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, name));
    response.on_hover_cursor(CursorIcon::PointingHand).clicked()
}
