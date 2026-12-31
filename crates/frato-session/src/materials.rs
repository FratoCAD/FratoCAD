//! The list of materials in the drawing: `material.set`, `material.delete`, `material.list` and the files.
//!
//! The rows of the drawing are document data, undone with the model and saved in its file; the
//! rows of the user's profile and the ones that ship lie below them (`frato-materials`). Specified
//! in `docs/specs/materials.md`.

use std::collections::BTreeMap;
use std::path::PathBuf;

use frato_command::{
    Choice, CommandError, CommandGroup, CommandSpec, Fallback, Language, Message, Outcome,
    ParamKind, colour, plural,
};
use frato_materials::{
    Grain, Kind, Layer, MAX_CAPACITY, MAX_LAMBDA, MAX_MU, MAX_ROWS, MAX_SD, Material, Materials,
    Price, Reading, Unit, from_csv, number_text, number_words, numbers_text, pairs_text,
    parse_numbers, parse_pairs, parse_range, range_text, read_number, thousands_mark, to_csv,
};
use serde_json::{Value, json};

use crate::commands::{colour_of, refused};
use crate::handed_on::{self, only_in_program};
use crate::modules::Module;
use crate::params::{Args, bad, need, shorten};
use crate::session::Session;
use crate::specs::{choice, p, spec, t};

/// Most lines that a note names.
const MOST_NAMED: usize = 10;

pub(crate) static MODULE: Module = Module {
    specs: SPECS,
    run: |session, id, args| match id {
        "material.set" => session.material_set(args),
        "material.delete" => session.material_delete(args),
        "material.keep" => session.material_keep(args),
        "material.list" => session.material_list(args),
        "file.export_materials" => session.export_materials(args),
        "file.import_materials" => session.import_materials(args),
        _ => Err(CommandError::Unknown(id.to_owned())),
    },
    available: |_, _, _| Ok(()),
};

static KINDS: [Choice; 14] = {
    const fn of(kind: Kind) -> Choice {
        Choice {
            also: kind.also(),
            ..choice(kind.key(), kind.label_en(), kind.label_de())
        }
    }
    [
        of(Kind::Solid),
        of(Kind::Glued),
        of(Kind::Sheet),
        of(Kind::Insulation),
        of(Kind::Membrane),
        of(Kind::Gypsum),
        of(Kind::Mineral),
        of(Kind::Masonry),
        of(Kind::Concrete),
        of(Kind::Plaster),
        of(Kind::Covering),
        of(Kind::Steel),
        of(Kind::Glass),
        of(Kind::Other),
    ]
};

static GRAINS: [Choice; 6] = {
    const fn of(grain: Grain) -> Choice {
        Choice {
            also: grain.also(),
            ..choice(grain.key(), grain.label_en(), grain.label_de())
        }
    }
    [
        of(Grain::Timber),
        of(Grain::Glued),
        of(Grain::Planks),
        of(Grain::Strands),
        of(Grain::Board),
        of(Grain::Plain),
    ]
};

static UNITS: [Choice; 4] = {
    const fn of(unit: Unit, en: &'static str, de: &'static str) -> Choice {
        Choice {
            also: unit.also(),
            ..choice(unit.key(), en, de)
        }
    }
    [
        of(Unit::CubicMetre, "per cubic metre", "je Kubikmeter"),
        of(Unit::SquareMetre, "per square metre", "je Quadratmeter"),
        of(Unit::Metre, "per metre", "je Meter"),
        of(Unit::Piece, "per piece", "je Stück"),
    ]
};

static LANGUAGES: [Choice; 2] = [
    choice(
        "de",
        "German (; and decimal comma)",
        "Deutsch (; und Dezimalkomma)",
    ),
    choice(
        "en",
        "English (, and decimal point)",
        "Englisch (, und Dezimalpunkt)",
    ),
];

const NAME: frato_command::ParamSpec = p(
    "name",
    "Name of the material",
    "Name des Materials",
    ParamKind::Text,
    Fallback::Required,
);

const PATH: frato_command::ParamSpec =
    p("path", "File", "Datei", ParamKind::Path, Fallback::Required);

