//! What the sheets of a workshop have in common and no drawing holds: the firm with its logo, the holes of the folder, and
//! title blocks of one's own. It is kept in the profile and put into a sheet when that is written. Specification:
//! `docs/specs/part-sheets.md`, "Title block".

use std::path::{Path, PathBuf};
use std::sync::Arc;

use frato_command::{
    Choice, CommandError, CommandGroup, CommandSpec, Fallback, Language, Message, Outcome,
    ParamKind, ParamSpec, SheetImage, SheetPicture, SheetText, SheetView, TitleBlockView,
    TitleFieldView, TitleFormView, TitleKind as KindView, TitleRowView, plural,
};
use frato_drawing::{
    Change, Firm, Language as SheetLanguage, Logo, MAX_LOGO_FILE, MAX_OWN_LINES, Paper, Punch,
    SheetSettings, TITLE_ROW, TitleBlock, TitleCell, TitleError, TitleField, TitleForm, TitleKind,
    TitleRow, title_picture,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::commands::{refused, write_file};
use crate::handed_on::only_in_program;
use crate::modules::Module;
use crate::params::{Args, bad, need, shorten};
use crate::project::{one_line, same, short_line, words};
use crate::session::Session;
use crate::specs::{choice, p, spec, t};

/// Most title blocks of one's own.
pub const MAX_TITLE_BLOCKS: usize = 50;
/// Longest name of one, in characters.
const MAX_NAME: usize = 80;
/// Most lines of the address.
const MAX_ADDRESS: usize = 4;
/// Largest file with title blocks, in bytes.
const LARGEST_FILE: u64 = 1 << 20;
/// The version of the file.
const VERSION: u32 = 1;
/// The height of a row that names none.
const ROW: f64 = 7.0;
const LARGE_ROW: f64 = 11.0;
/// The same where a permit is applied for, with larger letters.
const PERMIT_ROW: f64 = 10.0;
const LARGE_PERMIT_ROW: f64 = 13.0;
/// A logo with fewer pixels on its longer side gets a warning.
const COARSE: u32 = 200;
/// What the delivered blocks are called. The first needs no name in commands.
const DELIVERED: [&str; 2] = ["Delivered", "Mitgeliefert"];
const STRIP: [&str; 2] = ["Delivered strip", "Mitgelieferter Streifen"];

pub(crate) static MODULE: Module = Module {
    specs: SPECS,
    run: |session, id, args| match id {
        "sheet.firm" => session.sheet_firm(args),
        "sheet.logo" => session.sheet_logo_set(args),
        "sheet.logo_delete" => session.sheet_logo_delete(),
        "sheet.setup" => session.sheet_setup(args),
        "sheet.title" => session.title_set(args),
        "sheet.title_delete" => session.title_delete(args),
        "sheet.titles" => Ok(session.title_list()),
        "file.export_titles" => session.export_titles(args),
        "file.import_titles" => session.import_titles(args),
        _ => Err(CommandError::Unknown(id.to_owned())),
    },
    available: |_, _, _| Ok(()),
};

static PUNCHES: [Choice; 3] = [
    choice("none", "None", "Keiner"),
    choice("left", "Left", "Links"),
    choice("top", "Top", "Oben"),
];

static PLANS: [Choice; 2] = [
    choice("plan", "For the workshop", "Für die Werkstatt"),
    choice("permit", "For a building permit", "Für den Bauantrag"),
];

const NAME: ParamSpec = p(
    "name",
    "Name of the title block",
    "Name des Schriftfelds",
    ParamKind::Text,
    Fallback::Required,
);
const PATH: ParamSpec = p("path", "File", "Datei", ParamKind::Path, Fallback::Required);

const fn width(name: &'static str, en: &'static str, de: &'static str) -> ParamSpec {
    p(name, en, de, ParamKind::Length, Fallback::Optional)
}

const fn yes(name: &'static str, en: &'static str, de: &'static str) -> ParamSpec {
    p(name, en, de, ParamKind::Flag, Fallback::Flag(false))
}

static SPECS: &[CommandSpec] = &[
    spec(
        "sheet.firm",
        t("firm", "firma"),
        t("Firm on the sheets", "Firma auf den Blättern"),
        t(
            "Says whose sheets these are: name and up to four lines of address, separated by `;`. It is kept for all drawings and put into a sheet when that is written; the drawing itself does not contain it. What is left out stays as it is, an empty text takes it away.",
            "Sagt, wessen Blätter das sind: Name und bis zu vier Zeilen Anschrift, getrennt durch `;`. Das gilt für alle Zeichnungen und kommt beim Schreiben ins Blatt; die Zeichnung selbst enthält es nicht. Was fehlt, bleibt, wie es ist; ein leerer Text nimmt es weg.",
        ),
        CommandGroup::File,
        None,
        &[
            words("name", "Name of the firm", "Name der Firma"),
            words(
                "address",
                "Address, lines separated by ;",
                "Anschrift, Zeilen getrennt durch ;",
            ),
        ],
    ),
    spec(
        "sheet.logo",
        t("logo", "logo"),
        t("Logo on the sheets", "Logo auf den Blättern"),
        t(
            "Takes the logo of the firm from a PNG, JPEG or SVG file. A copy is kept for all drawings, so the file may go. In an SVG all text has to be turned into paths.",
            "Nimmt das Logo der Firma aus einer PNG-, JPEG- oder SVG-Datei. Eine Kopie bleibt für alle Zeichnungen erhalten, die Datei darf danach weg. In einer SVG-Datei muss aller Text in Pfade umgewandelt sein.",
        ),
        CommandGroup::File,
        None,
        &[PATH],
    ),
    spec(
        "sheet.logo_delete",
        t("logodrop", "logolöschen"),
        t("Sheets without a logo", "Blätter ohne Logo"),
        t(
            "Takes the logo of the firm off the sheets again.",
            "Nimmt das Logo der Firma wieder von den Blättern.",
        ),
        CommandGroup::File,
        None,
        &[],
    ),
    spec(
        "sheet.setup",
        t("sheetsetup", "blatteinrichtung"),
        t("Sheet setup", "Blatteinrichtung"),
        t(
            "Says which title block the sheets of all drawings get, and on which side 20 mm stay free for the holes of a folder. An empty name takes the delivered block. With `plans` every plan gets the foot for a building permit.",
            "Sagt, welches Schriftfeld die Blätter aller Zeichnungen bekommen und auf welcher Seite 20 mm für die Lochung frei bleiben. Ein leerer Name nimmt das mitgelieferte Schriftfeld. Mit `plans` bekommen alle Pläne den Fuß für den Bauantrag.",
        ),
        CommandGroup::File,
        None,
        &[
            words("title", "Title block", "Schriftfeld"),
            p(
                "punch",
                "Margin for holes",
                "Rand zum Lochen",
                ParamKind::Choice(&PUNCHES),
                Fallback::Optional,
            ),
            p(
                "plans",
                "Foot of the plans",
                "Fuß der Pläne",
                ParamKind::Choice(&PLANS),
                Fallback::Optional,
            ),
        ],
    ),
    spec(
        "sheet.title",
        t("titleblock", "schriftfeld"),
        t("Own title block", "Eigenes Schriftfeld"),
        t(
            "Makes a title block of your own or changes it: which fields it has, in which order and how wide, for the sheets of parts, for plans and for the plans of a building permit. It is kept for all drawings. What is left out stays as it is; a new one begins as the one in `from`, or as the delivered one. Rows are separated by `;` and fields by `,`. Behind a field stands its share of the width in percent, fields without one take equal parts of the rest. Behind `@` the height of the row in millimetres, `large` for large letters and `beside` for a row that stands left of the others where the paper is wide enough: `number 20, name 80 @ 11 large; date, scale, state`. A `/` puts fields one below the other in one place: `site/parcel 70, scale/date 30 @ 20`.",
            "Legt ein eigenes Schriftfeld an oder ändert es: welche Felder es hat, in welcher Reihenfolge und wie breit, für Einzelteilblätter, für Pläne und für den Bauantrag. Es gilt für alle Zeichnungen. Was fehlt, bleibt, wie es ist; ein neues beginnt wie das in „from“ oder wie das mitgelieferte. Zeilen trennt ein `;`, Felder ein `,`. Hinter dem Feld steht sein Anteil an der Breite in Prozent, Felder ohne Anteil teilen sich den Rest. Hinter `@` steht die Höhe der Zeile in Millimetern, `groß` für große Schrift und `daneben` für eine Zeile, die links neben den anderen steht, wo das Papier breit genug ist: `Nummer 20, Name 80 @ 11 groß; Datum, Maßstab, Stand`. Ein `/` stellt Felder an einer Stelle untereinander: `Bauort/Flurstück 70, Maßstab/Datum 30 @ 20`.",
        ),
        CommandGroup::File,
        None,
        &[
            NAME,
            words(
                "from",
                "Title block it begins with",
                "Schriftfeld, mit dem es beginnt",
            ),
            words(
                "part",
                "Rows on the sheets of parts",
                "Zeilen auf Einzelteilblättern",
            ),
            words("plan", "Rows on plans", "Zeilen auf Plänen"),
            width(
                "part_width",
                "Width on the sheets of parts",
                "Breite auf Einzelteilblättern",
            ),
            width("plan_width", "Width on plans", "Breite auf Plänen"),
            words("new_name", "New name", "Neuer Name"),
            yes("use", "Put it on the sheets", "Auf die Blätter nehmen"),
            yes(
                "replace",
                "Replace another one of that name",
                "Ein anderes mit diesem Namen ersetzen",
            ),
            words(
                "permit",
                "Rows on plans for a building permit",
                "Zeilen auf Plänen für den Bauantrag",
            ),
            width(
                "permit_width",
                "Width on plans for a building permit",
                "Breite auf Plänen für den Bauantrag",
            ),
        ],
    ),
    spec(
        "sheet.title_delete",
        t("titleblockdrop", "schriftfeldlöschen"),
        t("Delete own title block", "Eigenes Schriftfeld löschen"),
        t(
            "Deletes a title block of your own. Sheets that had it get the delivered one.",
            "Löscht ein eigenes Schriftfeld. Blätter, die es hatten, bekommen das mitgelieferte.",
        ),
        CommandGroup::File,
        None,
        &[NAME],
    ),
    spec(
        "sheet.titles",
        t("titleblocks", "schriftfelder"),
        t("Show title blocks", "Schriftfelder zeigen"),
        t(
            "Gives the title blocks with their rows, the fields there are and the margin for holes. Changes nothing.",
            "Gibt die Schriftfelder mit ihren Zeilen, die Felder, die es gibt, und den Rand zum Lochen. Ändert nichts.",
        ),
        CommandGroup::File,
        None,
        &[],
    ),
    spec(
        "file.export_titles",
        t("titleblocksout", "schriftfelderaus"),
        t("Write title blocks", "Schriftfelder in Datei"),
        t(
            "Writes your own title blocks into a file for a colleague, one of them or all. The firm and its logo are not in it.",
            "Schreibt deine eigenen Schriftfelder in eine Datei für einen Kollegen, eines davon oder alle. Firma und Logo sind nicht dabei.",
        ),
        CommandGroup::File,
        None,
        &[
            PATH,
            words("name", "Only this title block", "Nur dieses Schriftfeld"),
        ],
    ),
    spec(
        "file.import_titles",
        t("titleblocksin", "schriftfelderein"),
        t("Read title blocks", "Schriftfelder einlesen"),
        t(
            "Reads title blocks from the file of a colleague. Another one of a name that you have already comes in with a number behind it.",
            "Liest Schriftfelder aus der Datei eines Kollegen. Ein anderes mit einem Namen, den du schon hast, bekommt eine Nummer dahinter.",
        ),
        CommandGroup::File,
        None,
        &[PATH],
    ),
];

/// What the profile keeps for the sheets of all drawings, but for the logo, which is a file of its own.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SheetProfile {
    firm: String,
    address: Vec<String>,
    /// The name of the title block in use; empty for the delivered one.
    title: String,
    punch: Punch,
    /// Whether every plan gets the form for a building permit.
    permit: bool,
    titles: Vec<TitleBlock>,
}

