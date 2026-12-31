use frato_command::{Cell, Column, Language, Message, Table, Text, number};
use frato_lists::ListTable;

use super::{EnergySettings, INPUTS, INSIDE, Loss, OUTSIDE, VOLUME};
use crate::envelope::{AS_DRAWN, Envelope, cell, column};
use crate::specs::t;

const PROOF: Text = t(
    "For planning only: not an energy certificate or proof of compliance, not for grants or for sizing a heating system.",
    "Nur zur Planung: kein Energieausweis oder Nachweis, nicht für Förderanträge oder zur Auslegung der Heizung.",
);
const FACTORS: Text = t(
    "Seasonal temperature factors also used for the coldest day. Source: EnEV 2007, annex 1 table 3 and annex 3 no. 8. Indoor preset: Umweltbundesamt advice.",
    "Die Temperaturfaktoren der Heizperiode gelten hier auch am kältesten Tag. Quelle: EnEV 2007, Anlage 1 Tabelle 3 und Anlage 3 Nr. 8. Innenvorgabe: Empfehlung des Umweltbundesamts.",
);
const KNOWN: Text = t(
    "Known transmission loss (incomplete)",
    "Bekannter Transmissionswärmeverlust (unvollständig)",
);
const TYPED: Text = t("Typed", "Eingetragen");
const PRESET: Text = t("Preset", "Vorgabe");
const NOT_SET: Text = t("Not set", "Nicht gesetzt");

/// Do not round a typed rate to a different case of the ventilation formula.
fn input_text(value: f64, language: Language) -> String {
    let decimal = value.to_string();
    let text = if decimal.len() > 25 {
        format!("{value:e}")
    } else {
        decimal
    };
    match language {
        Language::English => text,
        Language::German => text.replace('.', ","),
    }
}

fn input_cell(value: Option<f64>, language: Language) -> Cell {
    let Some(value) = value else {
        return Cell::Empty;
    };
    let decimal = value.to_string();
    let places = decimal
        .split_once('.')
        .map_or(0, |(_, fraction)| fraction.len());
    // Excel only represents 15 significant digits in a numeric cell. Preserve the typed input
    // as text when its exact decimal representation does not fit.
    let significant = decimal
        .chars()
        .filter(char::is_ascii_digit)
        .skip_while(|digit| *digit == '0')
        .count();
    if significant <= 15 && places <= 15 {
        return cell(Some(value), u8::try_from(places).unwrap_or_default());
    }
    Cell::Text(input_text(value, language))
}

pub(super) fn say_inputs(inputs: &EnergySettings) -> impl Iterator<Item = Message> + '_ {
    INPUTS.iter().map(|input| {
        let say = |language| {
            let label = input.label().get(language);
            let Some(value) = inputs.effective(input) else {
                return format!("{label}: {}", NOT_SET.get(language));
            };
            let origin = if inputs.given(input).is_some() {
                TYPED
            } else {
                PRESET
            };
            format!(
                "{label}: {} {} ({})",
                input_text(value, language),
                input.unit,
                origin.get(language)
            )
        };
        Message::new(say(Language::English), say(Language::German))
    })
}