static SPECS: &[CommandSpec] = &[
    spec(
        "material.set",
        t("materialrow", "materialzeile"),
        t("Set a material", "Material festlegen"),
        t(
            "Sets a row of the list of materials in this drawing: density for the weight, values for heat and moisture, usual sections, thicknesses, sheet sizes and stock lengths, price, colour and grain. A row of the same name is replaced; what is left out keeps the value of the row that is found now. A new row needs a density.",
            "Legt eine Zeile der Materialliste in dieser Zeichnung fest: Rohdichte für das Gewicht, Werte für Wärme und Feuchte, übliche Querschnitte, Dicken, Plattenformate und Lagerlängen, Preis, Farbe und Maserung. Eine Zeile gleichen Namens wird ersetzt; was fehlt, bleibt wie in der Zeile, die jetzt gefunden wird. Eine neue Zeile braucht eine Rohdichte.",
        ),
        CommandGroup::List,
        None,
        &[
            NAME,
            p(
                "name_de",
                "German name",
                "Deutscher Name",
                ParamKind::Text,
                Fallback::Optional,
            ),
            p(
                "aliases",
                "Other names, separated by ; (a * stands for any text)",
                "Weitere Namen, getrennt durch ; (* steht für beliebigen Text)",
                ParamKind::Text,
                Fallback::Optional,
            ),
            p(
                "kind",
                "Kind",
                "Art",
                ParamKind::Choice(&KINDS),
                Fallback::Optional,
            ),
            p(
                "class",
                "Strength class, like C24",
                "Festigkeitsklasse, zum Beispiel C24",
                ParamKind::Text,
                Fallback::Optional,
            ),
            p(
                "density",
                "Density in kg/m3",
                "Rohdichte in kg/m³",
                ParamKind::Amount,
                Fallback::Optional,
            ),
            p(
                "lambda",
                "Thermal conductivity in W/(mK), design value; 0 takes it away",
                "Wärmeleitfähigkeit in W/(mK), Bemessungswert; 0 entfernt sie",
                ParamKind::Amount,
                Fallback::Optional,
            ),
            p(
                "mu",
                "Resistance to water vapour µ, one number or moist and dry, like 20/50",
                "Diffusionswiderstandszahl µ, eine Zahl oder feucht und trocken, zum Beispiel 20/50",
                ParamKind::Text,
                Fallback::Optional,
            ),
            p(
                "heat_capacity",
                "Heat capacity in J/(kgK); 0 takes it away",
                "Wärmekapazität in J/(kgK); 0 entfernt sie",
                ParamKind::Amount,
                Fallback::Optional,
            ),
            p(
                "sd",
                "sd value of a foil in m, like 2 or 0.25/25",
                "sd-Wert einer Folie in m, zum Beispiel 2 oder 0,25/25",
                ParamKind::Text,
                Fallback::Optional,
            ),
            p(
                "sections",
                "Usual sections, like 60x120 80x160",
                "Übliche Querschnitte, zum Beispiel 60x120 80x160",
                ParamKind::Text,
                Fallback::Optional,
            ),
            p(
                "thicknesses",
                "Usual thicknesses in mm, like 15 18 22",
                "Übliche Dicken in mm, zum Beispiel 15 18 22",
                ParamKind::Text,
                Fallback::Optional,
            ),
            p(
                "sheets",
                "Usual sheet sizes, like 2500x1250",
                "Übliche Plattenformate, zum Beispiel 2500x1250",
                ParamKind::Text,
                Fallback::Optional,
            ),
            p(
                "stock_lengths",
                "Stock lengths in mm, like 5000 13000",
                "Lagerlängen in mm, zum Beispiel 5000 13000",
                ParamKind::Text,
                Fallback::Optional,
            ),
            p(
                "price",
                "Price in your currency, per the unit",
                "Preis in deiner Währung, je Einheit",
                ParamKind::Amount,
                Fallback::Optional,
            ),
            p(
                "unit",
                "What the price is for",
                "Wofür der Preis gilt",
                ParamKind::Choice(&UNITS),
                Fallback::Optional,
            ),
            p(
                "clear_price",
                "Take the price away",
                "Preis entfernen",
                ParamKind::Flag,
                Fallback::Flag(false),
            ),
            p(
                "colour",
                "Colour, like red or #a0522d",
                "Farbe, zum Beispiel Rot oder #a0522d",
                ParamKind::Text,
                Fallback::Optional,
            ),
            p(
                "grain",
                "Grain in the 3D view",
                "Maserung in der 3D-Ansicht",
                ParamKind::Choice(&GRAINS),
                Fallback::Optional,
            ),
            p(
                "source",
                "Where the values come from",
                "Woher die Werte stammen",
                ParamKind::Text,
                Fallback::Optional,
            ),
        ],
    ),
    spec(
        "material.delete",
        t("materialdrop", "materialzeilelöschen"),
        t("Delete a material", "Material löschen"),
        t(
            "Deletes the row of this name from this drawing. The rows of the profile and the ones that ship stay; a row of the drawing hides them.",
            "Löscht die Zeile dieses Namens aus dieser Zeichnung. Die Zeilen des Profils und die mitgelieferten bleiben; eine Zeile der Zeichnung verdeckt sie.",
        ),
        CommandGroup::List,
        None,
        &[
            NAME,
            p(
                "kept",
                "Delete the row that is kept for all drawings",
                "Die Zeile löschen, die für alle Zeichnungen gemerkt ist",
                ParamKind::Flag,
                Fallback::Flag(false),
            ),
        ],
    ),
    spec(
        "material.keep",
        t("keepmaterial", "materialmerken"),
        t("Keep a material", "Material merken"),
        t(
            "Keeps the row of this name, as this drawing knows it with its price, in your profile for all drawings. A kept row of the same name is replaced. Only in the window; an agent cannot do it.",
            "Merkt die Zeile dieses Namens, so wie diese Zeichnung sie mit ihrem Preis kennt, in deinem Profil für alle Zeichnungen. Eine gemerkte Zeile gleichen Namens wird ersetzt. Nur im Fenster; ein Agent kann es nicht.",
        ),
        CommandGroup::List,
        None,
        &[NAME],
    ),
    spec(
        "material.list",
        t("materials", "materialien"),
        t("List the materials", "Materialien auflisten"),
        t(
            "Gives the rows of the list of materials that this drawing and your profile know; with `shipped` the ones that ship too. Changes nothing.",
            "Gibt die Zeilen der Materialliste, die diese Zeichnung und dein Profil kennen; mit `shipped` auch die mitgelieferten. Ändert nichts.",
        ),
        CommandGroup::List,
        None,
        &[p(
            "shipped",
            "Also the rows that ship",
            "Auch die mitgelieferten Zeilen",
            ParamKind::Flag,
            Fallback::Flag(false),
        )],
    ),
    spec(
        "file.export_materials",
        t("materialout", "materialaus"),
        t("Write the materials", "Materialien schreiben"),
        t(
            "Writes all rows of the list of materials as a CSV file that Excel opens, in German (; and decimal comma) or English (, and decimal point).",
            "Schreibt alle Zeilen der Materialliste als CSV-Datei, die Excel öffnet, deutsch (; und Dezimalkomma) oder englisch (, und Dezimalpunkt).",
        ),
        CommandGroup::File,
        None,
        &[
            PATH,
            p(
                "language",
                "Language of the file",
                "Sprache der Datei",
                ParamKind::Choice(&LANGUAGES),
                Fallback::Optional,
            ),
        ],
    ),
    spec(
        "file.import_materials",
        t("materialin", "materialein"),
        t("Read materials", "Materialien einlesen"),
        t(
            "Reads a CSV file of materials into this drawing. Rows that exist are replaced, the others are added; what the file says just as it is known already changes nothing. One bad line stops it, with its number, and nothing is changed.",
            "Liest eine CSV-Datei mit Materialien in diese Zeichnung. Vorhandene Zeilen werden ersetzt, die anderen kommen hinzu; was in der Datei steht, wie es schon bekannt ist, ändert nichts. Eine fehlerhafte Zeile bricht ab, mit ihrer Nummer, und nichts wird geändert.",
        ),
        CommandGroup::File,
        None,
        &[PATH],
    ),
];

