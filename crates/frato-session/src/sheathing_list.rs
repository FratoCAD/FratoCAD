//! The list of what sheets are fastened with, by element, layer and size. It is kept apart from the list of hardware:
//! those pieces are drawn one by one, these are reckoned from presets. Specification:
//! `docs/specs/sheathing-fasteners.md`, section 6.

use std::collections::BTreeMap;
use std::path::PathBuf;

use frato_command::{Cell, Column, CommandError, Language, Message, Outcome, Table, Text};
use frato_lists::ListTable;
use frato_timber::{ElementId, Kind};
use frato_wall::{Fixing, FixingKind};
use serde_json::{Value, json};

use crate::params::Args;
use crate::session::Session;
use crate::sheathing::{both, kind_key, layer_name, plain, size_text};
use crate::specs::t;

const HEAD: Text = t(
    "Reckoned from presets, not a proof. No waste, no packs.",
    "Aus Vorgaben gerechnet, kein Nachweis. Ohne Verschnitt und Gebinde.",
);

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

/// The last two are there only if the list of materials has a price.
const COLUMNS: [Column; 12] = [
    column("element", "Element", "Element", ""),
    column("layer", "Layer", "Schicht", ""),
    column("kind", "Fastener", "Befestigung", ""),
    column("size", "Size", "Maße", "mm"),
    column("crown", "Crown", "Rückenbreite", "mm"),
    column("edge", "Spacing at edges", "Abstand am Rand", "mm"),
    column("field", "Spacing inside", "Abstand im Feld", "mm"),
    column("sheets", "Sheets", "Platten", ""),
    column("quantity", "Qty", "Anzahl", ""),
    column("on_site", "Of these on site", "Davon auf der Baustelle", ""),
    column("price_each", "Price each", "Preis je Stück", ""),
    column("price", "Price", "Preis", ""),
];

/// What one layer of an element is fastened with.
struct Line {
    element: Message,
    layer: Message,
    rule: Fixing,
    sheets: usize,
    count: u32,
    on_site: u32,
}

/// One size in the whole drawing.
struct Sum {
    rule: Fixing,
    count: u32,
    on_site: u32,
    /// Of one piece.
    price: Option<f64>,
}

const fn title(kind: FixingKind) -> Text {
    match kind {
        FixingKind::Staple => t("Staple", "Klammer"),
        FixingKind::Nail => t("Nail", "Nagel"),
        FixingKind::Screw => t("Screw", "Schraube"),
    }
}

/// Sizes in thousandths, so that they can be put in order.
fn thousandths(values: [f64; 5]) -> [i64; 5] {
    values.map(|value| (value * 1000.0).round() as i64)
}

fn size_key(rule: &Fixing) -> (FixingKind, [i64; 5]) {
    let crown = rule.crown.unwrap_or_default();
    let sizes = [rule.diameter, rule.length, crown, 0.0, 0.0];
    (rule.kind, thousandths(sizes))
}