impl SheetProfile {
    /// What of it can be used, value by value: somebody may have written the file by hand.
    pub fn read(value: &Value) -> Self {
        let part = |key: &str| value.get(key).cloned().unwrap_or(Value::Null);
        let titles = part("titles");
        let titles = titles.as_array().into_iter().flatten();
        let titles = titles.filter_map(|title| serde_json::from_value(title.clone()).ok());
        Self {
            firm: serde_json::from_value(part("firm")).unwrap_or_default(),
            address: serde_json::from_value(part("address")).unwrap_or_default(),
            title: serde_json::from_value(part("title")).unwrap_or_default(),
            punch: serde_json::from_value(part("punch")).unwrap_or_default(),
            permit: part("permit").as_bool().unwrap_or_default(),
            titles: titles.take(MAX_TITLE_BLOCKS).collect(),
        }
    }
}

#[derive(Serialize, Deserialize)]
struct TitleFile {
    fratocad_title_blocks: u32,
    title_blocks: Vec<TitleBlock>,
}

/// The delivered block of this name. They differ only in the foot for a building permit.
fn delivered(name: &str) -> Option<TitleBlock> {
    if name.trim().is_empty() || DELIVERED.iter().any(|own| same(own, name)) {
        return Some(TitleBlock::default());
    }
    let is_strip = STRIP.iter().any(|own| same(own, name));
    is_strip.then(|| TitleBlock {
        name: STRIP[0].to_owned(),
        permit: TitleForm::permit_strip(),
        ..TitleBlock::default()
    })
}