fn too_many() -> CommandError {
    refused(
        format!("A drawing may hold {MAX_ROWS} materials at most."),
        format!("Eine Zeichnung kann höchstens {MAX_ROWS} Materialien enthalten."),
    )
}

fn same(a: &str, b: &str) -> bool {
    a.trim().to_lowercase() == b.trim().to_lowercase()
}

/// Puts the row in the table: the row of the same name is replaced, else it is added.
fn put(rows: &mut Vec<Material>, row: Material) -> Result<(), CommandError> {
    match rows.iter().position(|old| same(&old.name, &row.name)) {
        Some(at) => {
            if let Some(slot) = rows.get_mut(at) {
                *slot = row;
            }
        }
        None if rows.len() >= MAX_ROWS => return Err(too_many()),
        None => rows.push(row),
    }
    Ok(())
}

fn kind_of(key: &str) -> Kind {
    Kind::from_word(key).unwrap_or(Kind::Other)
}

fn grain_of(key: &str) -> Grain {
    Grain::from_word(key).unwrap_or(Grain::Timber)
}

fn unit_of(key: &str) -> Unit {
    Unit::from_word(key).unwrap_or(Unit::CubicMetre)
}

fn wrong_list(name: &str, word: &str) -> CommandError {
    let word = shorten(word);
    bad(
        name,
        format!("\"{word}\" is not right here, see the example in the help"),
        format!("„{word}“ stimmt hier nicht, siehe das Beispiel in der Hilfe"),
    )
}

/// What the answer of `material.list` shows of a row.
pub(crate) fn row_value(row: &Material, layer: Layer) -> Value {
    json!({
        "name": row.name,
        "name_de": row.name_de,
        "aliases": row.aliases,
        "kind": row.kind,
        "class": row.class,
        "density": row.density,
        "lambda": row.lambda,
        "mu": row.mu,
        "heat_capacity": row.capacity,
        "sd": row.sd,
        "sections": row.sections,
        "thicknesses": row.thicknesses,
        "sheets": row.sheets,
        "stock": row.stock,
        "price": row.price.map(|p| p.amount),
        "unit": row.price.map(|p| p.unit),
        "colour": row.colour,
        "grain": row.grain,
        "source": row.source,
        "layer": match layer {
            Layer::Drawing => "drawing",
            Layer::Profile => "profile",
            Layer::Folder => "folder",
            Layer::Own => "own",
        },
    })
}

