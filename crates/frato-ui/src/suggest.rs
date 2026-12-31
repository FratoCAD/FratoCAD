//! Words offered at a text field while somebody types in it: the names of materials, the usual sections of the
//! material that is chosen, and the values that other parts have.

use std::collections::HashMap;

use egui::{Area, Frame, Margin, Order, Rect, Response, Role, Sense, Stroke, Ui, WidgetInfo, vec2};
use frato_command::{Language, MaterialView};

use crate::{
    theme::{self, Theme, size, space, stroke},
    widgets,
};

/// How many names are offered.
pub(crate) const MOST: usize = 8;

/// Where the offered words were drawn last time. A click on one of them takes the keyboard from the
/// field before the field can see it, so the place is known from the frame before.
#[derive(Clone, Default)]
struct Placed {
    rows: Vec<(Rect, String)>,
}

/// Where the words stand.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Side {
    Below,
    /// Left of the field, so that the fields below it can still be clicked.
    Left,
}

/// What came of the offer in this frame.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Offer {
    /// A word was taken: the text of the field is the new one, and the field keeps the keyboard.
    pub taken: bool,
}

/// The names of the materials that go with what was typed, the best first. A name that begins with the
/// text comes first, then one that has a word beginning with it, then one that has it somewhere. German
/// words stand first in the German program. A name that another row of a higher layer hides is left out.
pub(crate) fn names(
    materials: &[MaterialView],
    typed: &str,
    language: Language,
    most: usize,
) -> Vec<String> {
    let typed = typed.trim().to_lowercase();
    let mut found: Vec<(u8, String)> = Vec::new();
    for row in materials.iter().filter(|row| !row.hidden) {
        let (first, second) = match language {
            Language::German => (&row.name_de, &row.name),
            Language::English => (&row.name, &row.name_de),
        };
        // The names of the row first, then the other names that people type.
        let words = [first, second].into_iter().chain(&row.aliases);
        let best = words
            .filter(|word| !word.is_empty())
            .filter_map(|word| rank(word, &typed).map(|rank| (rank, word.clone())))
            .min_by_key(|(rank, _)| *rank);
        if let Some((rank, word)) = best
            && !found.iter().any(|(_, old)| old.eq_ignore_ascii_case(&word))
        {
            found.push((rank, word));
        }
    }
    found.sort_by_key(|(rank, _)| *rank);
    found.into_iter().take(most).map(|(_, word)| word).collect()
}

/// The values that go with what was typed, in the order of [`names`], and among equals the most frequent first. Each
/// stands there once. Nothing is offered if all that fits is there already.
pub(crate) fn used<'a>(
    values: impl Iterator<Item = &'a str>,
    typed: &str,
    most: usize,
) -> Vec<String> {
    let mut counts: HashMap<&str, usize> = HashMap::new();
    for value in values.map(str::trim).filter(|value| !value.is_empty()) {
        *counts.entry(value).or_default() += 1;
    }
    let (typed, wanted) = (typed.trim(), typed.trim().to_lowercase());
    let found = counts.into_iter();
    let found = found.filter_map(|(value, count)| Some((rank(value, &wanted)?, count, value)));
    let mut found: Vec<(u8, usize, &str)> = found.collect();
    if matches!(found[..], [(_, _, only)] if only == typed) {
        return Vec::new();
    }
    found.sort_unstable_by(|a, b| (a.0, b.1, a.2).cmp(&(b.0, a.1, b.2)));
    let words = found.into_iter().take(most);
    words.map(|(_, _, value)| value.to_owned()).collect()
}

fn rank(word: &str, typed: &str) -> Option<u8> {
    let word = word.to_lowercase();
    if typed.is_empty() || word.starts_with(typed) {
        return Some(0);
    }
    let separators = |c: char| !c.is_alphanumeric();
    if word.split(separators).any(|part| part.starts_with(typed)) {
        return Some(1);
    }
    word.contains(typed).then_some(2)
}

/// The usual sections of the material of this name, written as one types them. A name that no row has
/// offers none.
pub(crate) fn sections(materials: &[MaterialView], material: &str, typed: &str) -> Vec<String> {
    let material = material.trim();
    let row = materials.iter().find(|row| {
        let is = |word: &String| word.eq_ignore_ascii_case(material);
        !row.hidden && (is(&row.name) || is(&row.name_de) || row.aliases.iter().any(is))
    });
    let typed: String = typed.chars().filter(|c| !c.is_whitespace()).collect();
    let words = row.map_or("", |row| row.sections.as_str());
    words
        .split_whitespace()
        .filter(|section| section.starts_with(typed.as_str()))
        .map(str::to_owned)
        .take(MOST + 4)
        .collect()
}