fn is_name(name: &str) -> bool {
    let is_short = name.chars().count() <= MAX_NAME;
    is_short && delivered(name).is_none() && !name.contains(char::is_control)
}

/// A block from a file or from the settings as it can be used. One that somebody made before a delivered block got its
/// name is kept under another.
fn checked(mut title: TitleBlock) -> Option<TitleBlock> {
    title.name = one_line(&title.name);
    for [en, de] in [DELIVERED, STRIP] {
        if same(en, &title.name) {
            title.name.push_str(" (own)");
        } else if same(de, &title.name) {
            title.name.push_str(" (eigen)");
        }
    }
    (is_name(&title.name) && title.check().is_ok()).then_some(title)
}

fn title_error(name: &str, error: TitleError) -> CommandError {
    bad(name, error.to_string(), error.german())
}

fn taken(name: &str) -> CommandError {
    let name = shorten(name);
    refused(
        format!(
            "There is a title block {name} already. Take another name, or say with replace=yes that this one is to go."
        ),
        format!(
            "Ein Schriftfeld „{name}“ gibt es schon. Nimm einen anderen Namen, oder sag mit replace=ja, dass es ersetzt werden soll."
        ),
    )
}

fn unknown(name: &str) -> CommandError {
    let name = shorten(name);
    refused(
        format!("There is no title block {name}."),
        format!("Es gibt kein Schriftfeld „{name}“."),
    )
}

fn too_many() -> CommandError {
    refused(
        format!("There can be up to {MAX_TITLE_BLOCKS} title blocks of your own."),
        format!("Es kann bis zu {MAX_TITLE_BLOCKS} eigene Schriftfelder geben."),
    )
}

fn unread(path: &Path) -> impl Fn(std::io::Error) -> CommandError + '_ {
    move |error| {
        let name = path.file_name().unwrap_or(path.as_os_str());
        let name = shorten(&name.to_string_lossy());
        refused(
            format!("The file {name} cannot be read: {error}"),
            format!("Die Datei „{name}“ kann nicht gelesen werden: {error}"),
        )
    }
}

/// The field that somebody means: by its key or by what it is called in either language.
fn field_named(word: &str) -> Option<TitleField> {
    let is_meant = |field: &&TitleField| {
        [
            field.key(),
            field.label(SheetLanguage::English),
            field.label(SheetLanguage::German),
        ]
        .iter()
        .any(|name| same(name, word))
    };
    TitleField::ALL.iter().find(is_meant).cloned()
}

fn read_number(word: &str) -> Option<f64> {
    word.trim().replace(',', ".").parse().ok()
}

