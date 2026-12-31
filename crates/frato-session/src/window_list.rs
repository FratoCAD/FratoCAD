//! `list.windows`: the windows and house doors as an order for the joiner. Equal ones stand in one line.

use std::path::Path;

use frato_command::{
    Cell, Column, CommandError, CommandGroup, CommandSpec, Fallback, Language, Message, Outcome,
    ParamKind, Table, Text, number,
};
use frato_lists::ListTable;
use frato_roof::OpeningKind;
use frato_window::Bars;
use serde_json::{Value, json};

use crate::lists::LANGUAGE;
use crate::params::Args;
use crate::recipe::Recipe;
use crate::roof_openings::surface_at;
use crate::roof_plan::RoofPlan;
use crate::roofs::roofs_of;
use crate::session::Session;
use crate::specs::{p, spec, t};
use crate::storey_names::{IN_STOREY, is_same};
use crate::window_order::{Order, key_of, said_bars, typed};
use crate::window_plan::WindowPlan;
use crate::windows::windows_of;

pub(crate) const LIST: CommandSpec = spec(
    "list.windows",
    t("windowlist", "fensterliste"),
    t("Export window list", "Fensterliste ausgeben"),
    t(
        "Lists the windows, also those of dormers and in the roof, and the house doors for the order at the joiner, equal ones in one line: size and thickness of the frame, casements, how it opens, hinges seen from inside, height of the sill, opening and remark. Writes them as a CSV, Excel or PDF file.",
        "Listet Fenster, auch die in Gauben und Dachflächen, und Haustüren für die Bestellung beim Tischler auf, gleiche in einer Zeile: Rahmenmaß und Rahmendicke, Flügel, Öffnungsart, Bänder von innen gesehen, Brüstungshöhe, Rohbauöffnung und Bemerkung. Schreibt sie als CSV-, Excel- oder PDF-Datei.",
    ),
    CommandGroup::List,
    None,
    &[
        p("path", "File", "Datei", ParamKind::Path, Fallback::Optional),
        IN_STOREY,
        LANGUAGE,
    ],
);

/// Those that only a list with such a window has. They stand before the remark.
const MORE: [Column; 7] = [
    column("bars", "Glazing bars", "Sprossen", ""),
    column("threshold", "Threshold", "Schwelle", "mm"),
    column("glass", "Glass", "Glas", ""),
    column("ug", "Ug", "Ug", "W/(m²K)"),
    column("uw", "Uw", "Uw", "W/(m²K)"),
    column("colour_outside", "Colour outside", "Farbe außen", ""),
    column("colour_inside", "Colour inside", "Farbe innen", ""),
];

const COLUMNS: [Column; 14] = [
    column("position", "Position", "Position", ""),
    column("count", "Count", "Anzahl", ""),
    column("kind", "Kind", "Art", ""),
    column("frame_width", "Frame width", "Rahmenbreite", "mm"),
    column("frame_height", "Frame height", "Rahmenhöhe", "mm"),
    column("depth", "Frame thickness", "Rahmendicke", "mm"),
    column("material", "Material", "Material", ""),
    column("leaves", "Casements", "Flügel", ""),
    column("opens", "Opens", "Öffnet", ""),
    column("hinge", "Hinges from inside", "Bänder von innen", ""),
    column("sill", "Sill height", "Brüstungshöhe", "mm"),
    column("width", "Opening width", "Öffnung Breite", "mm"),
    column("height", "Opening height", "Öffnung Höhe", "mm"),
    column("remark", "Remark", "Bemerkung", ""),
];

const fn column(
    key: &'static str,
    en: &'static str,
    de: &'static str,
    unit: &'static str,
) -> Column {
    Column {
        key,
        label: t(en, de),
        unit,
    }
}

/// The words of the commands as they stand in the list.
fn said(word: &str) -> Text {
    match word {
        "fixed" => t("fixed", "fest"),
        "turn" => t("turn", "Drehen"),
        "tilt" => t("tilt", "Kippen"),
        "tilt_turn" => t("tilt and turn", "Dreh-Kipp"),
        "slide" => t("slide", "Schieben"),
        "lift_slide" => t("lift and slide", "Hebeschieben"),
        "left" => t("left", "links"),
        "right" => t("right", "rechts"),
        _ => t("", ""),
    }
}