/// The numbers of `material.set`, read as in a file: with the marks of the language that is spoken.
#[derive(Debug, Default)]
struct Typed {
    thousands: Option<char>,
    numbers: BTreeMap<&'static str, f64>,
    /// Those with a mark of thousands that could have been the decimal sign.
    open: Vec<(String, f64)>,
}

impl Typed {
    fn read(args: &Args) -> Result<Self, CommandError> {
        let mut typed = Self {
            thousands: (args.language()).map(|own| thousands_mark(own == Language::German)),
            ..Self::default()
        };
        for name in ["density", "lambda", "heat_capacity", "price"] {
            let number = match args.text(name) {
                None => args.number(name),
                Some(word) => {
                    let read = read_number(word, typed.thousands);
                    let read =
                        read.ok_or_else(|| bad(name, "must be a number", "muss eine Zahl sein"))?;
                    Some(read.value)
                }
            };
            typed.numbers.extend(number.map(|number| (name, number)));
        }
        let texts = [
            "density",
            "lambda",
            "heat_capacity",
            "price",
            "mu",
            "sd",
            "sections",
            "thicknesses",
            "sheets",
            "stock_lengths",
        ];
        for word in texts
            .iter()
            .filter_map(|name| args.text(name))
            .flat_map(number_words)
        {
            let read = read_number(word, typed.thousands).filter(|read| read.is_open);
            typed
                .open
                .extend(read.map(|read| (word.to_owned(), read.value)));
        }
        Ok(typed)
    }

    fn number(&self, name: &str) -> Option<f64> {
        self.numbers.get(name).copied()
    }
}

/// Sets the values for heat and moisture as far as they are given. A 0 or an empty text takes one away.
fn set_physics(row: &mut Material, args: &Args, typed: &Typed) -> Result<(), CommandError> {
    let up_to = |name: &str, most: f64| match typed.number(name) {
        None => Ok(None),
        Some(0.0) => Ok(Some(None)),
        Some(value) if value > 0.0 && value <= most => Ok(Some(Some(value))),
        Some(_) => Err(bad(
            name,
            format!("must be above 0 and at most {most}, or 0 if it is not known"),
            format!("muss über 0 und höchstens {most} sein, oder 0, wenn er nicht bekannt ist"),
        )),
    };
    if let Some(lambda) = up_to("lambda", MAX_LAMBDA)? {
        row.lambda = lambda;
    }
    if let Some(capacity) = up_to("heat_capacity", MAX_CAPACITY)? {
        row.capacity = capacity;
    }
    let both = |name: &str, least: f64, most: f64| match args.text(name).map(str::trim) {
        None => Ok(None),
        Some("") => Ok(Some(None)),
        Some(text) => parse_range(text, typed.thousands)
            .filter(|[from, to]| *from >= least && *to <= most)
            .map(|range| Some(Some(range)))
            .ok_or_else(|| {
                bad(
                    name,
                    format!("must be one number or two like 20/50, from {least} to {most}"),
                    format!("muss eine Zahl sein oder zwei wie 20/50, von {least} bis {most}"),
                )
            }),
    };
    if let Some(mu) = both("mu", 1.0, MAX_MU)? {
        row.mu = mu;
    }
    if let Some(sd) = both("sd", 0.001, MAX_SD)? {
        row.sd = sd;
    }
    Ok(())
}

impl Session {
    /// The rows of all layers for the window; a row that another one of a higher layer hides says so.
    pub(crate) fn material_views(&self) -> Vec<frato_command::MaterialView> {
        let mut seen: Vec<String> = Vec::new();
        let mut views = Vec::new();
        for (row, layer) in self.materials.rows(true) {
            let key = row.name.to_lowercase();
            let hidden = seen.contains(&key);
            seen.push(key);
            views.push(frato_command::MaterialView {
                name: row.name.clone(),
                name_de: row.name_de.clone(),
                aliases: row
                    .aliases
                    .iter()
                    .filter(|alias| !alias.contains('*'))
                    .cloned()
                    .collect(),
                layer: match layer {
                    Layer::Drawing => "drawing",
                    Layer::Profile => "profile",
                    Layer::Folder => "folder",
                    Layer::Own => "own",
                },
                kind: row.kind.key(),
                class: row.class.clone(),
                density: row.density,
                lambda: row.lambda,
                mu: row
                    .mu
                    .map(|mu| range_text(mu, "/", false))
                    .unwrap_or_default(),
                capacity: row.capacity,
                sd: row
                    .sd
                    .map(|sd| range_text(sd, "/", false))
                    .unwrap_or_default(),
                sections: pairs_text(&row.sections, false),
                stock: numbers_text(&row.stock, false),
                price: row.price.map(|price| price.amount),
                unit: row.price.map(|price| price.unit.key()),
                colour: row.colour.clone(),
                grain: row.grain.key(),
                pattern: self.materials.look(&row.name).pattern.key(),
                source: row.source.clone(),
                source_de: frato_materials::source_de(&row.source),
                hidden,
            });
        }
        views
    }

