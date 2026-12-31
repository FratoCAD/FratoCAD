//! What the properties say about lines, faces, texts, notes, signs and pictures that somebody put on a plan.

use egui::{Ui, vec2};
use frato_command::Text;
use serde_json::{Map, Value, json};

use super::dimension_values::{Answers, Row, buttons, choose, common, with};
use super::{Act, Around, Board};
use crate::format;
use crate::inspector::{labelled, note, section};
use crate::prompt::Request;
use crate::theme::{size, space};
use crate::widgets;

const LOOKS: Text = Text::new("How it looks", "Aussehen");
const LIKE: Text = Text::new("Kind of line", "Linienart");
const PEN: Text = Text::new("Pen", "Strichstärke");
const DASH: Text = Text::new("Strokes", "Strich");
const ARROWS: Text = Text::new("Arrows", "Pfeile");
const FILL: Text = Text::new("Filled with", "Füllung");
const GREY: Text = Text::new("Grey value", "Grauwert");
const SPACING: Text = Text::new("Spacing", "Abstand");
const SLOPE: Text = Text::new("Slope", "Neigung");
const BORDER: Text = Text::new("Border", "Rand");
const HEIGHT: Text = Text::new("Letter height", "Schrifthöhe");
const BOLD: Text = Text::new("Bold", "Fett");
const UPRIGHT: Text = Text::new("Upright", "Senkrecht");
const SIDE: Text = Text::new("Aligned", "Ausrichtung");
const FRAME: Text = Text::new("Frame", "Rahmen");
const TIP: Text = Text::new("Tip", "Spitze");
const SIZE: Text = Text::new("Size", "Größe");
const FASTENER: Text = Text::new("Fastener", "Verbindungsmittel");
const DIAMETER: Text = Text::new("Diameter", "Durchmesser");
const ONLY_DRAWN: Text = Text::new(
    "Not in the model: it is only drawn and counts in no list.",
    "Nicht im Modell: Es ist nur gezeichnet und zählt in keiner Liste.",
);
const WRITE: Text = Text::new("Text beside it …", "Text daneben …");
const CHANGE_TEXT: Text = Text::new("Change the text …", "Text ändern …");
const PULL: Text = Text::new(
    "Pull a white square to put that point elsewhere.",
    "Zieh an einem weißen Quadrat, um den Punkt zu versetzen.",
);

/// The kind of line of somebody's own pen.
const OWN: &str = "own";
const LIKES: Answers = &[
    (OWN, Text::new("Pen of its own", "Eigener Stift")),
    ("cut", Text::new("Cut edge", "Schnittkante")),
    ("visible", Text::new("Outline", "Umriss")),
    ("edge", Text::new("Visible edge", "Sichtkante")),
    ("hidden", Text::new("Hidden edge", "Verdeckte Kante")),
    ("centre", Text::new("Centre line", "Mittellinie")),
    ("dimension", Text::new("Dimension line", "Maßlinie")),
];
const DASHES: Answers = &[
    ("full", Text::new("Full", "Voll")),
    ("dashed", Text::new("Dashed", "Gestrichelt")),
    ("dash_dotted", Text::new("Dash-dotted", "Strichpunktiert")),
    ("dotted", Text::new("Dotted", "Gepunktet")),
];
const ENDS: Answers = &[
    ("none", Text::new("None", "Keine")),
    ("end", Text::new("At the end", "Am Ende")),
    ("start", Text::new("At the start", "Am Anfang")),
    ("both", Text::new("At both ends", "An beiden Enden")),
];
const FILLS: Answers = &[
    ("hatch", Text::new("Hatching", "Schraffur")),
    ("cross", Text::new("Crossed hatching", "Kreuzschraffur")),
    ("grey", Text::new("Grey", "Grau")),
    ("none", Text::new("Nothing", "Nichts")),
];
const SIDES: Answers = &[
    ("left", Text::new("Left", "Links")),
    ("middle", Text::new("Middle", "Mitte")),
    ("right", Text::new("Right", "Rechts")),
];
const TIPS: Answers = &[
    ("arrow", Text::new("Arrow", "Pfeil")),
    ("dot", Text::new("Dot", "Punkt")),
    ("plain", Text::new("Nothing", "Nichts")),
];
const FASTENERS: Answers = &[
    ("bolt", Text::new("Bolt", "Bolzen")),
    ("screw", Text::new("Screw", "Schraube")),
    ("dowel", Text::new("Dowel", "Stabdübel")),
    ("nail", Text::new("Nail", "Nagel")),
    ("hole", Text::new("Hole", "Loch")),
];
const DIAMETERS: [f64; 10] = [4.0, 6.0, 8.0, 10.0, 12.0, 16.0, 20.0, 24.0, 30.0, 40.0];
const PENS: [f64; 6] = [0.13, 0.18, 0.25, 0.35, 0.5, 0.7];
const HEIGHTS: [f64; 9] = [1.8, 2.0, 2.5, 3.5, 5.0, 7.0, 10.0, 14.0, 20.0];
const GREYS: [f64; 6] = [5.0, 10.0, 15.0, 25.0, 40.0, 60.0];
const SPACINGS: [f64; 6] = [1.0, 1.5, 2.0, 3.0, 5.0, 8.0];
const SLOPES: [f64; 6] = [0.0, 30.0, 45.0, 60.0, 90.0, 135.0];
const SIZES: [f64; 9] = [10.0, 15.0, 20.0, 30.0, 40.0, 60.0, 80.0, 100.0, 150.0];