/// The name that the user gave, or `F3` for window 3.
fn position(window: &WindowPlan, language: Language) -> String {
    if !window.name.is_empty() {
        return window.name.clone();
    }
    let letter = if window.is_door() {
        t("D", "T")
    } else {
        t("W", "F")
    };
    format!("{}{}", letter.get(language), window.number)
}

/// The remark, and the shutter box that comes with the window.
fn remark(window: &WindowPlan, language: Language) -> String {
    let shutter = window.rules.shutter.map(|shutter| {
        let size = [shutter.height, shutter.depth];
        let [height, depth] = size.map(|value| number(value, decimals(value).into(), language));
        let word = t("shutter box", "Rollladenkasten").get(language);
        format!("{word} {height} × {depth}")
    });
    let own = (!window.remark.is_empty()).then(|| window.remark.clone());
    let both: Vec<String> = own.into_iter().chain(shutter).collect();
    both.join(", ")
}

/// Whole millimetres, or tenths if there are some.
fn decimals(value: f64) -> u8 {
    u8::from((value - value.round()).abs() >= 0.05)
}

/// What an order says of a window, but not which one it is.
#[derive(Debug, PartialEq)]
struct Line {
    is_door: bool,
    /// Frame, its thickness, sill and opening in the order of the columns, in tenths of a millimetre.
    sizes: [i64; 6],
    leaves: u8,
    opens: &'static str,
    hinge: Option<&'static str>,
    material: String,
    remark: String,
    /// A door with panes, or a window that one walks through.
    is_terrace: bool,
    slides: bool,
    bars: Option<Bars>,
    threshold: Option<f64>,
    order: Order,
}

impl Line {
    fn of(window: &WindowPlan, language: Language) -> Self {
        let unit = &window.unit;
        let is_terrace = unit.is_door() && unit.is_glazed();
        // What a house door without a pane keeps for later is none of the order.
        let bars = unit.bars.clone().filter(|_| unit.is_glazed());
        let sizes = [
            window.unit.width,
            window.unit.height,
            window.unit.depth,
            window.spot.sill,
            window.host.width,
            window.host.height,
        ];
        let (opens, hinge) = window.opens();
        Self {
            is_door: window.is_door(),
            sizes: sizes.map(|size| (size * 10.0).round() as i64),
            leaves: unit.leaves_across(),
            opens,
            hinge,
            material: window.material.clone(),
            remark: remark(window, language),
            is_terrace,
            slides: unit.slides(),
            bars,
            threshold: unit.built_threshold(),
            order: window.order.clone(),
        }
    }
}

/// The windows in the order of their numbers, equal ones together.
fn lines(mut windows: Vec<&WindowPlan>, language: Language) -> Vec<(Line, Vec<&WindowPlan>)> {
    windows.sort_by_key(|window| (window.is_door(), window.number));
    let mut lines: Vec<(Line, Vec<&WindowPlan>)> = Vec::new();
    for window in windows {
        let line = Line::of(window, language);
        match lines.iter_mut().find(|(own, _)| *own == line) {
            Some((_, equal)) => equal.push(window),
            None => lines.push((line, vec![window])),
        }
    }
    lines
}