    /// The row that `material.set` starts from: the row of exactly this name, with its price only if it
    /// is the drawing's own (a price of the profile is not carried into the drawing).
    fn start_of(&self, name: &str) -> Material {
        match self.materials.find_exact(name) {
            Some((row, Layer::Drawing)) => row.clone(),
            Some((row, _)) => Material {
                price: None,
                ..row.clone()
            },
            None => Material {
                density: 0.0,
                ..Material::default()
            },
        }
    }

    fn material_set(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let name = need(args.text("name"), "name")?.trim();
        if name.is_empty() || name.chars().count() > frato_materials::MAX_TEXT {
            return Err(bad(
                "name",
                "needs a name of at most 80 letters",
                "braucht einen Namen mit höchstens 80 Zeichen",
            ));
        }
        let typed = Typed::read(args)?;
        let mut row = self.start_of(name);
        let is_new = row.density <= 0.0;
        name.clone_into(&mut row.name);
        if let Some(text) = args.text("name_de") {
            text.trim().clone_into(&mut row.name_de);
        }
        if let Some(text) = args.text("aliases") {
            row.aliases = text
                .split(';')
                .map(str::trim)
                .filter(|a| !a.is_empty())
                .map(str::to_owned)
                .collect();
        }
        if let Some(key) = args.choice("kind") {
            row.kind = kind_of(key);
            if is_new {
                row.grain = row.kind.usual_grain();
            }
        }
        if let Some(text) = args.text("class") {
            text.trim().clone_into(&mut row.class);
        }
        if let Some(density) = typed.number("density") {
            if !(density.is_finite() && density > 0.0 && density <= 30_000.0) {
                return Err(bad(
                    "density",
                    "must be above 0 and at most 30000 kg/m3",
                    "muss über 0 und höchstens 30000 kg/m³ sein",
                ));
            }
            row.density = density;
        }
        if is_new && typed.number("density").is_none() {
            return Err(bad(
                "density",
                "a new material needs a density",
                "ein neues Material braucht eine Rohdichte",
            ));
        }
        set_physics(&mut row, args, &typed)?;
        // From now on a value that is missing here is one that nobody knows.
        row.is_heat_said = true;
        if let Some(text) = args.text("sections") {
            row.sections =
                parse_pairs(text, typed.thousands).map_err(|w| wrong_list("sections", &w))?;
        }
        if let Some(text) = args.text("thicknesses") {
            let list = parse_numbers(text, typed.thousands);
            row.thicknesses = list.map_err(|w| wrong_list("thicknesses", &w))?;
        }
        if let Some(text) = args.text("sheets") {
            row.sheets =
                parse_pairs(text, typed.thousands).map_err(|w| wrong_list("sheets", &w))?;
        }
        if let Some(text) = args.text("stock_lengths") {
            let list = parse_numbers(text, typed.thousands);
            row.stock = list.map_err(|w| wrong_list("stock_lengths", &w))?;
        }
        if args.flag("clear_price") == Some(true) {
            row.price = None;
        }
        if let Some(amount) = typed.number("price") {
            if !(amount.is_finite() && (0.0..=1e9).contains(&amount)) {
                return Err(bad(
                    "price",
                    "must be a number from 0 to 1000000000",
                    "muss eine Zahl von 0 bis 1000000000 sein",
                ));
            }
            let unit = args
                .choice("unit")
                .map(unit_of)
                .or(row.price.map(|price| price.unit))
                .ok_or_else(|| {
                    bad(
                        "unit",
                        "a price needs a unit: m3, m2, m or piece",
                        "ein Preis braucht eine Einheit: m3, m2, m oder Stück",
                    )
                })?;
            row.price = Some(Price { amount, unit });
        } else if let (Some(key), Some(price)) = (args.choice("unit"), row.price.as_mut()) {
            price.unit = unit_of(key);
        }
        if args.text("colour").is_some() {
            let rgb = colour_of(args)?;
            row.colour = rgb.map(colour::to_hex).unwrap_or_default();
        }
        if let Some(key) = args.choice("grain") {
            row.grain = grain_of(key);
        }
        if let Some(text) = args.text("source") {
            // The window shows the shipped ones in German.
            row.source = frato_materials::kept(text.trim());
        }
        let Some(row) = row.checked() else {
            return Err(bad(
                "name",
                "the row cannot be used",
                "die Zeile ist nicht brauchbar",
            ));
        };
        let mut outcome = self.edit(
            Message::new("Set a material", "Material festlegen"),
            None,
            move |doc, _| put(&mut doc.materials, row),
        )?;
        outcome.notes.extend(say_typed(&typed.open));
        Ok(outcome)
    }

    /// Whether what is kept for all drawings may be changed now: not by an agent.
    fn may_keep_materials(&self) -> Result<(), CommandError> {
        if self.profile.is_allowed() {
            return Ok(());
        }
        Err(CommandError::Refused(only_in_program(
            "Materials",
            "Materialien",
        )))
    }