/// The rows as they are typed, see the help of `sheet.title`.
fn read_rows(
    name: &str,
    text: &str,
    old: &TitleForm,
    kind: TitleKind,
) -> Result<Vec<TitleRow>, CommandError> {
    let is_offered = |field: &TitleField| kind != TitleKind::Permit || field.is_on(kind);
    // A field of a newer version that is there already may stay.
    let known = |word: &str| {
        let there = old.rows.iter().flat_map(|row| &row.cells);
        let mut there = there.flat_map(TitleCell::fields);
        let there = there.find(|field| field.key() == word.trim());
        let named = field_named(word).or_else(|| there.cloned());
        named.filter(|field| is_offered(field) || matches!(field, TitleField::Other(_)))
    };
    // One below the other in one place.
    let stack = |words: &str| {
        let mut fields = words.split('/').map(known);
        let first = fields.next()??;
        Some((first, fields.collect::<Option<Vec<_>>>()?))
    };
    let mut rows = Vec::new();
    for entry in text.split(';').filter(|entry| !entry.trim().is_empty()) {
        let (fields, how) = entry.split_once('@').unwrap_or((entry, ""));
        let mut height = None;
        let (mut large, mut beside) = (false, false);
        for word in how.split_whitespace() {
            if ["large", "groß", "gross"].iter().any(|own| same(own, word)) {
                large = true;
            } else if ["beside", "daneben"].iter().any(|own| same(own, word)) {
                beside = true;
            } else {
                let read = read_number(word.trim_end_matches("mm"));
                height = Some(read.ok_or_else(|| {
                    let word = shorten(word);
                    bad(
                        name,
                        format!("behind @ stands a height, `large` or `beside`, not {word}"),
                        format!("Hinter @ steht eine Höhe, `groß` oder `daneben`, nicht {word}"),
                    )
                })?);
            }
        }
        let mut cells = Vec::new();
        let mut without = Vec::new();
        for text in fields.split(',').filter(|text| !text.trim().is_empty()) {
            let whole = stack(text).map(|fields| (fields, None));
            let with_width = || {
                let (word, width) = text.trim().rsplit_once(char::is_whitespace)?;
                Some((stack(word)?, Some(read_number(width)?)))
            };
            let ((field, under), width) = whole.or_else(with_width).ok_or_else(|| {
                let list = |language| {
                    let fields = TitleField::ALL.iter().filter(|field| is_offered(field));
                    let labels = fields.map(|field| field.label(language));
                    labels.collect::<Vec<_>>().join(", ")
                };
                let text = shorten(text);
                bad(
                    name,
                    format!(
                        "there is no field \"{text}\" here. There are: {}",
                        list(SheetLanguage::English)
                    ),
                    format!(
                        "Ein Feld „{text}“ gibt es hier nicht. Es gibt: {}",
                        list(SheetLanguage::German)
                    ),
                )
            })?;
            if width.is_none() {
                without.push(cells.len());
            }
            cells.push(TitleCell {
                field,
                width: width.unwrap_or_default(),
                under,
            });
        }
        // Shares are percents where only some are given. How little a field can do with is seen when it is drawn.
        let given: f64 = cells.iter().map(|cell| cell.width).sum();
        let count = f64::from(u32::try_from(without.len()).unwrap_or(u32::MAX));
        let rest = if without.len() == cells.len() {
            1.0
        } else {
            (((100.0 - given) / count * 10.0).round() / 10.0).max(1.0)
        };
        for at in without {
            if let Some(cell) = cells.get_mut(at) {
                cell.width = rest;
            }
        }
        let one = match (kind, large) {
            (TitleKind::Permit, true) => LARGE_PERMIT_ROW,
            (TitleKind::Permit, false) => PERMIT_ROW,
            (_, true) => LARGE_ROW,
            (_, false) => ROW,
        };
        let shared = cells.iter().filter(|cell| !cell.under.is_empty());
        let levels = shared.map(TitleCell::levels).fold(1.0, f64::max);
        rows.push(TitleRow {
            height: height.unwrap_or_else(|| (one * levels).min(*TITLE_ROW.end())),
            large,
            beside,
            cells,
        });
    }
    Ok(rows)
}

/// The fields of a place from the top as they are typed.
fn stacked(cell: &TitleCell) -> String {
    let keys = cell.fields().map(TitleField::key);
    keys.collect::<Vec<_>>().join("/")
}

/// The rows as [`read_rows`] reads them.
fn written_rows(form: &TitleForm) -> String {
    let rows = form.rows.iter().map(|row| {
        let cells = row.cells.iter();
        let cells = cells.map(|cell| format!("{} {}", stacked(cell), cell.width));
        let large = if row.large { " large" } else { "" };
        let cells = cells.collect::<Vec<_>>().join(", ");
        let beside = if row.beside { " beside" } else { "" };
        format!("{cells} @ {}{large}{beside}", row.height)
    });
    rows.collect::<Vec<_>>().join("; ")
}

const fn punch_key(punch: Punch) -> &'static str {
    match punch {
        Punch::None => "none",
        Punch::Left => "left",
        Punch::Top => "top",
    }
}

const fn plans_key(for_permit: bool) -> &'static str {
    if for_permit { "permit" } else { "plan" }
}

