//! What the view says about itself, for whoever does not see why it looks or works as it does: for a moment
//! the name of the way in which the model is shown, and as long as they last a work plane and a section.

use egui::{Color32, FontId, Painter, Pos2, Rect, Stroke, StrokeKind, vec2};
use frato_command::{CommandSpec, Language, Text};
use frato_ui::theme::Theme;
use frato_viewport::{DisplayMode, Scene, Section, ViewportState};

use crate::views;

/// How long the name of the mode can be read, in seconds, and how long it takes to go.
const SHOWN: f64 = 2.0;
const FADES: f64 = 0.4;

/// How long it can be read where the colours are, in seconds.
const PAINTED: f64 = 6.0;

/// The names of the ways to show the model, since when they are seen.
#[derive(Debug, Default)]
pub struct Signs {
    since: Option<f64>,
    /// The keys of [`ENDS`] that are valid now.
    pub keys: [Option<String>; 2],
    /// The key that leads to the colours, if there is one now.
    pub colour_key: Option<String>,
    /// Since when it says where the colours of parts can be seen.
    painted: Option<f64>,
}

/// The commands that end the work plane and the section.
pub const ENDS: [&str; 2] = ["view.plane_off", "view.section_off"];

impl Signs {
    /// Somebody has chosen a way to show the model.
    pub fn say_mode(&mut self, now: f64) {
        self.since = Some(now);
        self.painted = None;
    }

    /// A part was given a colour while the model is shown in a way that has none.
    pub fn say_colour(&mut self, now: f64) {
        self.painted = Some(now);
    }

    pub fn draw(
        &mut self,
        ui: &egui::Ui,
        rect: Rect,
        (viewport, scene): (&ViewportState, &Scene),
        theme: &Theme,
        language: Language,
    ) {
        let painter = ui.painter_at(rect);
        let mut at = rect.left_top() + vec2(12.0, 12.0);
        let on = [viewport.input.plane.is_some(), scene.section().is_some()];
        let is_box = scene.section().is_some_and(Section::is_box);
        let cut = if is_box { BOX } else { SECTION };
        let ends = ENDS.iter().zip(&self.keys);
        for ((on, what), (ends, keys)) in on.into_iter().zip([PLANE, cut]).zip(ends) {
            if on {
                let line = lasting(what, views::spec(ends), keys.as_deref(), language);
                at.y = lasts(&painter, at, &line, theme) + 6.0;
            }
        }
        let now = ui.input(|input| input.time);
        if let Some(age) = self.painted.map(|since| now - since) {
            if (0.0..PAINTED).contains(&age) {
                ui.ctx().request_repaint_after_secs((PAINTED - age) as f32);
                let line = where_colours_are(self.colour_key.as_deref(), language);
                at.y = lasts(&painter, at, &line, theme) + 6.0;
            } else {
                self.painted = None;
            }
        }
        let Some(age) = self.since.map(|since| now - since) else {
            return;
        };
        if !(0.0..SHOWN + FADES).contains(&age) {
            self.since = None;
            return;
        }
        let wait = if age < SHOWN { SHOWN - age } else { 0.0 };
        ui.ctx().request_repaint_after_secs(wait as f32);
        let strength = 1.0 - ((age - SHOWN) / FADES).max(0.0);
        modes(
            &painter,
            at,
            viewport.display,
            (theme, strength as f32),
            language,
        );
    }
}

const PLANE: Text = Text::new("Work plane on", "Arbeitsebene an");
const SECTION: Text = Text::new("Section view on", "Schnittansicht an");
const BOX: Text = Text::new("Section box on", "Schnittkasten an");

fn where_colours_are(key: Option<&str>, language: Language) -> String {
    let mode = views::spec_of(DisplayMode::Colour);
    let (name, word) = mode.map_or(("", ""), |spec| {
        (spec.label.get(language), spec.word.get(language))
    });
    let or = Text::new("or", "oder").get(language);
    let how = key.map_or_else(|| word.to_owned(), |key| format!("{key} {or} {word}"));
    match language {
        Language::German => format!("Die Farbe siehst du in „{name}“ ({how})"),
        Language::English => format!("The colour can be seen in “{name}” ({how})"),
    }
}

/// What is on and what ends it: the key, or the word if there is no key.
fn lasting(
    what: Text,
    ends: Option<&CommandSpec>,
    keys: Option<&str>,
    language: Language,
) -> String {
    let what = what.get(language);
    let Some(ends) = ends else {
        return what.to_owned();
    };
    let word = ends.word.get(language);
    let keys = keys.map_or_else(|| word.to_owned(), |keys| format!("{keys} ({word})"));
    let until = Text::new("ends with", "aus mit").get(language);
    format!("{what}   ·   {until} {keys}")
}

/// One line on a small ground. Returns where it ends.
fn lasts(painter: &Painter, at: Pos2, line: &str, theme: &Theme) -> f32 {
    let text = painter.layout_no_wrap(line.to_owned(), FontId::proportional(13.0), theme.ink);
    let ground = Rect::from_min_size(at, text.size() + vec2(16.0, 8.0));
    painter.rect(
        ground,
        3.0,
        theme.panel,
        Stroke::new(1.0, theme.line),
        StrokeKind::Inside,
    );
    painter.galley(at + vec2(8.0, 4.0), text, theme.ink);
    ground.bottom()
}

/// The names of all modes below each other, and the one that is seen now marked. They stand in the upper left
/// corner, where a building leaves room: in the middle they would cover its ridge.
fn modes(
    painter: &Painter,
    corner: Pos2,
    shown: DisplayMode,
    (theme, strength): (&Theme, f32),
    language: Language,
) {
    let faded = |colour: Color32| colour.gamma_multiply(strength);
    let names: Vec<(DisplayMode, &str)> = if shown.on_paper() {
        vec![shown]
    } else {
        DisplayMode::WORK.to_vec()
    }
    .into_iter()
    .filter_map(|mode| Some((mode, views::spec_of(mode)?.label.get(language))))
    .collect();
    let cells: Vec<_> = names
        .into_iter()
        .map(|(mode, name)| {
            let ink = if mode == shown {
                theme.on_rule
            } else {
                theme.ink
            };
            let font = FontId::proportional(14.0);
            let text = painter.layout_no_wrap(name.to_owned(), font, faded(ink));
            (mode == shown, text)
        })
        .collect();
    let pad = vec2(8.0, 4.0);
    let sizes = || cells.iter().map(|(_, text)| text.size() + pad * 2.0);
    let widest = sizes().fold(0.0, |most: f32, size| most.max(size.x));
    let high = sizes().fold(0.0, |most: f32, size| most.max(size.y));
    let ground = Rect::from_min_size(corner, vec2(widest, high * cells.len() as f32));
    painter.rect(
        ground.expand(2.0),
        4.0,
        faded(theme.panel),
        Stroke::new(1.0, faded(theme.outline)),
        StrokeKind::Outside,
    );
    let mut at = ground.min;
    for (here, text) in cells {
        let place = Rect::from_min_size(at, vec2(widest, high));
        if here {
            painter.rect_filled(place, 3.0, faded(theme.rule));
        }
        painter.galley(at + pad, text, faded(theme.ink));
        at.y += high;
    }
}