    fn material_keep(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let name = need(args.text("name"), "name")?.trim().to_owned();
        self.may_keep_materials()?;
        let Some((row, _)) = self.materials.find_exact(&name) else {
            return Err(refused(
                format!("There is no material {}.", shorten(&name)),
                format!("Es gibt kein Material {}.", shorten(&name)),
            ));
        };
        let row = row.clone();
        let mut rows = self.profile_materials().to_vec();
        put(&mut rows, row)?;
        self.set_profile_materials(rows);
        let mut outcome = Outcome::default();
        outcome.notes.push(Message::new(
            "Kept for all drawings.",
            "Für alle Zeichnungen gemerkt.",
        ));
        Ok(outcome)
    }

    fn material_delete(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let name = need(args.text("name"), "name")?.trim().to_owned();
        if args.flag("kept") == Some(true) {
            self.may_keep_materials()?;
            let there = |row: &Material| same(&row.name, &name) || same(&row.name_de, &name);
            if !self.profile_materials().iter().any(there) {
                return Err(refused(
                    format!("No row of {} is kept for all drawings.", shorten(&name)),
                    format!(
                        "Keine Zeile von {} ist für alle Zeichnungen gemerkt.",
                        shorten(&name)
                    ),
                ));
            }
            let rows: Vec<Material> = self
                .profile_materials()
                .iter()
                .filter(|row| !there(row))
                .cloned()
                .collect();
            let hung = self.hung_by_hand();
            self.set_profile_materials(rows);
            let mut outcome = Outcome::default();
            self.say_new_weights(&hung, &mut outcome.notes);
            return Ok(outcome);
        }
        let known = |row: &Material| same(&row.name, &name) || same(&row.name_de, &name);
        if !self.history.state().materials.iter().any(known) {
            let elsewhere = self.materials.find_exact(&name);
            return Err(match elsewhere {
                Some((_, Layer::Folder)) => refused(
                    "That row is in the catalogue, not in this drawing.",
                    "Diese Zeile steht im Katalog, nicht in dieser Zeichnung.",
                ),
                Some((_, Layer::Profile)) => refused(
                    "That row is in your profile, not in this drawing.",
                    "Diese Zeile steht in deinem Profil, nicht in dieser Zeichnung.",
                ),
                Some(_) => refused(
                    "That row ships with the program. Set a row of your own for the name to change it.",
                    "Diese Zeile wird mitgeliefert. Für eine Änderung eine eigene Zeile für den Namen anlegen.",
                ),
                None => refused(
                    format!("There is no material {}.", shorten(&name)),
                    format!("Es gibt kein Material {}.", shorten(&name)),
                ),
            });
        }
        self.edit(
            Message::new("Delete a material", "Material löschen"),
            None,
            move |doc, _| {
                doc.materials.retain(|row| !known(row));
                Ok(())
            },
        )
    }

    fn material_list(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let rows = self.materials.rows(args.flag("shipped") == Some(true));
        let rows: Vec<Value> = rows
            .iter()
            .map(|(row, layer)| row_value(row, *layer))
            .collect();
        let own = |layer: Layer| {
            let rows = self.materials.rows(false).into_iter();
            let names = rows
                .filter(|(_, own)| *own == layer)
                .map(|(row, _)| row.name.clone());
            few(&names.collect::<Vec<_>>())
        };
        let notes = [
            (Layer::Drawing, "In this drawing", "In dieser Zeichnung"),
            (Layer::Folder, "In the catalogue", "Im Katalog"),
            (
                Layer::Profile,
                "Kept for all drawings",
                "Für alle Zeichnungen gemerkt",
            ),
        ];
        let notes = notes.map(|(layer, en, de)| (own(layer), en, de));
        let notes = notes.iter().filter(|(names, ..)| !names.is_empty());
        let notes = notes.map(|(names, en, de)| {
            Message::new(format!("{en}: {names}"), format!("{de}: {names}"))
        });
        let mut notes: Vec<Message> = notes.collect();
        if notes.is_empty() {
            notes.push(Message::new(
                "There are no materials of your own yet, only those that ship.",
                "Es gibt noch keine eigenen Materialien, nur die mitgelieferten.",
            ));
        }
        Ok(Outcome {
            value: json!({ "rows": rows }),
            notes,
            ..Outcome::default()
        })
    }