impl Session {
    fn sheathing_lines(&self, left: &std::collections::BTreeSet<ElementId>) -> Vec<Line> {
        let doc = self.history.state();
        let fastening = self.fastening();
        if fastening.sheets.is_empty() {
            return Vec::new();
        }
        let elements = self.elements_of_parts();
        let mut lines = BTreeMap::new();
        for (id, own) in &fastening.sheets {
            if left.contains(id) {
                continue;
            }
            let home = own.layer.and_then(|(home, at)| {
                let place = doc.constructions.iter().position(|own| own.id == home)?;
                Some((place, doc.constructions.iter().nth(place)?, at))
            });
            let known = elements.get(id);
            let element = match (known, &home) {
                (Some((_, name)), _) => both(|_| name.clone()),
                (None, Some((_, construction, at))) => construction.recipe.unit_name(at.unit),
                (None, None) => Message::new("no element", "kein Element"),
            };
            let layer = match &home {
                Some((_, construction, at)) => layer_name(construction, *at),
                None => self.sheet_name(*id),
            };
            // Elements by their numbers, then what is in none, sheets that nobody knows a place for last.
            let place = known.map_or(u32::MAX, |(number, _)| *number);
            let home = home.map(|(place, _, at)| (place, at));
            // With values of their own the rows on the site are a line for themselves.
            let (count, on_site) = (own.count(), own.on_site());
            let apart = own.rule.site.map_or(0, |_| on_site);
            let site = own.rule.on_site();
            let as_edges = own.on_site_as_edges();
            let site_as_edges = Fixing {
                edge: own.rule.edge,
                ..site.clone()
            };
            let next = apart - as_edges;
            let parts = [
                (
                    &own.rule,
                    count.saturating_sub(apart),
                    on_site - apart,
                    false,
                ),
                (&site, next, next, true),
                (&site_as_edges, as_edges, as_edges, true),
            ];
            for (rule, count, on_site, is_site) in parts.into_iter().filter(|own| own.1 > 0) {
                let spacings = [rule.edge, rule.field, 0.0, 0.0, 0.0];
                let key = (
                    (place, home.is_none(), home),
                    (element.en.clone(), layer.en.clone(), is_site),
                    size_key(rule),
                    thousandths(spacings),
                );
                let line = lines.entry(key).or_insert_with(|| Line {
                    element: element.clone(),
                    layer: layer.clone(),
                    rule: rule.clone(),
                    sheets: 0,
                    count: 0,
                    on_site: 0,
                });
                line.sheets += 1;
                line.count += count;
                line.on_site += on_site;
            }
        }
        lines.into_values().collect()
    }

    /// `OSB 15` of a sheet that is in no layer.
    fn sheet_name(&self, id: ElementId) -> Message {
        let Some(element) = self.history.state().model.element(id) else {
            return Message::new("", "");
        };
        let attributes = &element.attributes;
        let name = match attributes.material.trim() {
            "" => attributes.name.trim(),
            material => material,
        };
        let Kind::Panel { thickness, .. } = &element.kind else {
            return both(|_| name.to_owned());
        };
        both(|language| {
            format!("{name} {}", plain(*thickness, language))
                .trim()
                .to_owned()
        })
    }

    fn sheathing_sums(&self, lines: &[Line]) -> Vec<Sum> {
        let mut sums = BTreeMap::new();
        for line in lines {
            let sum = sums.entry(size_key(&line.rule)).or_insert_with(|| Sum {
                rule: line.rule.clone(),
                count: 0,
                on_site: 0,
                price: self.price_of_one(&line.rule),
            });
            sum.count += line.count;
            sum.on_site += line.on_site;
        }
        sums.into_values().collect()
    }

    /// The price of the row in the list of materials that is called `Staple 1.8x65`, also with blanks around the x, or
    /// just `Staple`.
    fn price_of_one(&self, rule: &Fixing) -> Option<f64> {
        let languages = [Language::English, Language::German];
        let sized = languages.into_iter().flat_map(|language| {
            let title = title(rule.kind).get(language);
            let size = size_text(rule, language);
            [
                format!("{title} {size}"),
                format!("{title} {}", size.replace('x', " x ")),
            ]
        });
        let plain = languages.map(|language| title(rule.kind).get(language).to_owned());
        self.price_by_name(sized.chain(plain))
    }

