//! The table as a file that Excel opens: a German one (`;` and decimal comma) or an international one
//! (`,` and decimal point). Reading takes either, whatever the headings say.

use crate::source::{kept, source_de};
use crate::text::{
    ambiguous_sign, decimal_sign, number_words, other_sign, parse_number, parse_numbers,
    parse_pairs, parse_range, range_text, read_number,
};
use crate::{
    Grain, Kind, MAX_CAPACITY, MAX_LAMBDA, MAX_MU, MAX_ROWS, MAX_SD, Material, Price, Unit,
    colour_text, number_text, numbers_text, pairs_text, parse_colour,
};

/// Most lines of a file: the rows that ship are in it beside as many as a drawing may hold.
const MOST_LINES: usize = 2 * MAX_ROWS;

/// A line of the file that cannot be taken, and why, in both languages.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CsvError {
    /// Line of the file, counted from 1; the heading is line 1.
    pub line: usize,
    pub en: String,
    pub de: String,
}

/// A number of the file that can be read in two ways, and how it was read.
#[derive(Debug, Clone, PartialEq)]
pub struct Reading {
    pub line: usize,
    /// As it stands in the file.
    pub word: String,
    pub value: f64,
}

/// What a file says.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct CsvRows {
    /// Each with its line.
    pub rows: Vec<(usize, Material)>,
    /// The numbers whose reading the file does not prove.
    pub readings: Vec<Reading>,
    /// The headings of the columns that say nothing here.
    pub strange: Vec<String>,
    /// The lines that are not in `rows`, because nobody knows what their price is for, with that word.
    pub left_out: Vec<(usize, String)>,
    /// Whether there is a column for prices.
    pub has_prices: bool,
}

fn fail(line: usize, en: impl Into<String>, de: impl Into<String>) -> CsvError {
    CsvError {
        line,
        en: en.into(),
        de: de.into(),
    }
}

/// The columns, in the order they are written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Field {
    Name,
    NameDe,
    Aliases,
    Kind,
    Class,
    Density,
    Lambda,
    Mu,
    Capacity,
    Sd,
    Sections,
    Thicknesses,
    Sheets,
    Stock,
    Price,
    Unit,
    Colour,
    Grain,
    Source,
}

const FIELDS: [Field; 19] = [
    Field::Name,
    Field::NameDe,
    Field::Aliases,
    Field::Kind,
    Field::Class,
    Field::Density,
    Field::Lambda,
    Field::Mu,
    Field::Capacity,
    Field::Sd,
    Field::Sections,
    Field::Thicknesses,
    Field::Sheets,
    Field::Stock,
    Field::Price,
    Field::Unit,
    Field::Colour,
    Field::Grain,
    Field::Source,
];

/// Those with numbers in them.
const NUMBERS: [Field; 10] = [
    Field::Density,
    Field::Lambda,
    Field::Mu,
    Field::Capacity,
    Field::Sd,
    Field::Sections,
    Field::Thicknesses,
    Field::Sheets,
    Field::Stock,
    Field::Price,
];

/// The text of a cell.
fn cell_of<'a>(columns: &[Option<Field>], cells: &'a [String], wanted: Field) -> &'a str {
    let at = columns.iter().position(|c| *c == Some(wanted));
    at.and_then(|at| cells.get(at)).map_or("", String::as_str)
}

/// The decimal sign of a file, and whether its numbers show it beyond doubt. If they show none or both, the
/// separator tells the language of the file.
fn sign_of(
    columns: &[Option<Field>],
    records: &[(usize, Vec<String>)],
    separator: char,
) -> (char, bool) {
    let usual = if separator == ';' { ',' } else { '.' };
    let numbers = records.iter().flat_map(|(_, cells)| {
        let cells = NUMBERS
            .iter()
            .map(move |field| cell_of(columns, cells, *field));
        cells.flat_map(number_words).filter_map(decimal_sign)
    });
    let (mut is_usual, mut is_other) = (false, false);
    for sign in numbers {
        is_usual |= sign == usual;
        is_other |= sign != usual;
    }
    match (is_usual, is_other) {
        (false, true) => (other_sign(usual), false),
        (is_usual, is_other) => (usual, is_usual && !is_other),
    }
}

