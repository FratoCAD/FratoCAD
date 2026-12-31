use egui::{
    Align2, Area, Context, EventFilter, Id, Key, Modifiers, Order, Rect, Role, Sense, TextEdit, Ui,
    Vec2, WidgetInfo, pos2, vec2,
};
use frato_command::{CommandSpec, Language};

use crate::{
    dialogs, fit,
    icons::{self, Icon},
    input,
    prompt::{self, Prompt, Request},
    snapshot::Snapshot,
    texts,
    theme::{self, Theme, size, space},
    widgets::{self, Rows},
    window,
};

const ROW: f32 = 44.0;
const WIDTH: f32 = 600.0;

/// All commands in one searchable list, for whoever does not know the word yet.
#[derive(Debug, Default)]
pub(crate) struct Palette {
    pub open: bool,
    text: String,
    chosen: usize,
    rows: Rows,
}

/// What the palette offers for the typed words. Every word must fit the command somewhere.
fn matching(specs: &[CommandSpec], typed: &str, language: Language) -> Vec<CommandSpec> {
    let mut found: Vec<_> = specs
        .iter()
        .filter(|spec| spec.id != window::PALETTE)
        .copied()
        .collect();
    let mut terms = typed.split_whitespace();
    if let Some(first) = terms.next() {
        found = prompt::search(&found, first, language);
    }
    for term in terms {
        let also = prompt::search(&found, term, language);
        found.retain(|spec| also.iter().any(|other| other.id == spec.id));
    }
    // Several words may be one name that people have for a command, and that one goes first.
    let whole: Vec<&str> = typed.split_whitespace().collect();
    if whole.len() > 1 {
        let whole = whole.join(" ");
        let named = specs
            .iter()
            .filter(|spec| input::further_starts(spec, &whole));
        let named: Vec<CommandSpec> = named.copied().collect();
        found.retain(|spec| named.iter().all(|other| other.id != spec.id));
        found = [named, found].concat();
    }
    found
}