    fn export_materials(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let path = PathBuf::from(need(args.text("path"), "path")?);
        let german = self.list_language(args) == Language::German;
        let (rows, lost) = self.materials.for_file();
        // Only those become rows of the drawing that reads them.
        let own = rows.iter().filter(|row| !row.is_as_shipped()).count();
        if own > MAX_ROWS {
            return Err(refused(
                format!(
                    "These are {own} materials besides those that ship, and a file can have up to {MAX_ROWS}. Nothing was written."
                ),
                format!(
                    "Das sind {own} Materialien außer den mitgelieferten, und eine Datei kann bis zu {MAX_ROWS} davon enthalten. Es wurde nichts geschrieben."
                ),
            ));
        }
        let text = to_csv(&rows, german);
        handed_on::write(&path, text.as_bytes(), handed_on::Kind::Materials)?;
        let mut outcome = Outcome::default();
        let count = rows.len();
        outcome.notes.push(Message::new(
            format!(
                "{count} {} written.",
                plural(count, "material", "materials")
            ),
            format!(
                "{count} {} geschrieben.",
                plural(count, "Material", "Materialien")
            ),
        ));
        if !lost.is_empty() {
            let lost = few(&lost);
            outcome.notes.push(Message::new(
                format!("Not in the file, because another row goes before them for all their names: {lost}"),
                format!("Nicht in der Datei, weil für alle ihre Namen eine andere Zeile vorgeht: {lost}"),
            ));
        }
        Ok(outcome)
    }

    fn import_materials(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let path = PathBuf::from(need(args.text("path"), "path")?);
        let text = handed_on::text_of(handed_on::read(&path)?);
        let mut file = from_csv(&text).map_err(|error| {
            refused(
                format!("Line {}: {}", error.line, error.en),
                format!("Zeile {}: {}", error.line, error.de),
            )
        })?;
        let here = &self.history.state().materials;
        if !file.has_prices {
            // A file that says nothing about prices takes none away.
            for (_, row) in &mut file.rows {
                let own = here.iter().find(|own| same(&own.name, &row.name));
                row.price = own.and_then(|own| own.price);
            }
        }
        let all = file.rows.len();
        // The last line of a name counts, whatever is known before.
        let rows = file.rows.iter().enumerate().filter(|(at, (_, row))| {
            let mut later = file.rows.iter().skip(at + 1);
            !later.any(|(_, other)| same(&other.name, &row.name))
        });
        let (known, rows): (Vec<_>, Vec<_>) =
            (rows.map(|(_, (_, row))| row)).partition(|row| self.knows_just_so(row));
        let mut next = here.clone();
        // The rows of the file stand behind the others in its order, so that its later line counts.
        next.retain(|old| !rows.iter().any(|row| same(&old.name, &row.name)));
        for row in &rows {
            put(&mut next, (*row).clone())?;
        }
        let mut notes = Vec::new();
        let count = rows.len();
        if count > 0 || known.is_empty() {
            notes.push(Message::new(
                format!("{count} {} read.", plural(count, "material", "materials")),
                format!(
                    "{count} {} gelesen.",
                    plural(count, "Material", "Materialien")
                ),
            ));
        }
        if !known.is_empty() {
            let known = known.len();
            notes.push(Message::new(
                format!(
                    "{known} of the {all} {} in the file {} what is known already and {} nothing.",
                    plural(all, "line", "lines"),
                    plural(known, "says", "say"),
                    plural(known, "changes", "change")
                ),
                format!(
                    "{known} von {all} {} der Datei {} schon so bekannt und {} nichts.",
                    plural(all, "Zeile", "Zeilen"),
                    plural(known, "ist", "sind"),
                    plural(known, "ändert", "ändern")
                ),
            ));
        }
        notes.extend(say_left_out(&file.left_out));
        if !file.strange.is_empty() {
            let columns = few(&file.strange);
            notes.push(Message::new(
                format!("These columns say nothing here and were not read: {columns}"),
                format!("Mit diesen Spalten ist hier nichts anzufangen, sie wurden nicht gelesen: {columns}"),
            ));
        }
        notes.extend(say_readings(&file.readings));
        let table =
            Materials::with_folder(&next, self.materials.profile(), self.materials.folder());
        notes.extend(say_doubles(&file.rows, &table));
        if count == 0 {
            return Ok(Outcome {
                notes,
                ..Outcome::default()
            });
        }
        let mut outcome = self.edit(
            Message::new("Read materials", "Materialien einlesen"),
            None,
            move |doc, _| {
                doc.materials = next;
                Ok(())
            },
        )?;
        outcome.notes.extend(notes);
        Ok(outcome)
    }

    /// Whether a row of a file says nothing new: it is the row of its name in the drawing, or without one there
    /// that of the profile, or a shipped one as it was delivered.
    fn knows_just_so(&self, row: &Material) -> bool {
        // As the table has it, with the values for heat that a file without these columns cannot say.
        let one = Materials::new(std::slice::from_ref(row), &[]);
        let Some(row) = one.drawing().first() else {
            return false;
        };
        let of = |rows: &[Material]| {
            let own = rows.iter().rev().find(|own| same(&own.name, &row.name));
            own.map(|own| own.says_the_same(row))
        };
        row.is_as_shipped()
            || of(self.materials.drawing())
                .or_else(|| of(self.materials.profile()))
                .unwrap_or(false)
    }
}

/// The first names of many.
fn few(names: &[String]) -> String {
    let mut few: Vec<String> = names
        .iter()
        .take(MOST_NAMED)
        .map(|name| shorten(name))
        .collect();
    if names.len() > MOST_NAMED {
        few.push("…".to_owned());
    }
    few.join(", ")
}

