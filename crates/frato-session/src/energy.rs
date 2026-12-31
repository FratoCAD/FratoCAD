//! Heat loss from the parts of the drawn envelope. See docs/specs/energy.md, stage A.
mod file;
mod report;

pub(crate) use file::present;

use std::collections::{BTreeMap, BTreeSet};
use std::ops::RangeInclusive;
use std::path::Path;

use frato_command::{
    CommandError, CommandGroup, CommandSpec, Fallback, Message, Outcome, ParamKind, ParamSpec, Text,
};
use serde_json::{Value, json};

use crate::borders::{Border, ColdSide, Part};
use crate::doc::Doc;
use crate::envelope::{BoundaryGap, Envelope, Kind, Row};
use crate::lists::LANGUAGE;
use crate::modules::Module;
use crate::params::{Args, bad};
use crate::recipe::Recipe;
use crate::session::Session;
use crate::specs::{p, spec, t};

pub(crate) static MODULE: Module = Module {
    specs: &[LIST, SET],
    run: |session, id, args| match id {
        "list.energy" => session.list_energy(args),
        "energy.set" => session.energy_set(args),
        _ => Err(CommandError::Unknown(id.to_owned())),
    },
    available: |session, id, _| {
        if id == "list.energy" {
            session.need_elements()
        } else {
            Ok(())
        }
    },
};

const LIST: CommandSpec = spec(
    "list.energy",
    t("energylist", "energieliste"),
    t("Building heat loss", "Wärmeverlust des Gebäudes"),
    t(
        "Estimates heat loss and heating load from the drawn parts around heated rooms. Optionally writes CSV, Excel or PDF.",
        "Schätzt Wärmeverlust und Heizlast aus den gezeichneten Bauteilen um beheizte Räume. Schreibt auf Wunsch CSV, Excel oder PDF.",
    ),
    CommandGroup::List,
    None,
    &[
        p("path", "File", "Datei", ParamKind::Path, Fallback::Optional),
        LANGUAGE,
    ],
);

const SET: CommandSpec = spec(
    "energy.set",
    t("energydata", "energiewerte"),
    t("Set heat loss inputs", "Werte für Wärmeverlust setzen"),
    t(
        "Sets the heat loss inputs of the project. Omitted values stay as they are; an empty text clears a value. Without inputs, shows the current values.",
        "Setzt die Werte für den Wärmeverlust des Projekts. Weggelassene Werte bleiben, ein leerer Text nimmt einen Wert weg. Ohne Eingaben zeigt der Befehl die aktuellen Werte.",
    ),
    CommandGroup::Edit,
    None,
    &[
        BRIDGES.param,
        AIR_CHANGE.param,
        INSIDE.param,
        OUTSIDE.param,
        VOLUME.param,
    ],
);

struct Input {
    param: ParamSpec,
    limits: RangeInclusive<f64>,
    preset: Option<f64>,
    unit: &'static str,
}

const fn input(
    key: &'static str,
    en: &'static str,
    de: &'static str,
    limits: RangeInclusive<f64>,
    preset: Option<f64>,
    unit: &'static str,
) -> Input {
    Input {
        param: p(key, en, de, ParamKind::Text, Fallback::Optional),
        limits,
        preset,
        unit,
    }
}

const BRIDGES: Input = input(
    "thermal_bridges",
    "Thermal bridge surcharge",
    "Wärmebrückenzuschlag",
    0.0..=0.30,
    Some(0.10),
    "W/(m²K)",
);
const AIR_CHANGE: Input = input(
    "air_change",
    "Air changes per hour",
    "Luftwechsel je Stunde",
    0.1..=3.0,
    Some(0.7),
    "1/h",
);
const INSIDE: Input = input(
    "inside",
    "Indoor temperature",
    "Innentemperatur",
    12.0..=26.0,
    Some(20.0),
    "°C",
);
const OUTSIDE: Input = input(
    "outside",
    "Outdoor design temperature",
    "Auslegungs-Außentemperatur",
    -30.0..=5.0,
    None,
    "°C",
);
const VOLUME: Input = input(
    "volume",
    "Heated gross volume",
    "Beheiztes Bruttovolumen",
    10.0..=100_000.0,
    None,
    "m³",
);
const INPUTS: [Input; 5] = [BRIDGES, AIR_CHANGE, INSIDE, OUTSIDE, VOLUME];