impl Session {
    /// The firm, the title blocks and the logo (a PNG file) from the profile. What cannot be used is dropped.
    pub fn set_sheet_profile(&mut self, stored: SheetProfile, logo: Option<&[u8]>) {
        let line = |text: &String| short_line("", text).unwrap_or_default();
        let mut used = one_line(&stored.title);
        let mut names: Vec<String> = Vec::new();
        names.extend(stored.titles.iter().map(|title| one_line(&title.name)));
        let mut titles: Vec<TitleBlock> = Vec::new();
        for (title, before) in stored.titles.into_iter().zip(names.clone()) {
            let Some(mut title) = checked(title) else {
                continue;
            };
            if title.name != before {
                // The new name must not be the one of another block, wherever that stands in the list.
                let name = title.name.clone();
                let mut numbers = 2..;
                while names.iter().any(|own| same(own, &title.name)) {
                    title.name = format!("{name} ({})", numbers.next().unwrap_or_default());
                }
                names.push(title.name.clone());
                if same(&used, &before) {
                    used.clone_from(&title.name);
                }
            }
            let is_new = titles.iter().all(|own| !same(&own.name, &title.name));
            if is_new && titles.len() < MAX_TITLE_BLOCKS {
                titles.push(title);
            }
        }
        self.sheet_profile = SheetProfile {
            firm: line(&stored.firm),
            address: stored.address.iter().take(MAX_ADDRESS).map(line).collect(),
            title: used,
            punch: stored.punch,
            permit: stored.permit,
            titles,
        };
        self.logo = logo.and_then(|bytes| Logo::read(bytes).ok()).map(Arc::new);
    }

    /// The firm and the title blocks as they are now. The window writes them to the settings when they differ from what
    /// is stored.
    pub fn sheet_profile(&self) -> &SheetProfile {
        &self.sheet_profile
    }

    /// The logo as it is now, to be kept as a file of the profile.
    pub fn sheet_logo(&self) -> Option<&Arc<Logo>> {
        self.logo.as_ref()
    }

    fn own_title(&self, name: &str) -> Option<&TitleBlock> {
        let mut titles = self.sheet_profile.titles.iter();
        titles.find(|own| same(&own.name, name))
    }

    /// The block of this name, delivered or one's own.
    fn title_named(&self, name: &str) -> Option<TitleBlock> {
        delivered(name).or_else(|| self.own_title(name).cloned())
    }

    /// What the firm says about every sheet.
    pub(crate) fn firm_settings(&self) -> SheetSettings {
        let own = &self.sheet_profile;
        SheetSettings {
            firm: Firm {
                name: own.firm.clone(),
                address: own.address.clone(),
                logo: self.logo.clone(),
            },
            title: self.title_named(&own.title).unwrap_or_default(),
            punch: own.punch,
            permit: own.permit,
            ..SheetSettings::default()
        }
    }

    fn may_keep_sheets(&self) -> Result<(), CommandError> {
        if self.profile.is_allowed() {
            return Ok(());
        }
        Err(CommandError::Refused(only_in_program(
            "The firm and the title blocks",
            "Firma und Schriftfelder",
        )))
    }

    fn sheet_firm(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        self.may_keep_sheets()?;
        let mut next = self.sheet_profile.clone();
        if let Some(name) = args.text("name") {
            next.firm = short_line("name", name)?;
        }
        if let Some(address) = args.text("address") {
            let lines = address.split(';').map(|line| short_line("address", line));
            next.address = lines.collect::<Result<_, _>>()?;
            next.address.retain(|line| !line.is_empty());
            if next.address.len() > MAX_ADDRESS {
                return Err(bad(
                    "address",
                    format!("has at most {MAX_ADDRESS} lines"),
                    format!("Die Anschrift hat höchstens {MAX_ADDRESS} Zeilen"),
                ));
            }
        }
        self.sheet_profile = next;
        self.revision += 1;
        Ok(Outcome::default())
    }

    fn sheet_logo_set(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        self.may_keep_sheets()?;
        let path = PathBuf::from(need(args.text("path"), "path")?);
        let logo = Logo::read(&read_whole(&path, MAX_LOGO_FILE)?).map_err(|error| {
            refused(
                format!("The logo was not taken: {error}."),
                format!("Das Logo wurde nicht übernommen: {}.", error.german()),
            )
        })?;
        let longest = logo.size().into_iter().max().unwrap_or_default();
        self.logo = Some(Arc::new(logo));
        self.revision += 1;
        let mut outcome = Outcome::default();
        if longest < COARSE {
            outcome.notes.push(Message::new(
                format!("The logo has only {longest} pixels on its longer side and is drawn small."),
                format!("Das Logo hat auf der längeren Seite nur {longest} Pixel und wird klein gezeichnet."),
            ));
        }
        Ok(outcome)
    }

    fn sheet_logo_delete(&mut self) -> Result<Outcome, CommandError> {
        self.may_keep_sheets()?;
        self.logo = None;
        self.revision += 1;
        Ok(Outcome::default())
    }

    fn sheet_setup(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        self.may_keep_sheets()?;
        let title = match args.text("title") {
            Some(name) => Some(self.title_named(name).ok_or_else(|| unknown(name))?.name),
            None => None,
        };
        let own = &mut self.sheet_profile;
        if let Some(title) = title {
            own.title = title;
        }
        own.punch = match args.choice("punch") {
            Some("none") => Punch::None,
            Some("left") => Punch::Left,
            Some("top") => Punch::Top,
            _ => own.punch,
        };
        own.permit = match args.choice("plans") {
            Some("plan") => false,
            Some("permit") => true,
            _ => own.permit,
        };
        let value = json!({
            "title": own.title, "punch": punch_key(own.punch), "plans": plans_key(own.permit),
        });
        self.revision += 1;
        Ok(Outcome {
            value,
            ..Outcome::default()
        })
    }