type Cells = Vec<(&'static str, Cell)>;

fn row(line: &Line, windows: &[&WindowPlan], language: Language) -> Cells {
    let text = |text: &str| match text {
        "" => Cell::Empty,
        text => Cell::Text(text.to_owned()),
    };
    let names: Vec<String> = windows.iter().map(|own| position(own, language)).collect();
    let u_value = |value: Option<f64>| match value {
        Some(value) => Cell::Number { value, decimals: 2 },
        None => Cell::Empty,
    };
    let hand = said(line.hinge.unwrap_or_default()).get(language);
    let how = said(line.opens).get(language);
    // A leaf that slides has no hinges.
    let (opens, hinge) = match (line.slides, language) {
        (false, _) => (how.to_owned(), hand),
        (true, Language::English) => (format!("{how}, the {hand} leaf moves"), ""),
        (true, Language::German) => {
            let side = if hand == "links" { "linker" } else { "rechter" };
            (format!("{how}, {side} Flügel beweglich"), "")
        }
    };
    let bars = line.bars.as_ref();
    let bars = bars.map_or_else(String::new, |bars| said_bars(bars, language));
    let threshold = line.threshold.map_or(Cell::Empty, |value| Cell::Number {
        value,
        decimals: decimals(value),
    });
    let kind = if line.is_terrace {
        t("Terrace door", "Terrassentür")
    } else if line.is_door {
        t("House door", "Haustür")
    } else {
        t("Window", "Fenster")
    };
    let [width, height, depth, sill, across, up] = line.sizes.map(|tenths| {
        let value = tenths as f64 / 10.0;
        Cell::Number {
            value,
            decimals: decimals(value),
        }
    });
    vec![
        ("position", Cell::Text(names.join(", "))),
        ("count", counted(windows.len())),
        ("kind", text(kind.get(language))),
        ("frame_width", width),
        ("frame_height", height),
        ("depth", depth),
        ("material", text(&line.material)),
        ("leaves", Cell::Integer(line.leaves.into())),
        ("opens", text(&opens)),
        ("hinge", text(hinge)),
        ("sill", sill),
        ("width", across),
        ("height", up),
        ("bars", text(&bars)),
        ("threshold", threshold),
        ("glass", text(&line.order.glass(language))),
        ("ug", u_value(line.order.ug)),
        ("uw", u_value(line.order.uw)),
        ("colour_outside", text(&line.order.colour_outside)),
        ("colour_inside", text(&line.order.colour_inside)),
        ("remark", text(&line.remark)),
    ]
}

fn counted(count: usize) -> Cell {
    Cell::Integer(i64::try_from(count).unwrap_or(i64::MAX))
}

/// The columns that every list has, and of the others those in which something stands.
fn columns_of(rows: &[Cells]) -> Vec<Column> {
    let is_used = |column: &Column| {
        let mut cells = rows.iter().flatten();
        cells.any(|(key, cell)| *key == column.key && *cell != Cell::Empty)
    };
    let mut columns = COLUMNS.to_vec();
    let last = columns.pop();
    columns.extend(MORE.into_iter().filter(is_used));
    columns.extend(last);
    columns
}

/// The cells of a row in the order of the columns.
fn in_order(columns: &[Column], cells: &Cells) -> Vec<Cell> {
    let of = |column: &Column| {
        let own = cells.iter().find(|(key, _)| *key == column.key);
        own.map_or(Cell::Empty, |(_, cell)| cell.clone())
    };
    columns.iter().map(of).collect()
}

/// The same for a caller that reads no file, with the words of the commands.
fn answer(line: &Line, windows: &[&WindowPlan]) -> Value {
    let numbers: Vec<u32> = windows.iter().map(|window| window.number).collect();
    let order = &line.order;
    let text = |text: &str| (!text.is_empty()).then(|| json!(text));
    let bars = line.bars.as_ref();
    let more = [
        ("terrace", line.is_terrace.then_some(json!(true))),
        ("threshold", line.threshold.map(|height| json!(height))),
        ("bars", bars.map(|bars| json!(typed(&bars.layout)))),
        ("bar_width", bars.map(|bars| json!(bars.width))),
        ("bar_kind", bars.map(|bars| json!(key_of(bars.kind)))),
        ("glass", text(&order.glass)),
        ("ug", order.ug.map(|value| json!(value))),
        ("uw", order.uw.map(|value| json!(value))),
        ("safety", order.safety.then_some(json!(true))),
        ("colour_outside", text(&order.colour_outside)),
        ("colour_inside", text(&order.colour_inside)),
    ];
    let [width, height, depth, sill, across, up] = line.sizes.map(|tenths| tenths as f64 / 10.0);
    let mut answer = json!({
        "windows": numbers,
        "count": windows.len(),
        "kind": if line.is_door { "door" } else { "window" },
        "frame_width": width,
        "frame_height": height,
        "depth": depth,
        "material": line.material,
        "leaves": line.leaves,
        "opens": line.opens,
        "hinge": line.hinge,
        "sill": sill,
        "width": across,
        "height": up,
        "remark": line.remark,
    });
    if let Some(answer) = answer.as_object_mut() {
        let more = more.into_iter();
        answer.extend(more.filter_map(|(key, value)| Some((key.to_owned(), value?))));
    }
    answer
}

/// A window in a roof. The drawing knows only the opening that is left for it.
#[derive(Debug, PartialEq)]
struct RoofLine {
    in_dormer: bool,
    /// The opening in tenths of a millimetre: its width, and its height or its length up the slope.
    opening: [i64; 2],
    /// Of the surface that one lies in, in tenths of a degree.
    pitch: Option<i64>,
}

/// Whether this is a roof with windows in it or in its dormers, which only the list for the joiner has.
pub(crate) fn has_roof_windows(recipe: &Recipe) -> bool {
    let Recipe::Roof(roof) = recipe else {
        return false;
    };
    let mut openings = roof.openings.iter();
    !roof.dormers.is_empty() || openings.any(|own| own.kind == OpeningKind::Window)
}

/// Those in the roofs, equal ones together, with what each is called.
fn roof_lines<'a>(
    roofs: impl Iterator<Item = &'a RoofPlan>,
    language: Language,
) -> Vec<(RoofLine, Vec<String>)> {
    let tenths = |value: f64| (value * 10.0).round() as i64;
    let mut roofs: Vec<&RoofPlan> = roofs.collect();
    roofs.sort_by_key(|plan| plan.number);
    let (mut dormers, mut windows) = (Vec::new(), Vec::new());
    for plan in roofs {
        let Ok(roof) = plan.roof() else { continue };
        let title =
            |what: Text, id: u32| format!("{}, {} {id}", plan.title(language), what.get(language));
        for dormer in plan.placed(&roof) {
            if let Some(opening) = dormer.window() {
                let line = RoofLine {
                    in_dormer: true,
                    opening: opening.map(tenths),
                    pitch: None,
                };
                dormers.push((line, title(t("dormer", "Gaube"), dormer.plan.id)));
            }
        }
        let own = plan.openings.iter();
        for opening in own.filter(|own| own.kind == OpeningKind::Window) {
            let pitch = surface_at(&roof, opening.middle).map(|own| own.pitch.to_degrees());
            let line = RoofLine {
                in_dormer: false,
                opening: [opening.width, opening.length].map(tenths),
                pitch: pitch.map(tenths),
            };
            windows.push((line, title(t("window", "Fenster"), opening.id)));
        }
    }
    let mut lines: Vec<(RoofLine, Vec<String>)> = Vec::new();
    for (line, name) in dormers.into_iter().chain(windows) {
        match lines.iter_mut().find(|(own, _)| *own == line) {
            Some((_, names)) => names.push(name),
            None => lines.push((line, vec![name])),
        }
    }
    lines
}