/// What a file says about heat and moisture if it has one of these columns.
const HEAT: [Field; 4] = [Field::Lambda, Field::Mu, Field::Capacity, Field::Sd];

const HEADINGS_EN: [&str; 19] = [
    "Name (en)",
    "Name (de)",
    "Aliases",
    "Kind",
    "Class",
    "Density",
    "Thermal conductivity",
    "Vapour resistance",
    "Heat capacity",
    "sd value",
    "Sections",
    "Thicknesses",
    "Sheet sizes",
    "Stock lengths",
    "Price",
    "Unit",
    "Colour",
    "Grain",
    "Source",
];

const HEADINGS_DE: [&str; 19] = [
    "Name (englisch)",
    "Name (deutsch)",
    "Aliase",
    "Art",
    "Klasse",
    "Rohdichte",
    "Wärmeleitfähigkeit",
    "Diffusionswiderstand",
    "Wärmekapazität",
    "sd-Wert",
    "Querschnitte",
    "Dicken",
    "Plattenformate",
    "Lagerlängen",
    "Preis",
    "Einheit",
    "Farbe",
    "Maserung",
    "Quelle",
];

/// Other spellings of the headings that are read.
const HEADING_EXTRA: [(&str, Field); 16] = [
    ("name", Field::Name),
    ("aliase", Field::Aliases),
    ("kind", Field::Kind),
    ("sheets", Field::Sheets),
    ("platten", Field::Sheets),
    ("stock", Field::Stock),
    ("lager", Field::Stock),
    ("rohdichte (kg/m3)", Field::Density),
    ("density (kg/m3)", Field::Density),
    ("color", Field::Colour),
    ("dichte", Field::Density),
    ("unit", Field::Unit),
    ("lambda", Field::Lambda),
    ("λ", Field::Lambda),
    ("µ", Field::Mu),
    ("sd", Field::Sd),
];

fn lower(text: &str) -> String {
    text.trim().to_lowercase()
}

fn field_of(heading: &str) -> Option<Field> {
    let heading = lower(heading);
    let heading = heading.trim_start_matches('\u{feff}');
    let by = |list: &[&str]| list.iter().position(|h| lower(h) == heading);
    let at = by(&HEADINGS_EN).or_else(|| by(&HEADINGS_DE));
    if let Some(field) = at.and_then(|at| FIELDS.get(at)) {
        return Some(*field);
    }
    HEADING_EXTRA
        .iter()
        .find(|(word, _)| *word == heading)
        .map(|(_, field)| *field)
}

/// Whether a column that nobody knows is about money.
fn is_about_prices(heading: &str) -> bool {
    let heading = lower(heading);
    let mut words = heading.split(|c: char| !c.is_alphanumeric() && c != '€');
    let money = ["preis", "price", "kosten", "cost", "€"];
    money.iter().any(|word| heading.contains(word)) || words.any(|word| word == "eur")
}

/// The columns of the heading line, if it is one of a list of materials.
fn columns_of(heading: &[String]) -> Option<Vec<Option<Field>>> {
    let columns: Vec<Option<Field>> = heading.iter().map(|h| field_of(h)).collect();
    let has = |wanted: Field| columns.contains(&Some(wanted));
    (has(Field::Name) && has(Field::Density)).then_some(columns)
}

/// What separates cells or lines in one program or another, whatever this file uses.
const SEPARATORS: [char; 5] = [',', ';', '\t', '\r', '\n'];

/// The length of what could be a formula at the start of the text, up to and with its sign. Apostrophes
/// before it belong to it: one that would be taken away when it is read gets a second one. Inside a text
/// `+` and `-` count only if `(`, `|` or `!` follows before the next separator: `EG, +2,80 m` is no formula.
fn formula(text: &str, is_first: bool) -> Option<usize> {
    let bare = text.trim_start_matches('\'').trim_start();
    let piece = bare.split(SEPARATORS).next().unwrap_or_default();
    let can_reckon = is_first || piece.contains(['(', '|', '!']);
    let is_sign = bare.starts_with(['=', '@']) || can_reckon && bare.starts_with(['+', '-']);
    is_sign.then(|| text.len() - bare.len() + 1)
}