impl Row {
    /// What was drawn, and measures nothing.
    pub(super) fn is_drawn(&self) -> bool {
        let kinds = ["shape", "area", "text", "note", "sign", "picture"];
        kinds.iter().any(|kind| self.is(kind))
    }

    /// A fastener that the model does not have.
    pub(super) fn is_free_fastener(&self) -> bool {
        self.is("sign") && self.number("/diameter").is_some()
    }

    fn number(&self, path: &str) -> Option<f64> {
        self.values.pointer(path).and_then(Value::as_f64)
    }

    fn flag(&self, path: &str) -> bool {
        self.values.pointer(path) == Some(&Value::Bool(true))
    }

    /// The pen of a line or of the border of a face, as a part of the values.
    fn pen(&self) -> Option<&Value> {
        let name = if self.is("area") { "border" } else { "pen" };
        self.values.get(name).filter(|pen| pen.is_object())
    }

    fn of_pen(&self, name: &str) -> Option<&Value> {
        self.pen()?.get(OWN)?.get(name)
    }

    fn like(&self) -> Option<&str> {
        self.pen()?.get("like").map_or(Some(OWN), Value::as_str)
    }

    fn fill(&self) -> &'static str {
        match self.values.get("fill") {
            Some(fill) if fill.get("grey").is_some() => "grey",
            Some(fill) if fill.pointer("/lines/is_crossed") == Some(&Value::Bool(true)) => "cross",
            Some(fill) if fill.is_object() => "hatch",
            _ => "none",
        }
    }

    fn ends(&self) -> &'static str {
        match (self.flag("/arrows/0"), self.flag("/arrows/1")) {
            (true, true) => "both",
            (true, false) => "start",
            (false, true) => "end",
            (false, false) => "none",
        }
    }
}

/// A number to choose from the usual ones. The present one is among them, whatever it is.
fn choose_number(
    ui: &mut Ui,
    (label, unit): (Text, &str),
    usual: &[f64],
    on: Option<f64>,
    Around { theme, language }: Around<'_>,
) -> Option<f64> {
    let mut all = usual.to_vec();
    let is_on = |own: &f64| on.is_some_and(|on| (on - own).abs() < 1e-6);
    if let Some(on) = on.filter(|_| !usual.iter().any(is_on)) {
        all.push(on);
        all.sort_by(f64::total_cmp);
    }
    let words = |own: &f64| format!("{}{unit}", format::decimal(*own, 2, language));
    let words: Vec<String> = all.iter().map(words).collect();
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    let label = label.get(language);
    let clicked = labelled(ui, label, theme, |ui| {
        let width = (ui.available_width() - space::L).max(size::FIELD);
        widgets::dropdown(ui, theme, label, &words, all.iter().position(is_on), width)
    });
    all.get(clicked?).copied()
}

/// A box to tick. Returns the new state if it was clicked.
fn tick(
    ui: &mut Ui,
    label: Text,
    on: Option<bool>,
    Around { theme, language }: Around<'_>,
) -> Option<bool> {
    let row = ui.horizontal(|ui| {
        ui.add_space(space::L - ui.spacing().item_spacing.x);
        widgets::checkbox(ui, theme, label.get(language), on, true).clicked()
    });
    row.inner.then(|| on != Some(true))
}