pub(super) fn notes(loss: &Loss<'_>, inputs: &EnergySettings, envelope: &Envelope) -> Vec<Message> {
    let mut notes = Vec::new();
    if inputs.given(&VOLUME).is_none() {
        notes.push(Message::new(
            "No ventilation loss or heating load: enter the heated gross volume (Ve); room air volume is not available.",
            "Kein Lüftungswärmeverlust und keine Heizlast: beheiztes Bruttovolumen (Ve) eingeben; das Luftvolumen der Räume steht nicht zur Verfügung.",
        ));
    }
    if inputs.given(&OUTSIDE).is_none() {
        notes.push(Message::new(
            "No heating load: enter the outdoor design temperature.",
            "Keine Heizlast: Auslegungs-Außentemperatur eingeben.",
        ));
    }
    if !loss.missing_u.is_empty() {
        let names = |language| {
            loss.missing_u
                .iter()
                .take(12)
                .map(|(part, _)| part.get(language))
                .collect::<Vec<_>>()
                .join(", ")
        };
        let more = loss.missing_u.len().saturating_sub(12);
        let suffix = if more > 0 {
            format!(" (+{more})")
        } else {
            String::new()
        };
        notes.push(Message::new(
            format!("No total transmission loss, heating load or shares. Missing U-values: {}{suffix}.", names(Language::English)),
            format!("Kein gesamter Transmissionswärmeverlust, keine Heizlast oder Anteile. Fehlende U-Werte: {}{suffix}.", names(Language::German)),
        ));
    }
    if loss.area == 0.0 {
        notes.push(Message::new(
            "No transmission loss per m²: no parts towards unheated spaces, air or ground.",
            "Kein Transmissionswärmeverlust je m²: keine Bauteile zu unbeheizten Räumen, Außenluft oder Erdreich.",
        ));
    }
    if envelope.heated_attic {
        notes.push(Message::new(
            "A heated attic without an airtight layer can have an air change rate of 1.0 per hour; enter it if appropriate.",
            "Ein beheiztes Dachgeschoss ohne luftdichte Schicht kann einen Luftwechsel von 1,0 je Stunde haben; bei Bedarf eintragen.",
        ));
    }
    notes.extend(
        envelope
            .notes
            .iter()
            .chain(&envelope.house)
            .chain(&envelope.extra)
            .cloned(),
    );
    notes.extend([
        Message::from(AS_DRAWN),
        Message::from(FACTORS),
        Message::from(PROOF),
    ]);
    notes
}

pub(super) fn on_screen(loss: &Loss<'_>, inputs: &EnergySettings) -> Vec<Message> {
    let mut notes: Vec<_> = say_inputs(inputs).collect();
    notes.extend(numbers(loss, inputs).into_iter().filter_map(|line| {
        let value = line.value?;
        let say = |lang| {
            format!(
                "{}: {} {}",
                line.label.get(lang),
                number(value, line.decimals.into(), lang),
                line.unit
            )
        };
        Some(Message::new(say(Language::English), say(Language::German)))
    }));
    notes
}

struct Line {
    label: Text,
    value: Option<f64>,
    decimals: u8,
    unit: &'static str,
}

fn numbers(loss: &Loss<'_>, inputs: &EnergySettings) -> [Line; 9] {
    let line = |label, value, decimals, unit| Line {
        label,
        value,
        decimals,
        unit,
    };
    [
        line(
            t("Area counted", "Angerechnete Fläche"),
            Some(loss.area),
            2,
            "m²",
        ),
        line(
            t("Thermal bridges (ΔU × area)", "Wärmebrücken (ΔU × Fläche)"),
            Some(loss.bridges),
            2,
            "W/K",
        ),
        line(
            if loss.assumed_air_share {
                t(
                    "Ventilation factor k (0.272 × n)",
                    "Lüftungsfaktor k (0,272 × n)",
                )
            } else {
                t(
                    "Ventilation factor k (EnEV 2007)",
                    "Lüftungsfaktor k (EnEV 2007)",
                )
            },
            loss.h_v.map(|_| loss.k),
            4,
            "W/(m³K)",
        ),
        line(
            t(
                "Ventilation loss H_V (k × Ve)",
                "Lüftungswärmeverlust H_V (k × Ve)",
            ),
            loss.h_v,
            2,
            "W/K",
        ),
        line(
            t("Transmission loss H_T", "Transmissionswärmeverlust H_T"),
            loss.h_t,
            2,
            "W/K",
        ),
        line(
            KNOWN,
            loss.h_t.is_none().then_some(loss.h_t_known),
            2,
            "W/K",
        ),
        line(
            t("Transmission per m² H′_T", "Transmission je m² H′_T"),
            loss.per_m2,
            3,
            "W/(m²K)",
        ),
        line(
            t(
                "Temperature difference (inside − outside)",
                "Temperaturunterschied (innen − außen)",
            ),
            inputs
                .given(&OUTSIDE)
                .zip(inputs.effective(&INSIDE))
                .map(|(out, inside)| inside - out),
            2,
            "K",
        ),
        line(
            t("Heating load estimate", "Geschätzte Heizlast"),
            loss.load_kw,
            2,
            "kW",
        ),
    ]
}