/// Goes through the places where a cell begins in some program: the start of the text, and behind each separator.
/// `change` gets the rest of the text there and whether it is the start, and says what is put in, how much is left out, and how much then
/// goes on as it is; without an answer, that is all up to the next separator.
fn at_cells(text: &str, change: impl Fn(&str, bool) -> Option<(&str, usize, usize)>) -> String {
    let mut out = String::with_capacity(text.len() + 1);
    let mut rest = text;
    while !rest.is_empty() {
        let (put, without, kept) = change(rest, out.is_empty()).unwrap_or_default();
        out.push_str(put);
        let from = rest.get(without..).unwrap_or_default();
        let after = from.get(kept..).unwrap_or_default();
        let next = after
            .find(SEPARATORS)
            .map_or(from.len(), |at| kept + at + 1);
        let (cell, others) = from.split_at_checked(next).unwrap_or((from, ""));
        out.push_str(cell);
        rest = others;
    }
    out
}

/// Text that a spreadsheet could take for a formula gets an apostrophe in front of it.
fn guard(text: &str) -> String {
    at_cells(text, |rest, is_first| {
        Some(("'", 0, formula(rest, is_first)?))
    })
}

fn unguard(text: &str) -> String {
    at_cells(text, |rest, is_first| {
        Some(("", 1, formula(rest.strip_prefix('\'')?, is_first)?))
    })
}

/// The decimal comma of a number is no reason for quotes.
fn quote(text: &str, field: Field, separator: char) -> String {
    let is_text = !NUMBERS.contains(&field);
    if text.contains([separator, '"']) || is_text && text.contains(SEPARATORS) {
        format!("\"{}\"", text.replace('"', "\"\""))
    } else {
        text.to_owned()
    }
}

/// The rows as a file: with a byte order mark, lines ending in CR LF, a heading line first.
pub fn to_csv(rows: &[Material], german: bool) -> String {
    let (separator, comma) = if german { (';', true) } else { (',', false) };
    let headings = if german { &HEADINGS_DE } else { &HEADINGS_EN };
    let mut out = String::from('\u{feff}');
    let line = |cells: Vec<String>| {
        let cells: Vec<String> = (cells.iter().zip(FIELDS))
            .map(|(cell, field)| quote(cell, field, separator))
            .collect();
        let mut text = cells.join(&separator.to_string());
        text.push_str("\r\n");
        text
    };
    out.push_str(&line(headings.iter().map(|h| (*h).to_owned()).collect()));
    for row in rows {
        let word = |en: &str, de: &str| (if german { de } else { en }).to_owned();
        let price = row.price.map(|p| number_text(p.amount, comma));
        let unit = row.price.map(|p| p.unit);
        let some = |v: Option<f64>| v.map(|v| number_text(v, comma)).unwrap_or_default();
        let both = |v: Option<[f64; 2]>| v.map(|v| range_text(v, " ", comma)).unwrap_or_default();
        let cells = FIELDS.map(|field| match field {
            Field::Name => guard(&row.name),
            Field::NameDe => guard(&row.name_de),
            Field::Aliases => {
                let one = |alias: &String| alias.replace('\\', "\\\\").replace('|', "\\|");
                let aliases: Vec<String> = row.aliases.iter().map(one).collect();
                guard(&aliases.join("|"))
            }
            Field::Kind => word(row.kind.key(), row.kind.label_de()),
            Field::Class => guard(&row.class),
            Field::Density => number_text(row.density, comma),
            Field::Lambda => some(row.lambda),
            Field::Mu => both(row.mu),
            Field::Capacity => some(row.capacity),
            Field::Sd => both(row.sd),
            Field::Sections => pairs_text(&row.sections, comma),
            Field::Thicknesses => numbers_text(&row.thicknesses, comma),
            Field::Sheets => pairs_text(&row.sheets, comma),
            Field::Stock => numbers_text(&row.stock, comma),
            Field::Price => price.clone().unwrap_or_default(),
            Field::Unit => unit.map_or_else(String::new, |u| word(u.key(), u.symbol_de())),
            Field::Colour => row.colour.clone(),
            Field::Grain => word(row.grain.key(), row.grain.label_de()),
            Field::Source if german => guard(&source_de(&row.source)),
            Field::Source => guard(&row.source),
        });
        out.push_str(&line(cells.to_vec()));
    }
    out
}