impl Board {
    /// The values of what somebody drew.
    pub(super) fn about_drawn(&mut self, ui: &mut Ui, around: Around<'_>, acts: &mut Vec<Act>) {
        let Around { theme, language } = around;
        section(ui, LOOKS.get(language), theme);
        ui.spacing_mut().item_spacing = vec2(space::M, space::S);
        let mut params = Map::new();
        params.insert("drawing".to_owned(), json!(self.open));
        params.insert("things".to_owned(), json!(self.meant()));
        let mut set = |name: &str, value: Value| {
            acts.push(Act::Run(Request {
                id: "drawing.set",
                params: with(params.clone(), name, value),
            }));
        };
        let rows = &self.about.rows;
        let are = |kinds: &[&str]| rows.iter().all(|row| kinds.iter().any(|kind| row.is(kind)));
        if are(&["area"]) {
            let fill = common(rows.iter().map(Row::fill));
            if let Some(fill) = choose(ui, (FILL, FILLS), fill, around) {
                set("fill", json!(fill));
            }
            if fill == Some("grey") {
                // The file says how white it is.
                let grey = rows.iter().map(|row| row.number("/fill/grey"));
                let grey = common(grey)
                    .flatten()
                    .map(|own| ((1.0 - own) * 100.0).round());
                if let Some(grey) = choose_number(ui, (GREY, " %"), &GREYS, grey, around) {
                    set("grey", json!(grey));
                }
            }
            if matches!(fill, Some("hatch" | "cross")) {
                let spacing = common(rows.iter().map(|row| row.number("/fill/lines/spacing")));
                let spacing = spacing.flatten();
                let of = (SPACING, " mm");
                if let Some(spacing) = choose_number(ui, of, &SPACINGS, spacing, around) {
                    set("spacing", json!(spacing));
                }
                let slope = common(rows.iter().map(|row| row.number("/fill/lines/angle")));
                let slope = slope.flatten().map(f64::to_degrees);
                if let Some(slope) = choose_number(ui, (SLOPE, "°"), &SLOPES, slope, around) {
                    set("slope", json!(slope.to_radians()));
                }
            }
            let border = common(rows.iter().map(|row| row.pen().is_some()));
            if let Some(border) = tick(ui, BORDER, border, around) {
                set("border", json!(border));
            }
        }
        if are(&["shape", "area"]) && rows.iter().all(|row| row.pen().is_some()) {
            let like = common(rows.iter().map(Row::like)).flatten();
            if let Some(like) = choose(ui, (LIKE, LIKES), like, around) {
                if like == OWN {
                    set("pen", json!(0.25));
                } else {
                    set("like", json!(like));
                }
            }
            if like == Some(OWN) {
                let pen = rows.iter().map(|row| row.of_pen("width")?.as_f64());
                let pen = common(pen).flatten();
                if let Some(pen) = choose_number(ui, (PEN, " mm"), &PENS, pen, around) {
                    set("pen", json!(pen));
                }
                let dash = common(rows.iter().map(|row| row.of_pen("dash")?.as_str()));
                if let Some(dash) = choose(ui, (DASH, DASHES), dash.flatten(), around) {
                    set("dash", json!(dash));
                }
            }
        }
        let has_ends =
            |row: &Row| row.is("shape") && matches!(row.word("/form", ""), "line" | "arc");
        if rows.iter().all(has_ends) {
            let ends = common(rows.iter().map(Row::ends));
            if let Some(ends) = choose(ui, (ARROWS, ENDS), ends, around) {
                set("arrows", json!(ends));
            }
        }
        if are(&["text", "note"]) {
            let height = common(rows.iter().map(|row| row.number("/letters/height")));
            let of = (HEIGHT, " mm");
            if let Some(height) = choose_number(ui, of, &HEIGHTS, height.flatten(), around) {
                set("height", json!(height));
            }
            if are(&["text"]) {
                let side = common(rows.iter().map(|row| row.word("/letters/side", "left")));
                if let Some(side) = choose(ui, (SIDE, SIDES), side, around) {
                    set("side", json!(side));
                }
            }
            if are(&["note"]) {
                let tip = common(rows.iter().map(|row| row.word("/end", "arrow")));
                if let Some(tip) = choose(ui, (TIP, TIPS), tip, around) {
                    set("end", json!(tip));
                }
            }
            let mut ticks = vec![
                (BOLD, "bold", "/letters/is_bold"),
                (FRAME, "frame", "/letters/is_framed"),
            ];
            if are(&["text"]) {
                ticks.push((UPRIGHT, "upright", "/letters/is_upright"));
            }
            for (label, name, path) in ticks {
                let on = common(rows.iter().map(|row| row.flag(path)));
                if let Some(on) = tick(ui, label, on, around) {
                    set(name, json!(on));
                }
            }
        }
        if rows.iter().all(Row::is_free_fastener) {
            let own = common(rows.iter().map(|row| row.word("/sign", "bolt")));
            if let Some(own) = choose(ui, (FASTENER, FASTENERS), own, around) {
                set("sign", json!(own));
            }
            let own = common(rows.iter().map(|row| row.number("/diameter"))).flatten();
            if let Some(own) = choose_number(ui, (DIAMETER, " mm"), &DIAMETERS, own, around) {
                set("diameter", json!(own));
            }
            note(ui, ONLY_DRAWN.get(language), theme);
        } else if are(&["sign"]) && !rows.iter().any(Row::is_free_fastener) {
            let own = common(rows.iter().map(|row| row.number("/size"))).flatten();
            if let Some(own) = choose_number(ui, (SIZE, " mm"), &SIZES, own, around) {
                set("size", json!(own));
            }
        }
        let [row] = rows.as_slice() else {
            return;
        };
        note(ui, PULL.get(language), theme);
        if row.is("text") || row.is("note") || row.is_free_fastener() {
            let key = row.key.clone();
            let word = if row.values.get("text").is_some() {
                CHANGE_TEXT
            } else {
                WRITE
            };
            ui.add_space(space::S);
            if buttons(ui, &[word], around).is_some() {
                self.change_text(key);
            }
        }
    }
}