    fn sheathing_table(&self, lines: &[Line], sums: &[Sum], language: Language) -> Table {
        let measure = |value: f64| Cell::Number {
            value,
            decimals: u8::from((value - value.round()).abs() > 0.005),
        };
        let text = |text: &str| Cell::Text(text.to_owned());
        let sizes = |rule: &Fixing| {
            [
                text(title(rule.kind).get(language)),
                Cell::Text(size_text(rule, language)),
                rule.crown.map_or(Cell::Empty, measure),
            ]
        };
        let numbers = |count: u32, on_site: u32| {
            let on_site = (on_site > 0).then(|| Cell::Integer(on_site.into()));
            [Cell::Integer(count.into()), on_site.unwrap_or(Cell::Empty)]
        };
        let amount = |value: Option<f64>| match value {
            Some(value) => Cell::Number { value, decimals: 2 },
            None => Cell::Empty,
        };
        let data = lines.iter().map(|line| {
            let first = [&line.element, &line.layer].map(|own| text(own.get(language)));
            let spacings = [line.rule.edge, line.rule.field].map(measure);
            let sheets = Cell::Integer(i64::try_from(line.sheets).unwrap_or(i64::MAX));
            let cells = first.into_iter().chain(sizes(&line.rule)).chain(spacings);
            let cells = cells.chain([sheets]);
            let cells = cells.chain(numbers(line.count, line.on_site));
            cells.chain([Cell::Empty, Cell::Empty]).collect()
        });
        let below = sums.iter().map(|sum| {
            let first = [text(t("Sum", "Summe").get(language)), Cell::Empty];
            let cells = first.into_iter().chain(sizes(&sum.rule));
            let cells = cells.chain([const { Cell::Empty }; 3]);
            let cells = cells.chain(numbers(sum.count, sum.on_site));
            let all = sum.price.map(|price| price * f64::from(sum.count));
            cells.chain([sum.price, all].map(amount)).collect()
        });
        let mut rows: Vec<Vec<Cell>> = data.chain(below).collect();
        let mut columns = COLUMNS.to_vec();
        if sums.iter().all(|sum| sum.price.is_none()) {
            let shown = COLUMNS.len() - 2;
            columns.truncate(shown);
            rows.iter_mut().for_each(|row| row.truncate(shown));
        }
        Table {
            columns,
            rows,
            totals: Vec::new(),
        }
    }

    pub(crate) fn list_sheathing(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let (left, note) = self
            .history
            .state()
            .output("purchase", self.fastening().sheets.keys().copied());
        let lines = self.sheathing_lines(&left);
        let sums = self.sheathing_sums(&lines);
        if let Some(path) = args.text("path") {
            let table = self.sheathing_table(&lines, &sums, self.csv.language);
            let mut table = ListTable::from(&table);
            table.title = Message::new("Fastening of sheets", "Befestigung der Platten");
            table.notes.push(Message::from(HEAD));
            self.write_list(&PathBuf::from(path), &table, args)?;
        }
        let of_rule = |rule: &Fixing, count: u32, on_site: u32| -> Value {
            json!({
                "kind": kind_key(rule.kind),
                "diameter": rule.diameter,
                "length": rule.length,
                "crown": rule.crown,
                "quantity": count,
                "on_site": on_site,
            })
        };
        let with = |mut value: Value, more: Value| {
            if let (Some(value), Value::Object(more)) = (value.as_object_mut(), more) {
                value.extend(more);
            }
            value
        };
        let rows = lines.iter().map(|line| {
            let more = json!({
                "element": line.element.en,
                "layer": line.layer.en,
                "edge": line.rule.edge,
                "field": line.rule.field,
                "sheets": line.sheets,
            });
            with(of_rule(&line.rule, line.count, line.on_site), more)
        });
        let below = sums.iter().map(|sum| {
            let price = sum.price.map(|price| json!({ "price_each": price }));
            let own = of_rule(&sum.rule, sum.count, sum.on_site);
            with(own, price.unwrap_or_default())
        });
        let mut notes = vec![Message::from(HEAD)];
        notes.extend(note);
        if lines.is_empty() && left.is_empty() {
            notes = vec![Message::new(
                "No sheet of the drawing is fastened by a rule, so the list is empty. `sheathing` gives a layer one.",
                "Keine Platte der Zeichnung ist nach einer Regel befestigt, die Liste ist leer. Mit „beplankung“ bekommt eine Schicht eine.",
            )];
        }
        Ok(Outcome {
            value: json!({
                "sheathing": rows.collect::<Vec<_>>(),
                "sums": below.collect::<Vec<_>>(),
            }),
            notes,
            ..Outcome::default()
        })
    }
}