/// Splits the text into records of cells. A cell in quotes may hold the separator and line breaks.
/// Each record carries the line it began on. The error is the line of a quote that has no end.
fn records(text: &str, separator: char) -> Result<Vec<(usize, Vec<String>)>, usize> {
    let mut out = Vec::new();
    let mut cells: Vec<String> = Vec::new();
    let mut cell = String::new();
    let (mut line, mut began) = (1usize, 1usize);
    let mut quoted = false;
    let mut opened = 1;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if quoted {
            match c {
                '"' if chars.peek() == Some(&'"') => {
                    chars.next();
                    cell.push('"');
                }
                '"' => quoted = false,
                _ => {
                    line += usize::from(c == '\n');
                    cell.push(c);
                }
            }
        } else if c == '"' && cell.is_empty() {
            quoted = true;
            opened = line;
        } else if c == separator {
            cells.push(std::mem::take(&mut cell));
        } else if c == '\n' || c == '\r' {
            if c == '\r' && chars.peek() == Some(&'\n') {
                chars.next();
            }
            cells.push(std::mem::take(&mut cell));
            if cells.iter().any(|c| !c.trim().is_empty()) {
                out.push((began, std::mem::take(&mut cells)));
            }
            cells.clear();
            line += 1;
            began = line;
            if out.len() > MOST_LINES + 1 {
                return Ok(out);
            }
        } else {
            cell.push(c);
        }
    }
    if quoted {
        return Err(opened);
    }
    cells.push(cell);
    if cells.iter().any(|c| !c.trim().is_empty()) {
        out.push((began, cells));
    }
    Ok(out)
}

/// Which of `;` and `,` the heading line uses: the one that occurs more often outside quotes.
fn separator_of(text: &str) -> char {
    let first = text.lines().next().unwrap_or_default();
    let mut quoted = false;
    let (mut semicolons, mut commas) = (0, 0);
    for c in first.chars() {
        match c {
            '"' => quoted = !quoted,
            ';' if !quoted => semicolons += 1,
            ',' if !quoted => commas += 1,
            _ => {}
        }
    }
    if commas > semicolons { ',' } else { ';' }
}

/// The names in a cell. A `|` or a `\` that belongs to a name has a `\` before it.
fn aliases(cell: &str) -> Vec<String> {
    let mut names = vec![String::new()];
    let mut chars = cell.chars().peekable();
    while let Some(c) = chars.next() {
        let is_escaped = c == '\\';
        let c = match chars.next_if(|next| is_escaped && matches!(next, '|' | '\\')) {
            None if c == '|' => {
                names.push(String::new());
                continue;
            }
            next => next.unwrap_or(c),
        };
        if let Some(name) = names.last_mut() {
            name.push(c);
        }
    }
    let names = names.iter().map(|name| name.trim().to_owned());
    names.filter(|name| !name.is_empty()).collect()
}

/// The text without what stands before its heading line.
fn table_of(text: &str) -> &str {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    // `sep=;` on the first line is what Excel writes to say which separator the file has.
    match text.split_once('\n') {
        Some((first, rest)) if lower(first).starts_with("sep=") => rest,
        _ => text,
    }
}

/// Whether the text begins like a list of materials.
pub fn is_table(text: &str) -> bool {
    let text = table_of(text);
    let first = text.lines().next().unwrap_or_default();
    let heading = records(first, separator_of(first)).unwrap_or_default();
    (heading.first()).is_some_and(|(_, heading)| columns_of(heading).is_some())
}