impl Input {
    fn key(&self) -> &'static str {
        self.param.name
    }

    fn label(&self) -> Text {
        self.param.label
    }

    fn read(&self, text: &str) -> Result<Option<f64>, CommandError> {
        let text = text.trim();
        if text.is_empty() {
            return Ok(None);
        }
        let value = text.replace(',', ".").parse::<f64>().ok();
        if let Some(value) = value.filter(|value| self.limits.contains(value)) {
            return Ok(Some(value));
        }
        let range = format!(
            "{} to {} {}",
            self.limits.start(),
            self.limits.end(),
            self.unit
        );
        let auf_deutsch = format!(
            "{} bis {} {}",
            self.limits.start(),
            self.limits.end(),
            self.unit
        )
        .replace('.', ",");
        Err(bad(
            self.key(),
            format!("enter a number from {range}, or leave it empty to clear"),
            format!("Zahl von {auf_deutsch} eingeben oder den Wert leer lassen"),
        ))
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct EnergySettings(BTreeMap<&'static str, f64>);

impl EnergySettings {
    fn given(&self, input: &Input) -> Option<f64> {
        self.0.get(input.key()).copied()
    }

    fn effective(&self, input: &Input) -> Option<f64> {
        self.given(input).or(input.preset)
    }

    fn apply(&mut self, args: &Args) -> Result<(), CommandError> {
        for input in &INPUTS {
            if let Some(text) = args.text(input.key()) {
                if let Some(value) = input.read(text)? {
                    self.0.insert(input.key(), value);
                } else {
                    self.0.remove(input.key());
                }
            }
        }
        Ok(())
    }

    fn answer(&self) -> Value {
        let mut values: serde_json::Map<String, Value> = INPUTS
            .iter()
            .map(|input| (input.key().to_owned(), json!(self.effective(input))))
            .collect();
        let presets: Vec<_> = INPUTS
            .iter()
            .filter(|input| input.preset.is_some() && self.given(input).is_none())
            .map(Input::key)
            .collect();
        values.insert("preset".to_owned(), json!(presets));
        Value::Object(values)
    }
}

impl Session {
    fn energy_set(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let before = &self.history.state().energy;
        let mut settings = before.clone();
        settings.apply(args)?;
        let value = json!({"values": settings.answer()});
        let mut outcome = if &settings == before {
            Outcome::default()
        } else {
            self.edit(Message::from(SET.label), None, move |doc, _| {
                doc.energy = settings;
                Ok(())
            })?
        };
        outcome.value = value;
        outcome
            .notes
            .extend(report::say_inputs(&self.history.state().energy));
        Ok(outcome)
    }

    fn list_energy(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let language = self.list_language(args);
        let envelope = self.envelope(&self.rooms(), language)?;
        let inputs = &self.history.state().energy;
        let loss = Loss::of(&envelope, inputs, self.history.state());
        let mut notes = report::notes(&loss, inputs, &envelope);
        notes.extend(crate::envelope::air_below(&envelope.rows));
        if loss.gaps.iter().any(|gap| gap.holds_back) {
            notes.push(Message::new(
                "Incomplete envelope: no total transmission loss, heating load or shares.",
                "Hülle unvollständig: kein gesamter Transmissionswärmeverlust, keine Heizlast oder Anteile.",
            ));
        }
        notes.extend(loss.gaps.iter().map(BoundaryGap::note));
        if let Some(path) = args.text("path") {
            self.write_blocks(
                Path::new(path),
                report::tables(&loss, inputs, &notes, language),
                language,
            )?;
        }
        let mut summary = report::on_screen(&loss, inputs);
        summary.extend(notes);
        Ok(Outcome {
            value: loss.answer(inputs),
            notes: summary,
            ..Outcome::default()
        })
    }
}

/// A part's temperature correction is decided by what lies beyond it, not by orientation or its label.
fn factor(row: &Row) -> f64 {
    match row.border {
        Border::Outside => 1.0,
        Border::Ground => 0.6,
        Border::Neighbour | Border::Heated => 0.0,
        Border::Unheated => match row.cold_side {
            ColdSide::Loft => 0.8,
            ColdSide::Cellar => 0.6,
            ColdSide::Other => 0.5,
        },
    }
}

/// EnEV 2007, annex 3 no. 8.2, table 2. At other rates assume 80% of gross volume is air.
fn ventilation_factor(rate: f64) -> (f64, bool) {
    match rate {
        1.0 => (0.270, false),
        0.7 => (0.190, false),
        0.6 => (0.163, false),
        _ => (0.272 * rate, true),
    }
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Share {
    Wall,
    Window,
    Door,
    Roof,
    Ceiling,
    Floor,
    Body,
    Bridges,
    Air,
}

impl Share {
    fn of(row: &Row) -> Self {
        match row.kind {
            Kind::Wall => Self::Wall,
            Kind::Opening if row.is_door => Self::Door,
            Kind::Opening => Self::Window,
            Kind::Roof => Self::Roof,
            Kind::Floor if row.is_ceiling => Self::Ceiling,
            Kind::Floor => Self::Floor,
            Kind::Body => Self::Body,
        }
    }

    fn words(self) -> (&'static str, Text) {
        match self {
            Self::Wall => ("walls", t("Walls", "Wände")),
            Self::Window => ("windows", t("Windows", "Fenster")),
            Self::Door => ("doors", t("Doors", "Türen")),
            Self::Roof => ("roof", t("Roof", "Dach")),
            Self::Ceiling => ("ceilings", t("Ceilings", "Decken")),
            Self::Floor => ("floor", t("Floor", "Boden")),
            Self::Body => ("bodies", t("Other parts", "Andere Bauteile")),
            Self::Bridges => ("thermal_bridges", t("Thermal bridges", "Wärmebrücken")),
            Self::Air => ("air", t("Air", "Lüftung")),
        }
    }
}

struct PartLoss<'a> {
    row: &'a Row,
    area: f64,
    u: Option<f64>,
    factor: f64,
    watts: Option<f64>,
}

impl<'a> PartLoss<'a> {
    fn of(row: &'a Row) -> Self {
        let (area, u) = row.energy_inputs();
        let factor = factor(row);
        let watts = if factor == 0.0 || area == 0.0 {
            Some(0.0)
        } else {
            u.map(|u| area * u * factor)
        };
        Self {
            row,
            area,
            u,
            factor,
            watts,
        }
    }

    fn answer(&self) -> Value {
        json!({
            "part": self.row.part.en, "name": self.row.name, "borders": self.row.border.key(),
            "net_m2": self.area, "u_value": self.u, "factor": self.factor, "w_per_k": self.watts,
        })
    }
}

struct Loss<'a> {
    parts: Vec<PartLoss<'a>>,
    gaps: &'a [BoundaryGap],
    missing_u: Vec<(&'a Message, Vec<u64>)>,
    area: f64,
    bridges: f64,
    h_t_known: f64,
    h_t: Option<f64>,
    per_m2: Option<f64>,
    k: f64,
    assumed_air_share: bool,
    h_v: Option<f64>,
    load_kw: Option<f64>,
    shares: Option<BTreeMap<Share, f64>>,
}

impl<'a> Loss<'a> {
    fn of(envelope: &'a Envelope, inputs: &EnergySettings, doc: &Doc) -> Self {
        let rows = &envelope.rows;
        let gaps = &envelope.gaps;
        let parts: Vec<_> = rows.iter().map(PartLoss::of).collect();
        let area: f64 = parts
            .iter()
            .filter(|part| part.factor > 0.0)
            .map(|part| part.area)
            .sum();
        let bridges = inputs.effective(&BRIDGES).unwrap_or_default() * area;
        let h_t_known = parts.iter().filter_map(|part| part.watts).sum::<f64>() + bridges;
        let mut seen = BTreeSet::new();
        let missing_u: Vec<_> = parts
            .iter()
            .filter(|part| part.watts.is_none())
            .map(|part| part.row)
            .filter(|row| seen.insert(&row.part.en))
            .map(|row| (&row.part, part_elements(doc, row.source)))
            .chain(
                envelope
                    .cold_frames
                    .iter()
                    .map(|frame| (&frame.part, frame.elements.clone())),
            )
            .collect();
        let h_t =
            (missing_u.is_empty() && !gaps.iter().any(|gap| gap.holds_back)).then_some(h_t_known);
        let per_m2 = h_t.filter(|_| area > 0.0).map(|h_t| h_t / area);
        let (k, assumed_air_share) =
            ventilation_factor(inputs.effective(&AIR_CHANGE).unwrap_or_default());
        // Rooms currently report floor area and heights, not clear air volume.
        let h_v = inputs.given(&VOLUME).map(|volume| k * volume);
        let total = h_t.zip(h_v).map(|(h_t, h_v)| h_t + h_v);
        let inside = inputs.effective(&INSIDE).unwrap_or_default();
        let load_kw = total
            .zip(inputs.given(&OUTSIDE))
            .map(|(total, outside)| total * (inside - outside) / 1000.0);
        let shares = total.zip(h_v).map(|(_, air)| {
            let mut shares = BTreeMap::from([(Share::Bridges, bridges), (Share::Air, air)]);
            for part in parts.iter().filter(|part| part.factor > 0.0) {
                *shares.entry(Share::of(part.row)).or_default() += part.watts.unwrap_or_default();
            }
            shares
        });
        Self {
            parts,
            gaps,
            missing_u,
            area,
            bridges,
            h_t_known,
            h_t,
            per_m2,
            k,
            assumed_air_share,
            h_v,
            load_kw,
            shares,
        }
    }

    fn shares(&self) -> impl Iterator<Item = (Share, f64, f64)> + '_ {
        let total = self.h_t.zip(self.h_v).map_or(0.0, |(h_t, h_v)| h_t + h_v);
        self.shares
            .iter()
            .flat_map(|shares| shares.iter())
            .map(move |(&kind, &watts)| (kind, watts, 100.0 * watts / total))
    }

    fn answer(&self, inputs: &EnergySettings) -> Value {
        let missing_u: Vec<_> = self.missing_u.iter().map(|(part, _)| &part.en).collect();
        let missing_details: Vec<_> = self
            .missing_u
            .iter()
            .map(|(part, elements)| json!({"en": part.en, "de": part.de, "elements": elements}))
            .collect();
        let missing_values: Vec<_> = [&OUTSIDE, &VOLUME]
            .into_iter()
            .filter(|input| inputs.given(input).is_none())
            .map(Input::key)
            .collect();
        let shares = self.shares.as_ref().map(|_| {
            self.shares().map(|(kind, watts, percent)| {
            json!({"of": kind.words().0, "w_per_k": watts, "percent": percent})
        }).collect::<Vec<_>>()
        });
        let volume = inputs.given(&VOLUME);
        json!({
            "areas": "as_drawn", "volume_m3": volume, "volume_from": volume.map(|_| "typed"),
            "values": inputs.answer(),
            "states": [{
                "parts": self.parts.iter().map(PartLoss::answer).collect::<Vec<_>>(),
                "area_m2": self.area, "bridges_w_per_k": self.bridges, "h_t_known": self.h_t_known,
                "h_t": self.h_t, "h_t_per_m2": self.per_m2, "h_v": self.h_v, "load_kw": self.load_kw,
                "shares": shares,
            }],
            "missing": {"u_value": missing_u, "values": missing_values, "parts": missing_details,
                "boundaries": self.gaps.iter().map(BoundaryGap::value).collect::<Vec<_>>()},
        })
    }
}

/// A rough opening without its own window is found by its frame, or the wall it is cut into.
fn part_elements(doc: &Doc, part: Part) -> Vec<u64> {
    if let Part::Body(id) = part {
        return vec![id.0];
    }
    let all = &doc.constructions;
    if let Part::Opening(number) = part
        && let Some(window) = all.iter().find(|own| {
            matches!(&own.recipe, Recipe::Window(plan) if plan.opening == Some(number))
                && own.parts().next().is_some()
        })
    {
        return window.parts().map(|(_, id)| id.0).collect();
    }
    for own in all.iter() {
        let wall = match (&own.recipe, part) {
            (Recipe::Walls(plan), Part::Wall(number)) if plan.wall(number).is_some() => {
                Some((plan, number, None))
            }
            (Recipe::Walls(plan), Part::Opening(number)) => plan
                .set
                .openings
                .iter()
                .find(|opening| opening.id.0 == number)
                .map(|opening| (plan, opening.wall.0, Some(number))),
            (Recipe::Floor(plan), Part::Floor(number)) if plan.number == number => {
                return own.parts().map(|(_, id)| id.0).collect();
            }
            (
                Recipe::Roof(plan),
                Part::Roof(number, _)
                | Part::Ceiling(number)
                | Part::RoofWindow(number, _)
                | Part::Dormer(number, ..)
                | Part::DormerWindow(number, _),
            ) if plan.number == number => {
                return own.parts().map(|(_, id)| id.0).collect();
            }
            _ => None,
        };
        if let Some((plan, number, opening)) = wall {
            let on_wall = || {
                own.part_keys()
                    .filter(|(key, _)| plan.wall_of(key) == Some(number))
            };
            if let Some(opening) = opening {
                let key = format!("o{opening}");
                let frame: Vec<_> = on_wall()
                    .filter(|(part, _)| part.split('/').nth(2) == Some(key.as_str()))
                    .map(|(_, id)| id.0)
                    .collect();
                if !frame.is_empty() {
                    return frame;
                }
            }
            return on_wall().map(|(_, id)| id.0).collect();
        }
    }
    Vec::new()
}