const PARTS: [Column; 7] = [
    column("part", "Part", "Bauteil", ""),
    column("name", "Name", "Name", ""),
    column("borders", "Other side", "Andere Seite", ""),
    column("net_m2", "Net area", "Nettofläche", "m²"),
    column("u_value", "U-value", "U-Wert", "W/(m²K)"),
    column("factor", "Factor", "Faktor", ""),
    column("w_per_k", "Area × U × F", "Fläche × U × F", "W/K"),
];

pub(super) fn tables(
    loss: &Loss<'_>,
    inputs: &EnergySettings,
    notes: &[Message],
    language: Language,
) -> [ListTable; 4] {
    let word = |text: Text| Cell::Text(text.get(language).to_owned());
    let table = |title: Text, columns: &[Column], rows| {
        let mut table = ListTable::from(&Table {
            columns: columns.to_vec(),
            rows,
            totals: Vec::new(),
        });
        table.title = Message::from(title);
        table
    };
    let settings = table(
        t("Inputs", "Eingaben"),
        &[
            column("what", "Input", "Eingabe", ""),
            column("value", "Value", "Wert", ""),
            column("unit", "Unit", "Einheit", ""),
            column("source", "Source", "Herkunft", ""),
        ],
        INPUTS
            .iter()
            .map(|input| {
                let source = if inputs.given(input).is_some() {
                    TYPED
                } else if input.preset.is_some() {
                    PRESET
                } else {
                    NOT_SET
                };
                vec![
                    word(input.label()),
                    input_cell(inputs.effective(input), language),
                    Cell::Text(input.unit.to_owned()),
                    word(source),
                ]
            })
            .collect(),
    );
    let parts = table(
        t("Parts", "Bauteile"),
        &PARTS,
        loss.parts
            .iter()
            .map(|part| {
                vec![
                    Cell::Text(part.row.part.get(language).to_owned()),
                    Cell::Text(part.row.name.clone()),
                    word(part.row.border.word()),
                    cell(Some(part.area), 3),
                    // A typed value stays exact; a reckoned one has more digits than a sheet holds.
                    match input_cell(part.u, language) {
                        Cell::Text(_) => cell(part.u, 3),
                        exact => exact,
                    },
                    cell(Some(part.factor), 1),
                    cell(part.watts, 2),
                ]
            })
            .collect(),
    );
    let sums = table(
        t("Heat loss", "Wärmeverlust"),
        &[
            column("what", "Calculation", "Rechnung", ""),
            column("value", "Value", "Wert", ""),
            column("unit", "Unit", "Einheit", ""),
        ],
        numbers(loss, inputs)
            .into_iter()
            .filter(|line| line.label != KNOWN || line.value.is_some())
            .map(|line| {
                vec![
                    word(line.label),
                    cell(line.value, line.decimals),
                    Cell::Text(line.unit.to_owned()),
                ]
            })
            .collect(),
    );
    let mut shares = table(
        t("Shares and notes", "Anteile und Hinweise"),
        &[
            column("of", "Through", "Über", ""),
            column("w_per_k", "Heat loss", "Wärmeverlust", "W/K"),
            column("percent", "Share", "Anteil", "%"),
        ],
        loss.shares()
            .map(|(kind, watts, percent)| {
                vec![
                    word(kind.words().1),
                    cell(Some(watts), 2),
                    cell(Some(percent), 1),
                ]
            })
            .collect(),
    );
    shares.notes.extend_from_slice(notes);
    [settings, parts, sums, shares]
}