fn roof_row(line: &RoofLine, names: &[String], language: Language) -> Cells {
    let kind = if line.in_dormer {
        t("Dormer window", "Gaubenfenster")
    } else {
        t("Roof window", "Dachfenster")
    };
    let remark = match (line.pitch, language) {
        (None, Language::English) => {
            "size of the opening; agree on the frame with the joiner".to_owned()
        }
        (None, Language::German) => {
            "Maß der Öffnung, Rahmenmaß mit dem Tischler abstimmen".to_owned()
        }
        (Some(pitch), _) => {
            let pitch = pitch as f64 / 10.0;
            let pitch = number(pitch, decimals(pitch).into(), language);
            match language {
                Language::English => {
                    format!("opening in the slope, height up the slope, pitch {pitch}°")
                }
                Language::German => {
                    format!("Öffnung in der Dachfläche, Höhe in der Schräge, Neigung {pitch}°")
                }
            }
        }
    };
    let [across, up] = line.opening.map(|tenths| {
        let value = tenths as f64 / 10.0;
        Cell::Number {
            value,
            decimals: decimals(value),
        }
    });
    vec![
        ("position", Cell::Text(names.join("; "))),
        ("count", counted(names.len())),
        ("kind", Cell::Text(kind.get(language).to_owned())),
        ("width", across),
        ("height", up),
        ("remark", Cell::Text(remark)),
    ]
}