/// The rows of a file, or the first line that cannot be taken. Nothing is half read.
pub fn from_csv(text: &str) -> Result<CsvRows, CsvError> {
    let text = table_of(text);
    let separator = separator_of(text);
    let mut records = records(text, separator).map_err(|line| {
        fail(
            line,
            "The file ends inside a quoted cell; a part of it is missing.",
            "Die Datei hört mitten in einer Zelle in Anführungszeichen auf; ein Teil fehlt.",
        )
    })?;
    if records.is_empty() {
        return Err(fail(1, "The file is empty.", "Die Datei ist leer."));
    }
    let (_, heading) = records.remove(0);
    // Without the apostrophes that kept them from being formulas.
    for cell in records.iter_mut().flat_map(|(_, cells)| cells) {
        *cell = unguard(cell.trim());
    }
    let columns = columns_of(&heading).ok_or_else(|| {
        fail(
            1,
            "The heading needs the columns Name and Density.",
            "In der Kopfzeile fehlen die Spalten Name und Rohdichte.",
        )
    })?;
    let strange = heading.iter().zip(&columns);
    let strange = strange.filter(|(heading, field)| field.is_none() && !heading.trim().is_empty());
    let strange: Vec<String> = strange
        .map(|(heading, _)| heading.trim().to_owned())
        .collect();
    let has_prices = columns.contains(&Some(Field::Price));
    // To go on without it would take the prices away that are here.
    if let Some(heading) = strange.iter().find(|h| !has_prices && is_about_prices(h)) {
        return Err(fail(
            1,
            format!(
                "The column \"{heading}\" seems to be the price. Call it Price, and write what it is for into a column Unit: m3, m2, m or piece."
            ),
            format!(
                "Die Spalte „{heading}“ scheint der Preis zu sein. Nenn sie Preis und schreib in eine Spalte Einheit, wofür er gilt: m³, m², m oder Stück."
            ),
        ));
    }
    let (sign, is_shown) = sign_of(&columns, &records, separator);
    let thousands = other_sign(sign);
    let mut file = CsvRows {
        strange,
        has_prices,
        ..CsvRows::default()
    };
    for (line, cells) in records {
        if file.rows.len() + file.left_out.len() >= MOST_LINES {
            return Err(fail(
                line,
                format!("A file may hold {MOST_LINES} rows at most."),
                format!("Eine Datei kann höchstens {MOST_LINES} Zeilen enthalten."),
            ));
        }
        let unit = cell_of(&columns, &cells, Field::Unit);
        let is_priced = !cell_of(&columns, &cells, Field::Price).is_empty();
        if is_priced && !unit.is_empty() && Unit::from_word(unit).is_none() {
            file.left_out.push((line, unit.to_owned()));
            continue;
        }
        let row = row_of(line, &columns, &cells, thousands)?;
        file.rows.push((line, row));
        let numbers = NUMBERS
            .iter()
            .map(|field| cell_of(&columns, &cells, *field));
        for word in numbers.flat_map(number_words) {
            // `1,250` among other numbers with a comma for the decimals is no question.
            let is_open = ambiguous_sign(word).is_some_and(|own| own != sign || !is_shown);
            if let Some(value) = parse_number(word, Some(thousands)).filter(|_| is_open) {
                file.readings.push(Reading {
                    line,
                    word: word.to_owned(),
                    value,
                });
            }
        }
    }
    Ok(file)
}

