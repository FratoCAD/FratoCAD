//! `list.roof`: the areas and lengths of the roofs, for the roofer. They come from the surfaces, so a
//! roof without timbers has them too.

use std::path::Path;

use frato_command::{
    Cell, Column, CommandError, CommandGroup, CommandSpec, Fallback, Language, Message, Outcome,
    ParamKind, Table, Text,
};
use frato_lists::ListTable;
use frato_roof::{LineKind, OpeningKind, Roof};

use crate::lists::LANGUAGE;
use crate::params::Args;
use crate::roof_layers::{Sum, Sums};
use crate::roof_openings::surface_at;
use crate::roof_plan::{RoofPlan, capital, measured_over, opening_area};
use crate::roofs::{ROOF, answer, roofs_of, unknown_roof};
use crate::session::Session;
use crate::specs::{p, spec, t};

pub(crate) const LIST: CommandSpec = spec(
    "list.roof",
    t("rooflist", "dachliste"),
    t("Export roof areas", "Dachflächen ausgeben"),
    t(
        "Lists the area of every roof surface, the lengths of ridges, hips, valleys, verges and eaves, and the area and length of every layer, and writes them as a CSV, Excel or PDF file.",
        "Listet die Fläche jeder Dachseite, die Längen von First, Graten, Kehlen, Ortgängen und Traufen und Fläche und Länge jeder Schicht auf und schreibt sie als CSV-, Excel- oder PDF-Datei.",
    ),
    CommandGroup::List,
    None,
    &[
        p("path", "File", "Datei", ParamKind::Path, Fallback::Optional),
        ROOF,
        LANGUAGE,
    ],
);