    fn title_set(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        self.may_keep_sheets()?;
        let name = one_line(need(args.text("name"), "name")?);
        let new_name = args.text("new_name").map(one_line);
        let new_name = new_name.filter(|name| !name.is_empty());
        for (param, name) in [("name", Some(&name)), ("new_name", new_name.as_ref())] {
            if name.is_some_and(|name| !is_name(name)) {
                return Err(bad(
                    param,
                    format!(
                        "must have 1 to {MAX_NAME} characters and not be the name of a delivered block"
                    ),
                    format!(
                        "Der Name muss 1 bis {MAX_NAME} Zeichen haben und darf nicht der eines mitgelieferten Schriftfelds sein"
                    ),
                ));
            }
        }
        let may_replace = args.flag("replace") == Some(true);
        let from = args.text("from").map(str::trim);
        let from = from.filter(|from| !from.is_empty());
        // With `from` a new one begins; without it the one of this name is meant.
        if from.is_some() && !may_replace && self.own_title(&name).is_some() {
            return Err(taken(&name));
        }
        let mut title = match from {
            Some(from) => self.title_named(from).ok_or_else(|| unknown(from))?,
            None => self.own_title(&name).cloned().unwrap_or_default(),
        };
        for (kind, rows, width) in [
            (TitleKind::Part, "part", "part_width"),
            (TitleKind::Plan, "plan", "plan_width"),
            (TitleKind::Permit, "permit", "permit_width"),
        ] {
            let form = title.form_mut(kind);
            if let Some(text) = args.text(rows) {
                form.rows = read_rows(rows, text, form, kind)?;
            }
            if let Some(given) = args.number(width) {
                form.width = given;
            }
            form.check(kind).map_err(|error| {
                title_error(
                    if error == TitleError::Width {
                        width
                    } else {
                        rows
                    },
                    error,
                )
            })?;
        }
        let other = new_name.as_ref().filter(|new| !same(new, &name));
        let other = other.filter(|new| self.own_title(new).is_some());
        if let Some(other) = other.filter(|_| !may_replace) {
            return Err(taken(other));
        }
        let own = &mut self.sheet_profile;
        if let Some(other) = other {
            own.titles.retain(|own| !same(&own.name, other));
        }
        title.name = new_name.unwrap_or_else(|| name.clone());
        let count = own.titles.len();
        let value = json!({ "title": title.name });
        let used = title.name.clone();
        if let Some(slot) = own.titles.iter_mut().find(|own| same(&own.name, &name)) {
            if same(&own.title, &name) {
                own.title.clone_from(&title.name);
            }
            *slot = title;
        } else if count >= MAX_TITLE_BLOCKS {
            return Err(too_many());
        } else {
            own.titles.push(title);
        }
        if args.flag("use") == Some(true) {
            own.title = used;
        }
        self.revision += 1;
        Ok(Outcome {
            value,
            ..Outcome::default()
        })
    }

    fn title_delete(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        self.may_keep_sheets()?;
        let name = need(args.text("name"), "name")?;
        if self.own_title(name).is_none() {
            return Err(unknown(name));
        }
        let own = &mut self.sheet_profile;
        own.titles.retain(|own| !same(&own.name, name));
        if same(&own.title, name) {
            own.title.clear();
        }
        self.revision += 1;
        Ok(Outcome::default())
    }

    fn title_list(&self) -> Outcome {
        let language = match self.csv.language {
            Language::German => SheetLanguage::German,
            Language::English => SheetLanguage::English,
        };
        let own = &self.sheet_profile;
        let delivered = [DELIVERED, STRIP].map(|[name, _]| delivered(name).unwrap_or_default());
        let titles = delivered.iter().chain(&own.titles).map(|title| {
            json!({
                "name": title.name, "in_use": same(&title.name, &own.title),
                "part": written_rows(&title.part), "part_width": title.part.width,
                "plan": written_rows(&title.plan), "plan_width": title.plan.width,
                "permit": written_rows(&title.permit), "permit_width": title.permit.width,
            })
        });
        let fields = TitleField::ALL.iter().map(|field| {
            json!({
                "field": field.key(), "label": field.label(language),
                "on_parts": field.is_on(TitleKind::Part), "on_plans": field.is_on(TitleKind::Plan),
                "on_permits": field.is_on(TitleKind::Permit),
            })
        });
        Outcome {
            value: json!({
                "titles": titles.collect::<Vec<_>>(), "fields": fields.collect::<Vec<_>>(),
                "logo": self.logo.is_some(), "punch": punch_key(own.punch),
                "plans": plans_key(own.permit),
            }),
            ..Outcome::default()
        }
    }

    fn export_titles(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let path = PathBuf::from(need(args.text("path"), "path")?);
        let name = args
            .text("name")
            .map(str::trim)
            .filter(|name| !name.is_empty());
        let titles = match name {
            Some(name) => vec![self.own_title(name).ok_or_else(|| unknown(name))?.clone()],
            None => self.sheet_profile.titles.clone(),
        };
        if titles.is_empty() {
            return Err(refused(
                "There are no title blocks of your own yet.",
                "Es gibt noch keine eigenen Schriftfelder.",
            ));
        }
        let count = titles.len();
        let file = TitleFile {
            fratocad_title_blocks: VERSION,
            title_blocks: titles,
        };
        let bytes = serde_json::to_vec_pretty(&file).map_err(|_| {
            refused(
                "The title blocks cannot be written.",
                "Die Schriftfelder lassen sich nicht schreiben.",
            )
        })?;
        write_file(&path, &bytes)?;
        let mut outcome = Outcome::default();
        outcome
            .notes
            .push(said(count, ["written", "geschrieben"], &[]));
        Ok(outcome)
    }