/// The lines whose price is for something that nobody knows.
fn say_left_out(lines: &[(usize, String)]) -> Option<Message> {
    if lines.is_empty() {
        return None;
    }
    let list = |line: &str| {
        let lines = lines.iter();
        let lines: Vec<String> = lines
            .map(|(at, unit)| format!("{line} {at}: {unit}"))
            .collect();
        few(&lines)
    };
    Some(Message::new(
        format!(
            "Left out, because it is not known what the price is for. {}. Known are m3, m2, m and piece.",
            list("Line")
        ),
        format!(
            "Weggelassen, weil nicht bekannt ist, wofür der Preis gilt. {}. Bekannt sind m³, m², m und Stück.",
            list("Zeile")
        ),
    ))
}

/// How the numbers of a command were read that could mean two things.
fn say_typed(typed: &[(String, f64)]) -> Option<Message> {
    if typed.is_empty() {
        return None;
    }
    let list = |read: &str, comma: bool| {
        let one =
            |(word, value): &(String, f64)| format!("{word} {read} {}", number_text(*value, comma));
        few(&typed.iter().map(one).collect::<Vec<_>>())
    };
    Some(Message::new(
        format!(
            "Read with a mark of thousands: {}. If that is wrong, write the decimals behind a point.",
            list("is", false)
        ),
        format!(
            "Mit Tausenderpunkt gelesen: {}. Stimmt das nicht, schreib die Nachkommastellen hinter ein Komma.",
            list("ist", true)
        ),
    ))
}

/// How the numbers were read that could mean two things.
fn say_readings(readings: &[Reading]) -> Option<Message> {
    if readings.is_empty() {
        return None;
    }
    let list = |line: &str, read: &str, comma: bool| {
        let few = readings.iter().take(MOST_NAMED);
        let mut words: Vec<String> = few
            .map(|one| {
                let value = number_text(one.value, comma);
                format!("{line} {}: {} {read} {value}", one.line, shorten(&one.word))
            })
            .collect();
        if readings.len() > MOST_NAMED {
            words.push("…".to_owned());
        }
        words.join("; ")
    };
    Some(Message::new(
        format!(
            "Numbers that can mean two things were read like this. {}. If that is wrong, write them without a mark of thousands.",
            list("Line", "is", false)
        ),
        format!(
            "Zahlen, die zweierlei heißen können, wurden so gelesen. {}. Stimmt das nicht, schreib sie ohne Tausenderzeichen.",
            list("Zeile", "ist", true)
        ),
    ))
}

/// The lines of a file that speak of one material, and which of them counts in the table.
fn say_doubles(rows: &[(usize, Material)], table: &Materials) -> Vec<Message> {
    let mut lines: BTreeMap<String, Vec<(usize, &Material)>> = BTreeMap::new();
    for (line, row) in rows {
        for key in row.keys().filter(|key| !key.contains('*')) {
            let own = lines.entry(key.trim().to_lowercase()).or_default();
            if own.last().is_none_or(|(last, _)| last != line) {
                own.push((*line, row));
            }
        }
    }
    // The same lines often share several names: one note for all of them.
    let mut notes: BTreeMap<(Vec<usize>, usize), Vec<String>> = BTreeMap::new();
    for (key, own) in lines.iter().filter(|(_, own)| own.len() > 1) {
        let found = table.find_exact(key).map(|(row, _)| row.name.clone());
        let counts = own.iter().rev().find(|(_, row)| {
            let found = found.as_deref();
            found.is_some_and(|found| same(found, &row.name))
        });
        let Some((counts, row)) = counts else {
            continue;
        };
        let word = row.keys().find(|own| same(own, key)).unwrap_or(key);
        let numbers = own.iter().map(|(line, _)| *line).collect();
        let words = notes.entry((numbers, *counts)).or_default();
        words.push(shorten(word));
    }
    let more = notes.len() > MOST_NAMED;
    let mut out: Vec<Message> = notes
        .iter()
        .take(MOST_NAMED)
        .map(|((lines, counts), words)| {
            let list = |and: &str| {
                let words: Vec<String> = lines.iter().map(usize::to_string).collect();
                match words.split_last() {
                    Some((last, [])) => last.clone(),
                    Some((last, first)) => format!("{} {and} {last}", first.join(", ")),
                    None => String::new(),
                }
            };
            let dots = if words.len() > 3 { ", …" } else { "" };
            let some = words.iter().take(3).cloned().collect::<Vec<_>>().join(", ");
            Message::new(
                format!(
                    "Lines {} are about the same material: {some}{dots}. Line {counts} counts.",
                    list("and")
                ),
                format!(
                    "Die Zeilen {} meinen dasselbe Material: {some}{dots}. Es gilt Zeile {counts}.",
                    list("und")
                ),
            )
        })
        .collect();
    if more {
        out.push(Message::new(
            "More lines of the file are about the same materials.",
            "Weitere Zeilen der Datei meinen dieselben Materialien.",
        ));
    }
    out
}