const COLUMNS: [Column; 7] = [
    column("roof", "Roof", "Dach", ""),
    column("what", "What", "Was", ""),
    column("where", "Where", "Wo", ""),
    column("count", "Count", "Anzahl", ""),
    column("length", "Length", "Länge", "m"),
    column("area", "Area", "Fläche", "m²"),
    column("pitch", "Pitch", "Neigung", "°"),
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

const SURFACE: Text = t("Surface", "Dachfläche");

/// The lines in the order in which a roofer asks for them.
const KINDS: [LineKind; 9] = [
    LineKind::Eaves,
    LineKind::Verge,
    LineKind::Ridge,
    LineKind::TopEdge,
    LineKind::Hip,
    LineKind::RidgeHip,
    LineKind::Valley,
    LineKind::Break,
    LineKind::Wall,
];

fn number(value: f64, decimals: u8) -> Cell {
    Cell::Number { value, decimals }
}

/// One row for each surface and one for all lines of a kind, and the same for each dormer.
fn rows(plan: &RoofPlan, roof: &Roof, language: Language) -> Vec<Vec<Cell>> {
    let title = plan.title(language);
    let row = |what: &str, place: String, count: usize, [length, area, pitch]: [Cell; 3]| {
        vec![
            Cell::Text(title.clone()),
            Cell::Text(what.to_owned()),
            Cell::Text(place),
            Cell::Integer(i64::try_from(count).unwrap_or(i64::MAX)),
            length,
            area,
            pitch,
        ]
    };
    let line = |kind: LineKind, place: String, count: usize, length: f64| {
        let what = match language {
            Language::English => capital(kind.name()),
            Language::German => kind.german().to_owned(),
        };
        let length = number(length / 1.0e3, 2);
        row(&what, place, count, [length, Cell::Empty, Cell::Empty])
    };
    let dormers: Vec<_> = plan.placed(roof).collect();
    let name = |id: u32| format!("{} {id}", t("Dormer", "Gaube").get(language));
    let mut out = Vec::with_capacity(roof.surfaces.len() + KINDS.len());
    for (surface, area) in roof.surfaces.iter().zip(plan.covered(roof)) {
        let sides = plan.ids_of(&surface.sides);
        let sides: Vec<String> = sides.iter().map(u32::to_string).collect();
        let mut place = format!("{} {}", t("Side", "Seite").get(language), sides.join(" + "));
        if surface.band > 0 {
            place += t(", above the break", ", über dem Knick").get(language);
        }
        let values = [
            Cell::Empty,
            number(area / 1.0e6, 2),
            number(surface.pitch.to_degrees(), 1),
        ];
        out.push(row(SURFACE.get(language), place, 1, values));
    }
    // Windows and chimneys of the roof, with their size; the last words say if the area is taken off.
    for opening in &plan.openings {
        let Some(surface) = surface_at(roof, opening.middle) else {
            continue;
        };
        let area = opening_area(opening, surface.pitch);
        let sides = plan.ids_of(&surface.sides);
        let sides: Vec<String> = sides.iter().map(u32::to_string).collect();
        let (what, how) = match (opening.kind, language) {
            (OpeningKind::Window, Language::English) => ("Roof window", "measured over"),
            (OpeningKind::Window, Language::German) => ("Dachfenster", "übermessen"),
            (OpeningKind::Chimney, Language::English) => ("Chimney", "measured over"),
            (OpeningKind::Chimney, Language::German) => ("Schornstein", "übermessen"),
        };
        let how = if measured_over(area) {
            how
        } else {
            t("taken off", "abgezogen").get(language)
        };
        let place = format!(
            "{} {}, {:.0} x {:.0} mm, {how}",
            t("Side", "Seite").get(language),
            sides.join(" + "),
            opening.width,
            opening.length
        );
        let values = [
            Cell::Empty,
            number(area / 1.0e6, 2),
            number(surface.pitch.to_degrees(), 1),
        ];
        out.push(row(what, place, 1, values));
    }
    for dormer in &dormers {
        let values = [
            Cell::Empty,
            number(dormer.areas().roof / 1.0e6, 2),
            number(dormer.plan.pitch.to_degrees(), 1),
        ];
        let count = dormer.surfaces();
        out.push(row(
            SURFACE.get(language),
            name(dormer.plan.id),
            count,
            values,
        ));
    }
    for kind in KINDS {
        let lines = roof.lines.iter().filter(|line| line.kind == kind);
        let lengths: Vec<f64> = lines.map(|line| line.length()).collect();
        if lengths.is_empty() {
            continue;
        }
        out.push(line(
            kind,
            String::new(),
            lengths.len(),
            lengths.iter().sum(),
        ));
    }
    for dormer in &dormers {
        let name = name(dormer.plan.id);
        for (kind, count, length) in dormer.lines() {
            out.push(line(kind, name.clone(), count, length));
        }
        let areas = dormer.areas();
        for (what, count, area) in [
            (t("Cheeks", "Wangen"), 2, areas.cheeks),
            (t("Front", "Front"), 1, areas.front),
        ] {
            let values = [Cell::Empty, number(area / 1.0e6, 2), Cell::Empty];
            out.push(row(what.get(language), name.clone(), count, values));
        }
    }
    out
}

/// One row for each layer: how many pieces, how long its battens are in all, and what it covers.
fn layer_rows(plan: &RoofPlan, sums: &[Sum], language: Language) -> Vec<Vec<Cell>> {
    let rows = sums.iter().map(|sum| {
        let (name, place) = Sums::title(plan, sum.place, language);
        let place = if sum.ceiling {
            match language {
                Language::English => "Ceiling",
                Language::German => "Kehldecke",
            }
            .to_owned()
        } else {
            place
        };
        let count = match sum.parts {
            0 => Cell::Empty,
            count => Cell::Integer(i64::try_from(count).unwrap_or(i64::MAX)),
        };
        let length = if sum.length > 0.0 {
            number(sum.length / 1.0e3, 2)
        } else {
            Cell::Empty
        };
        vec![
            Cell::Text(plan.title(language)),
            Cell::Text(name),
            Cell::Text(place),
            count,
            length,
            number(sum.area / 1.0e6, 2),
            Cell::Empty,
        ]
    });
    rows.collect()
}

impl Session {
    pub(crate) fn list_roof(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let constructions = &self.history.state().constructions;
        let plans = constructions.plans();
        let mut roofs: Vec<&RoofPlan> = roofs_of(&plans).collect();
        roofs.sort_by_key(|roof| roof.number);
        if let Some(wanted) = args.count("roof") {
            let wanted = u32::try_from(wanted).unwrap_or(u32::MAX);
            roofs.retain(|roof| roof.number == wanted);
            if roofs.is_empty() {
                return Err(unknown_roof(wanted));
            }
        }
        let path = args.text("path");
        let language = self.list_language(args);
        let mut all = Vec::new();
        let mut notes = Vec::new();
        let mut area = 0.0;
        let value = answer(&roofs, Some(self), |plan, roof, sums| {
            if let Some(sums) = sums.filter(|s| !s.omitted.is_empty()) {
                let pieces = sums.omitted.join(", ");
                let metres = |language| frato_command::number(sums.omitted_mm / 1000., 3, language);
                notes.push(Message::new(
                    format!("{}: Check these loose pieces ({} m). They are not included in the batten totals: {pieces}.", plan.title(Language::English), metres(Language::English)),
                    format!("{}: Prüfe diese losen Stücke ({} m). Sie sind in der Lattung nicht mitgezählt: {pieces}.", plan.title(Language::German), metres(Language::German)),
                ));
            }
            if path.is_some() {
                let dormers = plan.placed(roof).map(|dormer| dormer.areas().roof);
                area += plan.covered(roof).into_iter().chain(dormers).sum::<f64>();
                all.extend(rows(plan, roof, language));
                if let Some(sums) = sums {
                    all.extend(layer_rows(plan, &sums.layers, language));
                }
            }
        })?;
        if let Some(path) = path {
            let mut totals = vec![Cell::Empty; COLUMNS.len()];
            for (slot, value) in [
                (0, Cell::Text("Σ".to_owned())),
                (1, Cell::Text(SURFACE.get(language).to_owned())),
                (5, number(area / 1.0e6, 2)),
            ] {
                if let Some(cell) = totals.get_mut(slot) {
                    *cell = value;
                }
            }
            let table = Table {
                columns: COLUMNS.to_vec(),
                rows: all,
                totals,
            };
            let mut table = ListTable::from(&table);
            table.title = Message::new(
                "Roof areas; openings up to 2.5 m² are measured over, larger ones taken off",
                "Dachflächen; Öffnungen bis 2,5 m² werden übermessen, größere abgezogen",
            );
            table.notes.clone_from(&notes);
            self.write_list(Path::new(path), &table, args)?;
        }
        Ok(Outcome {
            value,
            notes,
            ..Outcome::default()
        })
    }
}