    fn import_titles(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        self.may_keep_sheets()?;
        let path = PathBuf::from(need(args.text("path"), "path")?);
        let bytes = read_whole(&path, LARGEST_FILE)?;
        let file: TitleFile = serde_json::from_slice(&bytes).map_err(|_| {
            refused(
                "This is no file with title blocks of FratoCAD, or it is damaged.",
                "Das ist keine Datei mit Schriftfeldern von FratoCAD, oder sie ist beschädigt.",
            )
        })?;
        if file.fratocad_title_blocks != VERSION {
            let version = file.fratocad_title_blocks;
            return Err(refused(
                format!(
                    "The file has version {version} of title blocks, and this FratoCAD knows only version {VERSION}. Nothing was read."
                ),
                format!(
                    "Die Datei hat Version {version} der Schriftfelder, dieses FratoCAD kennt nur Version {VERSION}. Es wurde nichts gelesen."
                ),
            ));
        }
        if !(1..=MAX_TITLE_BLOCKS).contains(&file.title_blocks.len()) {
            return Err(refused(
                format!("The file must have 1 to {MAX_TITLE_BLOCKS} title blocks."),
                format!("Die Datei muss 1 bis {MAX_TITLE_BLOCKS} Schriftfelder enthalten."),
            ));
        }
        let mut next = self.sheet_profile.titles.clone();
        let (mut read, mut known, mut notes) = (Vec::new(), 0, Vec::new());
        for title in file.title_blocks {
            let name = shorten(&title.name);
            let unusable = || {
                refused(
                    format!("The title block {name} in the file cannot be used. Nothing was read."),
                    format!(
                        "Das Schriftfeld „{name}“ in der Datei ist nicht brauchbar. Es wurde nichts gelesen."
                    ),
                )
            };
            let mut title = checked(title).ok_or_else(unusable)?;
            let short: String = title.name.chars().take(MAX_NAME - 5).collect();
            let mut names =
                (2..=MAX_TITLE_BLOCKS + 2).map(|n| format!("{} ({n})", short.trim_end()));
            // It may be here under the name that it was given when it was read before.
            let is_here = |own: &TitleBlock, name: &str| {
                let forms = [TitleKind::Part, TitleKind::Plan, TitleKind::Permit];
                same(&own.name, name)
                    && forms
                        .iter()
                        .all(|kind| own.form(*kind) == title.form(*kind))
            };
            let all = std::iter::once(title.name.clone()).chain(names.clone());
            let mut all = all.map(|name| next.iter().any(|own| is_here(own, &name)));
            if all.any(|is_here| is_here) {
                known += 1;
                continue;
            }
            let is_free = |name: &str| next.iter().all(|own| !same(&own.name, name));
            if !is_free(&title.name) {
                let free = names.find(|name| is_free(name)).ok_or_else(unusable)?;
                notes.push(Message::new(
                    format!("There is another title block {name} here. The one of the file is called {free}."),
                    format!("Ein anderes Schriftfeld „{name}“ gibt es hier schon. Das aus der Datei heißt „{free}“."),
                ));
                title.name = free;
            }
            read.push(title.name.clone());
            next.push(title);
        }
        if next.len() > MAX_TITLE_BLOCKS {
            return Err(too_many());
        }
        let mut outcome = Outcome::default();
        if !read.is_empty() {
            self.sheet_profile.titles = next;
            self.revision += 1;
            outcome
                .notes
                .push(said(read.len(), ["read", "gelesen"], &read));
        }
        if known > 0 {
            outcome.notes.push(Message::new(
                format!(
                    "{known} {} here already.",
                    plural(known, "title block is", "title blocks are")
                ),
                format!(
                    "{known} {} schon da.",
                    plural(known, "Schriftfeld ist", "Schriftfelder sind")
                ),
            ));
        }
        outcome.notes.extend(notes);
        outcome.value = json!({ "titles": read });
        Ok(outcome)
    }

    /// Everything the window shows of project, firm and title blocks.
    pub(crate) fn sheet_view(&self) -> SheetView {
        let own = &self.sheet_profile;
        let used = self.title_named(&own.title).unwrap_or_default().name;
        let form = |form: &TitleForm| TitleFormView {
            width: form.width,
            rows: (form.rows.iter())
                .map(|row| TitleRowView {
                    height: row.height,
                    large: row.large,
                    beside: row.beside,
                    cells: (row.cells.iter())
                        .map(|cell| (stacked(cell), cell.width))
                        .collect(),
                })
                .collect(),
        };
        let view = |title: &TitleBlock, [en, de]: [&str; 2], is_own: bool| TitleBlockView {
            name: Message::new(en, de),
            is_own,
            is_used: same(&title.name, &used),
            part: form(&title.part),
            plan: form(&title.plan),
            permit: form(&title.permit),
        };
        let delivered = [DELIVERED, STRIP].into_iter().filter_map(|names| {
            let title = delivered(names[0])?;
            Some(view(&title, names, false))
        });
        let titles = delivered.chain((own.titles.iter()).map(|title| {
            let names = [title.name.as_str(); 2];
            view(title, names, true)
        }));
        let fields = TitleField::ALL.iter().map(|field| TitleFieldView {
            key: field.key().to_owned(),
            label: Message::new(
                field.label(SheetLanguage::English),
                field.label(SheetLanguage::German),
            ),
            on_parts: field.is_on(TitleKind::Part),
            on_plans: field.is_on(TitleKind::Plan),
            on_permits: field.is_on(TitleKind::Permit),
            levels: field.part_of_height(),
        });
        SheetView {
            project: (self.history.state().project).view(self.csv.language == Language::German),
            firm: own.firm.clone(),
            address: own.address.clone(),
            logo: self.logo.as_ref().map(|logo| logo.size()),
            punch: punch_key(own.punch),
            plans_for_permit: own.permit,
            titles: titles.collect(),
            fields: fields.collect(),
        }
    }