#[derive(Debug, Clone, Copy)]
pub(crate) enum StartWord {
    Bare,
    Variant(&'static str),
    Sheet(&'static str),
}

impl StartWord {
    fn label(self) -> Option<&'static str> {
        match self {
            Self::Bare => None,
            Self::Variant(word) | Self::Sheet(word) => Some(word),
        }
    }

    pub(crate) fn start(
        self,
        spec: CommandSpec,
        prompt: &mut Prompt,
        snapshot: &Snapshot,
        language: Language,
    ) -> Option<Request> {
        match self {
            Self::Bare => prompt.start(spec, snapshot),
            Self::Variant(word) => prompt.start_word(spec, word, snapshot, language),
            Self::Sheet(word) => prompt.start_sheet_word(spec, word, snapshot),
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct Hit {
    pub spec: CommandSpec,
    pub word: StartWord,
}

impl Hit {
    fn label(self, on_sheet: bool, language: Language) -> &'static str {
        if let StartWord::Variant(word) = self.word
            && on_sheet
            && input::plan_word(word).is_some_and(|(_, id)| id != self.spec.id)
        {
            return self.spec.label.get(language);
        }
        self.word.label().unwrap_or(self.spec.label.get(language))
    }

    fn shortcut(self, snapshot: &Snapshot, language: Language) -> Option<String> {
        let context = snapshot.context(language, None);
        let matches = |job: &crate::keys::Job| {
            if job.id() != self.spec.id || job.asks() {
                return false;
            }
            match self.word {
                StartWord::Bare => job.values().is_empty(),
                StartWord::Sheet(_) => false,
                StartWord::Variant(word) => {
                    let Some(typed) = job.typed(&snapshot.specs, language) else {
                        return false;
                    };
                    let read = |text| input::line(&snapshot.specs, text, &context).ok();
                    let (Some(expected), Some(actual)) = (read(word), read(&typed)) else {
                        return false;
                    };
                    actual.spec.id == expected.spec.id
                        && actual.way == expected.way
                        && actual.given.len() == expected.given.len()
                        && actual.given.iter().zip(&expected.given).all(|(a, b)| {
                            actual.slots.get(a.index) == expected.slots.get(b.index)
                                && a.value == b.value
                        })
                }
            }
        };
        snapshot.keys.shown_if(matches, language)
    }
}

fn hits(snapshot: &Snapshot, mut ranked: Vec<CommandSpec>, typed: &str) -> Vec<Hit> {
    let sheet = snapshot.has_plan.then(|| input::plan_word(typed)).flatten();
    let sheet = sheet.and_then(|(word, id)| Some((*snapshot.spec(id)?, word)));
    if let Some((spec, _)) = sheet {
        ranked.retain(|other| other.id != spec.id);
    }
    let ranked = ranked.into_iter().map(|spec| Hit {
        spec,
        word: input::variant(&spec, typed)
            .map_or(StartWord::Bare, |(word, _)| StartWord::Variant(word)),
    });
    sheet
        .into_iter()
        .map(|(spec, word)| Hit {
            spec,
            word: StartWord::Sheet(word),
        })
        .chain(ranked)
        .collect()
}

impl Palette {
    pub fn open(&mut self) {
        *self = Self {
            open: true,
            ..Self::default()
        };
    }

    pub fn show(
        &mut self,
        ctx: &Context,
        snapshot: &Snapshot,
        theme: &Theme,
        language: Language,
    ) -> Option<Hit> {
        if !self.open {
            return None;
        }
        let [down, up, page_down, page_up, entered] = [
            Key::ArrowDown,
            Key::ArrowUp,
            Key::PageDown,
            Key::PageUp,
            Key::Enter,
        ]
        .map(|key| ctx.input_mut(|input| input.consume_key(Modifiers::NONE, key)));
        let screen = ctx.content_rect();
        let top = screen.top() + fit::within(screen.height() * 0.12, 16.0, 90.0);
        let width = fit::up_to(WIDTH, screen.width() - 32.0);
        // From its left edge, as the messages are: the width can change by a hair with the place.
        let left = screen.center().x - width / 2.0 - theme::stroke::LINE;
        let area = Area::new(Id::unique("frato palette"))
            .order(Order::Foreground)
            .pivot(Align2::LEFT_TOP)
            .fixed_pos(pos2(left, top));
        let frame = egui::Frame::new()
            .fill(theme.panel)
            .stroke(egui::Stroke::new(theme::stroke::LINE, theme.outline))
            .corner_radius(widgets::CORNER);
        let modal = dialogs::modal("frato palette modal", theme)
            .area(area)
            .frame(frame);
        let shown = modal.show(ctx, |ui| {
            ui.set_width(width);
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            self.field(ui, theme, language);
            let ranked = matching(&snapshot.specs, &self.text, language);
            let found = hits(snapshot, ranked, &self.text);
            self.move_choice(found.len(), [down, up, page_down, page_up]);
            let mut picked = found.get(self.chosen).copied().filter(|_| entered);
            if found.is_empty() {
                ui.set_min_height(ROW * 2.5);
                widgets::empty_state(ui, texts::NO_MATCH.get(language), theme);
                return None;
            }
            let most = ((screen.bottom() - top - 80.0) / ROW)
                .floor()
                .clamp(1.0, 10.0);
            let count = f32::from(u8::try_from(found.len()).unwrap_or(u8::MAX));
            let height = most.min(count) * ROW;
            let chosen = self.chosen;
            ui.allocate_ui(vec2(ui.available_width(), height), |ui| {
                self.rows
                    .show(ui, "palette", ROW, found.len(), |ui, index| {
                        if let Some(hit) = found.get(index)
                            && row(ui, hit, snapshot, index == chosen, theme, language)
                        {
                            picked = Some(*hit);
                        }
                    });
            });
            picked
        });
        let started = shown
            .inner
            .filter(|hit| snapshot.blocked(&hit.spec).is_none());
        if started.is_some() || shown.should_close() {
            self.open = false;
        }
        started
    }

    /// Moves the choice within the list for the edited search text.
    fn move_choice(&mut self, count: usize, [down, up, page_down, page_up]: [bool; 4]) {
        let last = count.saturating_sub(1);
        let before = self.chosen;
        self.chosen = before.min(last);
        let page = self.rows.page(ROW);
        if down {
            self.chosen = if self.chosen == last {
                0
            } else {
                self.chosen + 1
            };
        }
        if up {
            self.chosen = self.chosen.checked_sub(1).unwrap_or(last);
        }
        if page_down {
            self.chosen = (self.chosen + page).min(last);
        }
        if page_up {
            self.chosen = self.chosen.saturating_sub(page);
        }
        if self.chosen != before {
            self.rows.reveal(self.chosen);
        }
    }

    fn field(&mut self, ui: &mut Ui, theme: &Theme, language: Language) {
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 46.0), Sense::hover());
        let lens = Rect::from_center_size(
            pos2(rect.left() + 24.0, rect.center().y),
            Vec2::splat(size::ICON),
        );
        icons::paint(ui.painter(), lens, Icon::Search, theme.ink_quiet);
        let inside = rect
            .with_min_x(lens.right() + space::M)
            .with_max_x(rect.right() - space::L)
            .shrink2(vec2(0.0, 8.0));
        let hint = texts::PALETTE_HINT.get(language);
        let field = TextEdit::singleline(&mut self.text)
            .font(egui::FontId::proportional(theme::text::INPUT))
            .text_color(theme.ink)
            .hint_text(egui::RichText::new(hint).color(theme.ink_quiet))
            .frame(egui::Frame::NONE)
            .margin(egui::Margin::ZERO)
            .min_size(inside.size())
            .align(Align2::LEFT_CENTER)
            .char_limit(200)
            .return_key(None)
            .event_filter(EventFilter {
                horizontal_arrows: true,
                vertical_arrows: true,
                ..EventFilter::default()
            });
        let field = field.desired_width(f32::INFINITY);
        let builder = egui::UiBuilder::new().max_rect(inside);
        let shown = ui.scope_builder(builder, |ui| ui.add(field));
        let response = shown.inner.accessible_name(hint);
        if response.changed() {
            self.chosen = 0;
            self.rows.reveal(0);
        }
        if !response.has_focus() {
            response.request_focus();
        }
        ui.painter().hline(
            rect.x_range(),
            rect.bottom(),
            egui::Stroke::new(theme::stroke::LINE, theme.line),
        );
    }
}

fn row(
    ui: &mut Ui,
    hit: &Hit,
    snapshot: &Snapshot,
    chosen: bool,
    theme: &Theme,
    language: Language,
) -> bool {
    let spec = &hit.spec;
    let blocked = snapshot.blocked(spec);
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), ROW), Sense::CLICK);
    let painter = ui.painter_at(rect);
    if chosen {
        widgets::selected_ground(&painter, rect, theme);
    } else if response.hovered() {
        painter.rect_filled(rect, 0, theme.raised);
    }
    let ink = if blocked.is_some() {
        theme.ink_quiet
    } else {
        theme.ink
    };
    let word = spec.word.get(language);
    let square = Rect::from_center_size(
        pos2(rect.left() + 24.0, rect.center().y),
        Vec2::splat(size::ICON),
    );
    icons::paint(&painter, square, Icon::of(spec.id, word), ink);

    // The words stand in one column, whether there are keys beside them or not.
    let keys = rect
        .with_max_x(rect.right() - space::L)
        .with_min_x(rect.right() - 126.0);
    if let Some(shortcut) = hit.shortcut(snapshot, language) {
        let (font, color) = (theme::small(), theme.ink_quiet);
        widgets::text_in(&painter, keys, Align2::RIGHT_CENTER, &shortcut, font, color);
    }
    let words = rect.with_max_x(keys.left()).with_min_x(keys.left() - 96.0);
    widgets::text_in(
        &painter,
        words,
        Align2::LEFT_CENTER,
        word,
        theme::body(),
        ink,
    );

    let main = rect
        .with_min_x(square.right() + space::L)
        .with_max_x(words.left() - space::L);
    let label = hit.label(snapshot.has_plan, language);
    widgets::text_in(
        &painter,
        main.with_max_y(rect.center().y + 1.0),
        Align2::LEFT_BOTTOM,
        label,
        theme::strong(theme::text::BODY),
        ink,
    );
    let below = match blocked {
        Some(reason) => format!("{} {}", texts::NOT_NOW.get(language), reason.get(language)),
        None => texts::in_quotes(spec.help.get(language), language),
    };
    widgets::text_in(
        &painter,
        main.with_min_y(rect.center().y + 2.0),
        Align2::LEFT_TOP,
        &below,
        theme::small(),
        theme.ink_quiet,
    );
    response.widget_info(|| {
        WidgetInfo::selected(Role::ListBoxOption, blocked.is_none(), chosen, label)
    });
    response.clicked()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    fn started(
        prompt: &Prompt,
        request: Option<Request>,
        snapshot: &Snapshot,
    ) -> Option<(&'static str, Option<&'static str>, Value)> {
        if let Some(request) = request {
            return Some((request.id, None, request.params));
        }
        let run = prompt.run.as_ref()?;
        Some((
            run.spec.id,
            run.current().map(|question| question.param.name),
            prompt.answers(snapshot),
        ))
    }

    #[test]
    fn the_line_and_search_words() {
        let mut snapshot = Snapshot::default();
        snapshot.specs.extend(frato_session::SPECS.iter().copied());
        snapshot.specs.extend(window::COMMANDS);
        let words = input::FURTHER
            .iter()
            .filter_map(|&(word, meaning)| {
                let (id, value) = meaning.split_once(' ')?;
                Some((word, Some((id, value.split_once('=')?))))
            })
            .chain(input::ON_PLAN.iter().map(|(word, _)| (*word, None)))
            .chain([
                ("innenw", None),
                ("measure angle", None),
                ("maß nehmen", None),
                ("order   list", Some(("list.export", ("layout", "order")))),
                ("sawn", None),
            ]);
        for (word, variant_of) in words {
            for language in [Language::German, Language::English] {
                for on_sheet in [false, true] {
                    snapshot.has_plan = on_sheet;
                    let mut line = Prompt::default();
                    line.text.push_str(word);
                    let request = line.submit(&snapshot, language);
                    let below = started(&line, request, &snapshot);
                    let ranked = matching(&snapshot.specs, word, language);
                    let order: Vec<_> = ranked.iter().map(|spec| spec.id).collect();
                    let found = hits(&snapshot, ranked, word);
                    let mut palette = Prompt::default();
                    let request = found.first().and_then(|hit| {
                        hit.word.start(hit.spec, &mut palette, &snapshot, language)
                    });
                    let above = started(&palette, request, &snapshot);
                    println!(
                        "WORDS\t{word}\t{language:?}\t{on_sheet}\t{below:?}\t{above:?}\t{}",
                        order.join(" ")
                    );
                    let sheet = on_sheet
                        .then(|| input::ON_PLAN.iter().find(|(own, _)| *own == word))
                        .flatten();
                    let exact = sheet.map(|(_, id)| *id).or(variant_of.map(|(id, _)| id));
                    if let Some(id) = exact {
                        let hit = found.first().expect("the exact name is offered");
                        assert_eq!(hit.spec.id, id, "{word} {language:?} sheet={on_sheet}");
                        assert_eq!(below, above, "{word} {language:?} sheet={on_sheet}");
                        assert!(hit.word.label().is_some(), "{word}");
                    }
                    if sheet.is_none()
                        && let Some((id, (name, value))) = variant_of
                    {
                        let spec = snapshot.spec(id).unwrap();
                        let kind = spec
                            .params
                            .iter()
                            .find(|param| param.name == name)
                            .unwrap()
                            .kind;
                        let expected =
                            input::value(kind, value, &snapshot.context(language, None)).unwrap();
                        for start in [&below, &above] {
                            let (started_id, _, params) = start.as_ref().expect(word);
                            assert_eq!(
                                (*started_id, &params[name]),
                                (id, &expected),
                                "{word}: {name}"
                            );
                        }
                    }
                    if let Some(id) = match (word, language) {
                        ("innenw", _) => Some("wall.create"),
                        ("sawn", Language::English) => Some("beam.create"),
                        _ => None,
                    } {
                        let hit = found
                            .iter()
                            .find(|hit| hit.spec.id == id)
                            .expect("a partial or help hit");
                        assert!(
                            matches!(hit.word, StartWord::Bare),
                            "{word}: {:?}",
                            hit.word
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn a_search_row_shows_only_a_key_for_the_same_variant() {
        let mut snapshot = Snapshot::default();
        snapshot.specs.extend(frato_session::SPECS.iter().copied());
        let language = Language::English;
        let mut choice = crate::keys::KeyChoice::default();
        for (binding, expected) in [
            (None, None),
            (Some("modify.roll angle=180"), Some("Shift+O")),
        ] {
            if let Some(binding) = binding {
                choice.own.insert("Shift+O".into(), Some(binding.into()));
            }
            snapshot.set_keys(choice.clone());
            for (query, expected) in [("wenden", expected), ("fersenversatz", Some("V F"))] {
                let ranked = matching(&snapshot.specs, query, language);
                let found = hits(&snapshot, ranked, query);
                assert_eq!(
                    found[0].shortcut(&snapshot, language).as_deref(),
                    expected,
                    "{query}"
                );
            }
        }
        snapshot.has_plan = true;
        let ranked = matching(&snapshot.specs, "masskette", language);
        let found = hits(&snapshot, ranked, "masskette");
        assert_eq!(found[0].label(true, language), "maßkette");
        let model = found
            .iter()
            .find(|hit| hit.spec.id == "aid.dimension")
            .unwrap();
        assert_eq!(model.label(true, language), model.spec.label.en);
    }

    /// Whoever types the word for the ground plan finds printing it first, and right below keeping it.
    #[test]
    fn a_ground_plan_is_offered_to_print_and_to_keep() {
        for (typed, language) in [
            ("grundriss", Language::German),
            ("groundplan", Language::English),
            ("ground plan", Language::English),
            ("raumplan", Language::German),
        ] {
            let found = matching(&frato_session::SPECS, typed, language);
            let ids: Vec<&str> = found.iter().take(2).map(|spec| spec.id).collect();
            assert_eq!(ids, ["sheet.ground_plan", "drawing.ground_plan"], "{typed}");
        }
    }

    /// What somebody typed here and found nothing, or not what they meant. The command they meant has to
    /// be the first. Whoever misses another word adds a line, and the word in `input/words.rs`.
    #[test]
    fn words_that_people_missed_lead_to_what_they_meant() {
        let specs = [&frato_session::SPECS[..], &window::COMMANDS].concat();
        let (german, english) = (Language::German, Language::English);
        for (typed, language, meant) in [
            ("anzeigen", german, "edit.show"),
            ("alles anzeigen", german, "window.show_all"),
            ("umbenennen", german, "edit.attributes"),
            ("wählen nach attribut", german, "window.attributes"),
            ("wählen nach eigenschaften", german, "window.attributes"),
            ("nach eigenschaften", german, "window.attributes"),
            ("select by attribute", english, "window.attributes"),
            ("select by properties", english, "window.attributes"),
            ("by properties", english, "window.attributes"),
            ("gruppieren", german, "edit.join"),
            ("ablängen", german, "modify.length"),
            ("abbund", german, "file.export_btlx"),
            ("grundriss", german, "sheet.ground_plan"),
            ("plan behalten", german, "drawing.keep"),
            ("Dachneigung", german, "roof.edit"),
            ("anzeigen", english, "edit.show"),
            ("rename", english, "edit.attributes"),
            ("collision", english, "model.check"),
            ("anfasen", german, "joint.chamfer"),
            ("kante brechen", german, "joint.chamfer"),
            ("break edges", english, "joint.chamfer"),
            ("nut und feder", german, "joint.tongue"),
            ("tongue and groove", english, "joint.tongue"),
            ("eckverbindung", german, "joint.half_lap"),
            ("ecküberblattung", german, "joint.half_lap"),
            ("corner joint", english, "joint.half_lap"),
            ("stoßen", german, "joint.splice"),
            ("umlegen", german, "modify.roll"),
            ("turn over", english, "modify.roll"),
            ("schräge platte", german, "panel.rectangle"),
            ("bis zur fläche", german, "modify.reach"),
            ("up to face", english, "modify.reach"),
            ("steghölzer", german, "beam.create"),
            ("blocking", english, "beam.create"),
            ("pinsel", german, "edit.inherit"),
            ("eigenschaften übernehmen", german, "edit.inherit"),
            ("match properties", english, "edit.inherit"),
            ("etikett", german, "view.labels"),
            ("formel", german, "list.layout"),
            ("formula", english, "list.layout"),
            ("binder", german, "assembly.create"),
            ("truss", english, "assembly.create"),
            ("nummernkreis", german, "list.assign"),
            ("number range", english, "list.assign"),
            ("füllen", german, "field.set"),
            ("fuellen", german, "field.set"),
            ("fill", english, "field.set"),
            ("bohrungen", german, "joint.drill"),
            ("bores", english, "joint.drill"),
            ("obj", german, "file.export_mesh"),
        ] {
            let found = matching(&specs, typed, language);
            let first = found.first().map(|spec| spec.id);
            assert_eq!(first, Some(meant), "{typed}");
        }
        // A word with two meanings offers the other command as well.
        for (typed, language, also) in [
            ("dachneigung", german, "measure.angle"),
            ("roof pitch", english, "measure.angle"),
            ("bohrungen", german, "fastener.create"),
            ("bores", english, "fastener.crossings"),
            ("flach", german, "modify.roll"),
            ("flach legen", german, "modify.roll"),
            ("flip", english, "modify.roll"),
        ] {
            let found = matching(&specs, typed, language);
            assert!(found.iter().any(|spec| spec.id == also), "{typed}");
        }
    }
}