fn roof_answer(line: &RoofLine, names: &[String]) -> Value {
    let [across, up] = line.opening.map(|tenths| tenths as f64 / 10.0);
    json!({
        "in_roof": names,
        "count": names.len(),
        "kind": if line.in_dormer { "dormer_window" } else { "roof_window" },
        "width": across,
        "height": up,
        "pitch": line.pitch.map(|pitch| pitch as f64 / 10.0),
    })
}

impl Session {
    pub(crate) fn list_windows(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let doc = self.history.state();
        let language = self.list_language(args);
        let storey = self
            .in_storey(args)?
            .map(|_| args.text("storey").unwrap_or_default());
        let marks = doc.part_marks();
        let mut plans = doc.constructions.plans();
        let (mut existing, mut demolished) = (0, 0);
        for c in doc.constructions.iter() {
            let Some(mark) = c.parts().find_map(|(_, id)| marks.get(&id)) else {
                continue;
            };
            let count: usize = match &c.recipe {
                Recipe::Window(w) => {
                    usize::from(storey.is_none_or(|name| is_same(&w.storey, name)))
                }
                Recipe::Roof(r) if storey.is_none() => {
                    roof_lines(std::iter::once(r.as_ref()), language)
                        .iter()
                        .map(|(_, names)| names.len())
                        .sum()
                }
                Recipe::Roof(_) => 0,
                _ => continue,
            };
            plans.remove(&c.id);
            match mark {
                crate::building::Mark::Existing => existing += count,
                crate::building::Mark::Demolished => demolished += count,
            }
        }
        let note = (existing + demolished > 0).then(|| {
            Message::new(
                format!("Windows and doors omitted: {existing} existing, {demolished} demolished."),
                format!("Fenster und Türen weggelassen: {existing} Bestand, {demolished} Abbruch."),
            )
        });
        let mut windows: Vec<&WindowPlan> = windows_of(&plans).collect();
        if let Some(wanted) = storey {
            windows.retain(|window| is_same(&window.storey, wanted));
        }
        let lines = lines(windows, language);
        let mut in_roofs = roof_lines(roofs_of(&plans), language);
        let mut notes: Vec<_> = note.into_iter().collect();
        if storey.is_some() && !in_roofs.is_empty() {
            let count: usize = in_roofs.iter().map(|(_, names)| names.len()).sum();
            in_roofs.clear();
            notes.push(Message::new(
                format!("Windows in roofs and dormers are in no storey and are not in this list: {count}."),
                format!("Fenster in Dächern und Gauben gehören zu keinem Geschoss und fehlen in dieser Liste: {count}."),
            ));
        }
        if let Some(path) = args.text("path") {
            let of_walls = lines.iter().map(|(_, windows)| windows.len());
            let in_roof = in_roofs.iter().map(|(_, names)| names.len());
            let count: usize = of_walls.chain(in_roof).sum();
            let totals = vec![
                ("position", Cell::Text("Σ".to_owned())),
                ("count", counted(count)),
            ];
            let rows = lines
                .iter()
                .map(|(line, windows)| row(line, windows, language));
            let in_roofs = in_roofs.iter();
            let rows = rows.chain(in_roofs.map(|(line, names)| roof_row(line, names, language)));
            let rows: Vec<Cells> = rows.collect();
            let columns = columns_of(&rows);
            let table = Table {
                rows: rows.iter().map(|row| in_order(&columns, row)).collect(),
                totals: in_order(&columns, &totals),
                columns,
            };
            let mut table = ListTable::from(&table);
            table.title = Message::new("Windows and doors", "Fenster und Türen");
            self.write_list(Path::new(path), &table, args)?;
        }
        let answers = lines.iter().map(|(line, windows)| answer(line, windows));
        let in_roofs = in_roofs.iter();
        let answers = answers.chain(in_roofs.map(|(line, names)| roof_answer(line, names)));
        Ok(Outcome {
            notes,
            value: json!({ "lines": answers.collect::<Vec<_>>() }),
            ..Outcome::default()
        })
    }
}