/// Shows the words at the field while it has the keyboard, and takes the one that is clicked into the
/// text. The caller must not treat the loss of the keyboard in this frame as the end of the input if
/// [`Offer::taken`] is true.
pub(crate) fn show(
    ui: &mut Ui,
    field: &Response,
    text: &mut String,
    words: &[String],
    side: Side,
    theme: &Theme,
) -> Offer {
    let id = field.id.with("frato suggest");
    let placed: Placed = ui.data(|data| data.get_temp(id)).unwrap_or_default();
    let pressed = ui.input(|input| {
        input
            .pointer
            .primary_pressed()
            .then(|| input.pointer.interact_pos())
            .flatten()
    });
    let mut offer = Offer::default();
    if let Some(place) = pressed
        && let Some((_, word)) = placed.rows.iter().find(|(rect, _)| rect.contains(place))
    {
        word.clone_into(text);
        ui.memory_mut(|memory| memory.request_focus(field.id));
        offer.taken = true;
    }
    let open = (field.has_focus() || offer.taken) && !words.is_empty();
    if !open {
        ui.data_mut(|data| data.remove_temp::<Placed>(id));
        return offer;
    }
    let mut rows = Vec::new();
    let (corner, pivot) = match side {
        Side::Below => (
            field.rect.left_bottom() + vec2(0.0, 2.0),
            egui::Align2::LEFT_TOP,
        ),
        Side::Left => (
            field.rect.left_top() - vec2(space::S, 0.0),
            egui::Align2::RIGHT_TOP,
        ),
    };
    Area::new(id)
        .order(Order::Foreground)
        .pivot(pivot)
        .fixed_pos(corner)
        .fade_in(false)
        .show(ui.ctx(), |ui| {
            Frame::new()
                .fill(theme.panel)
                .stroke(Stroke::new(stroke::LINE, theme.outline))
                .corner_radius(widgets::CORNER)
                .inner_margin(Margin::same(1))
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                    ui.set_min_width(field.rect.width().max(150.0));
                    for word in words {
                        let (rect, response) = ui.allocate_exact_size(
                            vec2(ui.available_width(), size::TOOL),
                            Sense::hover(),
                        );
                        response
                            .widget_info(|| WidgetInfo::labeled(Role::Button, true, word.as_str()));
                        let painter = ui.painter_at(rect);
                        if response.hovered() {
                            painter.rect_filled(rect, 0, theme.raised);
                        }
                        let inside = rect.shrink2(vec2(space::M, 0.0));
                        let align = egui::Align2::LEFT_CENTER;
                        widgets::text_in(&painter, inside, align, word, theme::body(), theme.ink);
                        rows.push((rect, word.clone()));
                    }
                });
        });
    ui.data_mut(|data| data.insert_temp(id, Placed { rows }));
    offer
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(name: &str, name_de: &str, sections: &str) -> MaterialView {
        MaterialView {
            name: name.to_owned(),
            name_de: name_de.to_owned(),
            aliases: Vec::new(),
            layer: "own",
            kind: "solid",
            class: String::new(),
            density: 420.0,
            lambda: None,
            mu: String::new(),
            capacity: None,
            sd: String::new(),
            sections: sections.to_owned(),
            stock: String::new(),
            price: None,
            unit: None,
            colour: String::new(),
            grain: "timber",
            pattern: "timber",
            source: String::new(),
            source_de: String::new(),
            hidden: false,
        }
    }

    /// Hand-derived from the rows below. "l" begins "Lärche" (rank 0), is inside "Brettschichtholz GL24h"
    /// ("holz", rank 2) and is not in "Fichte" or in the hidden row; so Lärche comes first although
    /// the glulam row stands before it. "gl24" begins the word "GL24h" of the German glulam name (rank 1),
    /// and the English program offers the English name, which begins with "gl" (rank 0).
    #[test]
    fn names_come_best_match_first_in_the_language_of_the_program() {
        let mut hidden = row("Larch", "Lärche", "");
        hidden.hidden = true;
        let rows = vec![
            row("Glulam GL24h", "Brettschichtholz GL24h", ""),
            row("Spruce", "Fichte", ""),
            row("Larch", "Lärche", ""),
            hidden,
        ];
        let german = Language::German;
        assert_eq!(
            names(&rows, "l", german, 8),
            ["Lärche", "Brettschichtholz GL24h"]
        );
        assert_eq!(names(&rows, "gl24", german, 8), ["Brettschichtholz GL24h"]);
        assert_eq!(names(&rows, "gl", Language::English, 8), ["Glulam GL24h"]);
        // Nothing typed offers the first rows, at most as many as asked for.
        assert_eq!(
            names(&rows, "", german, 2),
            ["Brettschichtholz GL24h", "Fichte"]
        );
    }

    /// Three rafters, a purlin and two ridge purlins. "pf" begins "Pfette" (rank 0) and stands inside "Firstpfette"
    /// (rank 2); without a text the most frequent comes first.
    #[test]
    fn used_values_come_once_and_the_frequent_ones_first() {
        let all = [
            "Sparren",
            "Pfette",
            "Sparren",
            " ",
            "Firstpfette",
            "Sparren",
            "Firstpfette",
        ];
        let used = |typed: &str, most: usize| used(all.into_iter(), typed, most);
        assert_eq!(used("", 8), ["Sparren", "Firstpfette", "Pfette"]);
        assert_eq!(used("", 1), ["Sparren"]);
        assert_eq!(used("Pf", 8), ["Pfette", "Firstpfette"]);
        assert!(used("Sparren", 8).is_empty(), "it is there already");
        assert_eq!(used("sparren", 8), ["Sparren"]);
    }

    #[test]
    fn sections_are_those_of_the_chosen_material_that_begin_with_the_text() {
        let rows = vec![row("C24", "KVH", "60x120 60x140 80x160")];
        assert_eq!(sections(&rows, "kvh", "60"), ["60x120", "60x140"]);
        assert_eq!(sections(&rows, "C24", "80 x"), ["80x160"]);
        assert!(sections(&rows, "Unknown", "").is_empty());
    }
}