    /// A title block as it comes onto a sheet. What nobody has filled in yet shows an example, or one would not see where it
    /// stands.
    pub(crate) fn title_view(&self, name: &str, kind: KindView) -> Option<SheetPicture> {
        let (kind, paper) = match kind {
            KindView::Part => (TitleKind::Part, Paper::A4),
            KindView::Plan => (TitleKind::Plan, Paper::A3),
            KindView::Permit => (TitleKind::Permit, Paper::A3),
        };
        let german = self.csv.language == Language::German;
        let language = if german {
            SheetLanguage::German
        } else {
            SheetLanguage::English
        };
        let mut settings = self.sheet_settings(paper, language);
        settings.title = self.title_named(name)?;
        let data = &mut settings.data;
        for (own, [en, de]) in [
            (
                &mut settings.project,
                ["New roof for a barn", "Neues Scheunendach"],
            ),
            (&mut settings.file, ["barn.frato", "scheune.frato"]),
            (
                &mut data.name,
                ["New roof for a barn", "Neues Scheunendach"],
            ),
            (&mut data.number, ["2026-014", "2026-014"]),
            (&mut data.client, ["Example family", "Familie Beispiel"]),
            (
                &mut data.site,
                ["1 Example Lane, Sampletown", "Beispielweg 1, Musterstadt"],
            ),
            (&mut data.parcel, ["Plot 120/4", "Flur 3, Flurstück 120/4"]),
            (&mut data.designer, ["C. Sample", "C. Muster"]),
            (&mut data.drawn_by, ["A. Sample", "A. Muster"]),
            (&mut data.checked_by, ["B. Sample", "B. Muster"]),
            (
                &mut data.remark,
                ["Check sizes on site", "Maße am Bau prüfen"],
            ),
            (
                &mut settings.firm.name,
                ["Sample Carpentry", "Zimmerei Muster"],
            ),
        ] {
            if own.is_empty() {
                *own = if german { de } else { en }.to_owned();
            }
        }
        for line in data.own.len()..MAX_OWN_LINES {
            let heading = if german { "Eigene Zeile" } else { "Own line" };
            data.own
                .push([format!("{heading} {}", line + 1), "…".to_owned()]);
        }
        if settings.firm.address.is_empty() {
            let lines = ["Beispielweg 2", "99999 Musterstadt"];
            settings.firm.address = lines.map(str::to_owned).to_vec();
        }
        if settings.changes.is_empty() {
            let text = if german {
                "Erste Ausgabe"
            } else {
                "First issue"
            };
            settings.changes.push(Change {
                index: "A".to_owned(),
                date: settings.date.clone(),
                text: text.to_owned(),
            });
        }
        let sheet = title_picture(&settings, kind).ok()?;
        let lines = sheet.lines.iter().map(|line| {
            let points = line.points.iter().map(|at| at.to_array());
            (line.kind.width(), points.collect())
        });
        let texts = sheet.texts.iter().map(|text| SheetText {
            at: text.at.to_array(),
            height: text.height,
            width: text.width,
            is_bold: text.bold,
            text: text.content.clone(),
        });
        let images = sheet.pictures.iter().map(|picture| SheetImage {
            at: picture.at.to_array(),
            size: picture.size.to_array(),
            pixels: picture.logo.size(),
            rgba: picture.logo.pixels().into(),
        });
        Some(SheetPicture {
            size: sheet.size.to_array(),
            lines: lines.collect(),
            texts: texts.collect(),
            images: images.collect(),
        })
    }
}

/// The bytes of a file that has no more than so many.
pub(crate) fn read_whole(path: &Path, most: u64) -> Result<Vec<u8>, CommandError> {
    use std::io::Read;
    let too_large = || {
        let mib = most >> 20;
        refused(
            format!("The file is larger than {mib} MiB."),
            format!("Die Datei ist größer als {mib} MiB."),
        )
    };
    if std::fs::metadata(path).map_err(unread(path))?.len() > most {
        return Err(too_large());
    }
    let file = std::fs::File::open(path).map_err(unread(path))?;
    let mut bytes = Vec::new();
    // It may grow while it is read.
    file.take(most + 1)
        .read_to_end(&mut bytes)
        .map_err(unread(path))?;
    if u64::try_from(bytes.len()).is_ok_and(|size| size <= most) {
        Ok(bytes)
    } else {
        Err(too_large())
    }
}

fn said(count: usize, [en, de]: [&str; 2], names: &[String]) -> Message {
    let few: Vec<String> = names.iter().take(10).map(|name| shorten(name)).collect();
    let names = if few.is_empty() {
        String::new()
    } else {
        format!(": {}", few.join(", "))
    };
    Message::new(
        format!(
            "{count} {} {en}{names}",
            plural(count, "title block", "title blocks")
        ),
        format!(
            "{count} {} {de}{names}",
            plural(count, "Schriftfeld", "Schriftfelder")
        ),
    )
}