fn row_of(
    line: usize,
    columns: &[Option<Field>],
    cells: &[String],
    mark: char,
) -> Result<Material, CsvError> {
    let cell = |wanted: Field| cell_of(columns, cells, wanted);
    let name = cell(Field::Name);
    if name.is_empty() {
        return Err(fail(
            line,
            "The row has no name.",
            "Die Zeile hat keinen Namen.",
        ));
    }
    let thousands = Some(mark);
    let density = parse_number(cell(Field::Density), thousands).ok_or_else(|| {
        fail(
            line,
            format!("{name}: the density is not a positive number."),
            format!("{name}: Die Rohdichte ist keine positive Zahl."),
        )
    })?;
    let wrong = |what_en: &str, what_de: &str| {
        fail(
            line,
            format!("{name}: {what_en} cannot be used."),
            format!("{name}: {what_de} ist nicht brauchbar."),
        )
    };
    let value = |field: Field, most: f64, what_en: &str, what_de: &str| match cell(field) {
        "" => Ok(None),
        text => parse_number(text, thousands)
            .filter(|value| *value <= most)
            .map(Some)
            .ok_or_else(|| wrong(what_en, what_de)),
    };
    let both = |field: Field, least: f64, most: f64, what_en: &str, what_de: &str| match cell(field)
    {
        "" => Ok(None),
        text => parse_range(text, thousands)
            .filter(|[from, to]| *from >= least && *to <= most)
            .map(Some)
            .ok_or_else(|| wrong(what_en, what_de)),
    };
    let list = |what_en: &str, what_de: &str, result: Result<Vec<f64>, String>| {
        result.map_err(|w| {
            fail(
                line,
                format!("{name}: \"{w}\" is not right in {what_en}."),
                format!("{name}: „{w}“ stimmt nicht in {what_de}."),
            )
        })
    };
    let pairs = |what_en: &str, what_de: &str, text: &str| {
        parse_pairs(text, thousands).map_err(|w| {
            fail(
                line,
                format!("{name}: \"{w}\" is not right in {what_en}, write 60x120."),
                format!("{name}: „{w}“ stimmt nicht in {what_de}, richtig ist 60x120."),
            )
        })
    };
    let kind_text = lower(cell(Field::Kind));
    let kind = if kind_text.is_empty() {
        Kind::Other
    } else {
        Kind::from_word(&kind_text).ok_or_else(|| {
            fail(
                line,
                format!("{name}: \"{kind_text}\" is no kind."),
                format!("{name}: „{kind_text}“ ist keine Art."),
            )
        })?
    };
    let grain_text = lower(cell(Field::Grain));
    let grain = if grain_text.is_empty() {
        Grain::Timber
    } else {
        Grain::from_word(&grain_text).ok_or_else(|| {
            fail(
                line,
                format!("{name}: \"{grain_text}\" is no grain."),
                format!("{name}: „{grain_text}“ ist keine Maserung."),
            )
        })?
    };
    let colour = cell(Field::Colour);
    if !colour.is_empty() && parse_colour(colour).is_none() {
        return Err(fail(
            line,
            format!("{name}: the colour must look like #a0522d."),
            format!("{name}: Die Farbe muss wie #a0522d aussehen."),
        ));
    }
    let price_text = cell(Field::Price);
    let price = if price_text.is_empty() {
        None
    } else {
        let amount = read_number(price_text, thousands).ok_or_else(|| {
            fail(
                line,
                format!("{name}: the price is not a number."),
                format!("{name}: Der Preis ist keine Zahl."),
            )
        })?;
        let unit = Unit::from_word(cell(Field::Unit)).ok_or_else(|| {
            fail(
                line,
                format!("{name}: the price needs a unit: m3, m2, m or piece."),
                format!("{name}: Der Preis braucht eine Einheit: m³, m², m oder Stück."),
            )
        })?;
        Some(Price {
            amount: amount.value,
            unit,
        })
    };
    let row = Material {
        name: name.to_owned(),
        name_de: cell(Field::NameDe).to_owned(),
        aliases: aliases(cell(Field::Aliases)),
        kind,
        class: cell(Field::Class).to_owned(),
        density,
        sections: pairs("the sections", "den Querschnitten", cell(Field::Sections))?,
        thicknesses: list(
            "the thicknesses",
            "den Dicken",
            parse_numbers(cell(Field::Thicknesses), thousands),
        )?,
        sheets: pairs(
            "the sheet sizes",
            "den Plattenformaten",
            cell(Field::Sheets),
        )?,
        stock: list(
            "the stock lengths",
            "den Lagerlängen",
            parse_numbers(cell(Field::Stock), thousands),
        )?,
        price,
        colour: parse_colour(colour).map(colour_text).unwrap_or_default(),
        grain,
        lambda: value(
            Field::Lambda,
            MAX_LAMBDA,
            "the thermal conductivity",
            "Die Wärmeleitfähigkeit",
        )?,
        mu: both(
            Field::Mu,
            1.0,
            MAX_MU,
            "the resistance to vapour",
            "Der Diffusionswiderstand",
        )?,
        capacity: value(
            Field::Capacity,
            MAX_CAPACITY,
            "the heat capacity",
            "Die Wärmekapazität",
        )?,
        sd: both(Field::Sd, 0.001, MAX_SD, "the sd value", "Der sd-Wert")?,
        is_heat_said: columns.iter().flatten().any(|field| HEAT.contains(field)),
        source: kept(cell(Field::Source)),
    };
    row.checked().ok_or_else(|| {
        fail(
            line,
            format!("{name}: the row cannot be used."),
            format!("{name}: Die Zeile ist nicht brauchbar."),
        )
    })
}
