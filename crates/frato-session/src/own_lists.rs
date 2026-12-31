//! Lists of one's own: layouts that somebody made of the delivered ones, kept in the profile for all drawings and
//! handed on as files. Specification: `docs/specs/lists.md`, section 1.

use std::path::PathBuf;

use frato_command::{
    CommandError, CommandGroup, CommandSpec, Fallback, Language, LayoutColumn, LayoutField,
    LayoutView, Message, Outcome, ParamKind, ParamSpec, plural,
};
use frato_lists::{
    ColumnField, ColumnSpec, FieldKind, Formula, ListLayout, MAX_LAYOUT_TEXT, SectionKind, SortKey,
    Unit, builtin_layouts, field_label,
};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::commands::refused;
use crate::handed_on::{self, Kind, only_in_program};
use crate::modules::Module;
use crate::params::{Args, bad, need, shorten};
use crate::session::Session;
use crate::specs::{choice, p, spec, t};

/// Most lists of one's own.
pub const MAX_LAYOUTS: usize = 100;
/// Most that all of them take together, in bytes: they share the file with the settings, which is read up to 1 MiB.
const LARGEST_WHOLE: usize = 512 << 10;
/// Most a single list takes in the settings, in bytes.
const LARGEST_LAYOUT: usize = 64 << 10;
/// What the id of a list of one's own begins with.
pub(crate) const OWN: &str = "own:";

pub(crate) static MODULE: Module = Module {
    specs: SPECS,
    run: |session, id, args| match id {
        "list.layout" => session.layout_set(args),
        "list.layout_delete" => session.layout_delete(args),
        "list.layouts" => Ok(session.layout_list()),
        "file.export_layouts" => session.export_layouts(args),
        "file.import_layouts" => session.import_layouts(args),
        _ => Err(CommandError::Unknown(id.to_owned())),
    },
    available: |_, _, _| Ok(()),
};

static SECTIONS: [frato_command::Choice; 3] = [
    choice("rect", "Timbers", "Kanthölzer"),
    choice("round", "Round timbers", "Rundhölzer"),
    choice("panel", "Panels", "Platten"),
];

const NAME: ParamSpec = p(
    "name",
    "Name of the list",
    "Name der Liste",
    ParamKind::Text,
    Fallback::Required,
);
const PATH: ParamSpec = p("path", "File", "Datei", ParamKind::Path, Fallback::Required);

const fn words(name: &'static str, en: &'static str, de: &'static str) -> ParamSpec {
    p(name, en, de, ParamKind::Text, Fallback::Optional)
}

static SPECS: &[CommandSpec] = &[
    spec(
        "list.layout",
        t("ownlist", "eigeneliste"),
        t("Own list", "Eigene Liste"),
        t(
            "Makes a list of your own or changes it: which columns it has and in which order, how it is sorted, where it has subtotals and which parts it takes. It is kept for all drawings and stands beside the delivered lists. What is left out stays as it is; a new list begins as the one in `from`. Entries are separated by `;`. A column is `field:unit:decimals:heading`, for example `length:m:2`, or worked out from others, `=weight/running_metres::1:kg per metre`; behind a field to sort by, `down` means falling.",
            "Legt eine eigene Liste an oder ändert sie: welche Spalten sie hat und in welcher Reihenfolge, wonach sie sortiert ist, wo Zwischensummen stehen und welche Teile sie nimmt. Sie gilt für alle Zeichnungen und steht neben den mitgelieferten Listen. Was fehlt, bleibt, wie es ist; eine neue Liste beginnt wie die in „from“. Einträge trennt ein `;`. Eine Spalte ist `Feld:Einheit:Stellen:Überschrift`, zum Beispiel `Länge:m:2`, oder aus anderen berechnet, `=Gewicht/Laufmeter::1:kg je Meter`; `ab` hinter einem Feld sortiert fallend.",
        ),
        CommandGroup::List,
        None,
        &[
            NAME,
            words("from", "List it begins with", "Liste, mit der sie beginnt"),
            words(
                "columns",
                "Columns, separated by ;",
                "Spalten, getrennt durch ;",
            ),
            words("sort", "Sorted by", "Sortiert nach"),
            words("subtotals", "Subtotals for", "Zwischensummen je"),
            words(
                "only_names",
                "Only these names (* stands for any text)",
                "Nur diese Namen (* steht für beliebigen Text)",
            ),
            words("only_groups", "Only these groups", "Nur diese Gruppen"),
            words(
                "only_materials",
                "Only these materials",
                "Nur diese Materialien",
            ),
            p(
                "only_sections",
                "Only this kind of parts",
                "Nur diese Art von Teilen",
                ParamKind::Choices(&SECTIONS),
                Fallback::Optional,
            ),
            p(
                "merge",
                "Equal parts in one row",
                "Gleiche Teile in einer Zeile",
                ParamKind::Flag,
                Fallback::Optional,
            ),
            p(
                "total",
                "Grand total",
                "Gesamtsumme",
                ParamKind::Flag,
                Fallback::Optional,
            ),
            words("new_name", "New name", "Neuer Name"),
        ],
    ),
    spec(
        "list.layout_delete",
        t("ownlistdrop", "eigenelistelöschen"),
        t("Delete own list", "Eigene Liste löschen"),
        t(
            "Deletes a list of your own. The delivered lists stay.",
            "Löscht eine eigene Liste. Die mitgelieferten bleiben.",
        ),
        CommandGroup::List,
        None,
        &[NAME],
    ),
    spec(
        "list.layouts",
        t("ownlists", "eigenelisten"),
        t("Show own lists", "Eigene Listen zeigen"),
        t(
            "Gives the lists with everything that is set in them, and the fields that a column can show. Changes nothing.",
            "Gibt die Listen mit allem, was in ihnen eingestellt ist, und die Felder, die eine Spalte zeigen kann. Ändert nichts.",
        ),
        CommandGroup::List,
        None,
        &[],
    ),
    spec(
        "file.export_layouts",
        t("listformsout", "listenvorlagenaus"),
        t("Write own lists", "Eigene Listen in Datei"),
        t(
            "Writes your own lists into a file for a colleague, one of them or all.",
            "Schreibt deine eigenen Listen in eine Datei für einen Kollegen, eine davon oder alle.",
        ),
        CommandGroup::File,
        None,
        &[PATH, words("name", "Only this list", "Nur diese Liste")],
    ),
    spec(
        "file.import_layouts",
        t("listformsin", "listenvorlagenein"),
        t("Read own lists", "Eigene Listen einlesen"),
        t(
            "Reads lists from the file of a colleague. Another one of a name that you have already comes in with a number behind it.",
            "Liest Listen aus der Datei eines Kollegen. Eine andere mit einem Namen, den du schon hast, bekommt eine Nummer dahinter.",
        ),
        CommandGroup::File,
        None,
        &[PATH],
    ),
];

#[derive(Serialize, Deserialize)]
struct LayoutFile {
    fratocad_lists: u32,
    lists: Vec<ListLayout>,
}

fn fold(text: &str) -> String {
    text.trim().to_lowercase()
}

fn is_name(text: &str) -> bool {
    let long = text.chars().count() > MAX_LAYOUT_TEXT;
    !text.trim().is_empty() && !long && !text.contains(char::is_control)
}

/// Whether a delivered list has this name in one of the languages, also one that is no layout.
fn is_delivered(name: &str) -> bool {
    let name = fold(name);
    let mut kinds = crate::lists::LAYOUTS.iter();
    kinds.any(|kind| {
        [kind.key, kind.label.en, kind.label.de]
            .map(fold)
            .contains(&name)
    })
}

/// The delivered list that has this id or title.
fn delivered(name: &str) -> Option<ListLayout> {
    let name = fold(name);
    let fits = |list: &ListLayout| {
        [&list.id, &list.name_de, &list.name_en]
            .map(|own| fold(own))
            .contains(&name)
    };
    builtin_layouts().into_iter().find(fits)
}

fn named(mut layout: ListLayout, name: &str) -> ListLayout {
    let name = name.trim();
    layout.id = format!("{OWN}{name}");
    layout.name_de = name.to_owned();
    layout.name_en = name.to_owned();
    layout
}

/// A list from a file or from the settings as it can be used, or why not.
fn checked(mut layout: ListLayout) -> Result<ListLayout, String> {
    if !is_name(&layout.name_de) {
        return Err("name".to_owned());
    }
    let is_small = |bytes: Vec<u8>| bytes.len() <= LARGEST_LAYOUT;
    layout.validate().map_err(|error| error.to_string())?;
    if !layout.to_json().is_ok_and(is_small) {
        return Err("size".to_owned());
    }
    // The entries of the command are separated by it.
    for column in &mut layout.columns {
        for label in [&mut column.label_de, &mut column.label_en]
            .into_iter()
            .flatten()
        {
            *label = label.replace(';', ",");
        }
    }
    if delivered(&layout.base).is_none_or(|base| base.id != layout.base) {
        layout.base.clear();
    }
    let name = layout.name_de.clone();
    Ok(named(layout, &name))
}

/// The part of a name that leaves room for a number behind it.
fn shortened(name: &str) -> &str {
    let end = name.char_indices().nth(MAX_LAYOUT_TEXT - 6);
    end.and_then(|(end, _)| name.get(..end))
        .unwrap_or(name)
        .trim_end()
}

fn unusable(name: &str) -> CommandError {
    let name = shorten(name);
    refused(
        format!("The list {name} in the file cannot be used. Nothing was read."),
        format!("Die Liste „{name}“ in der Datei ist nicht brauchbar. Es wurde nichts gelesen."),
    )
}

fn unknown(name: &str) -> CommandError {
    let name = shorten(name);
    refused(
        format!("There is no list {name}."),
        format!("Es gibt keine Liste „{name}“."),
    )
}

fn entries(text: &str) -> impl Iterator<Item = &str> {
    text.split(';')
        .map(str::trim)
        .filter(|word| !word.is_empty())
}

/// The fields to choose from. A list has the parts that are made and no others, so what they are for says nothing.
fn offered() -> impl Iterator<Item = ColumnField> {
    ColumnField::all().filter(|field| *field != ColumnField::Role)
}

fn unit_named(word: &str) -> Option<Unit> {
    let word = word.trim().replace('²', "2").replace('³', "3");
    let all = [Unit::Mm, Unit::Cm, Unit::M, Unit::M2, Unit::M3, Unit::Kg];
    all.into_iter().find(|unit| unit.symbol() == word)
}

fn section_key(kind: SectionKind) -> &'static str {
    match kind {
        SectionKind::Rect => "rect",
        SectionKind::Round => "round",
        SectionKind::Panel => "panel",
    }
}

impl Session {
    /// The user's own lists, from the profile. What cannot be used is dropped.
    pub fn set_profile_layouts(&mut self, layouts: Vec<ListLayout>) {
        self.layouts.clear();
        for layout in layouts
            .into_iter()
            .filter_map(|layout| checked(layout).ok())
        {
            if self.own_layout(&layout.name_de).is_none() && self.layouts.len() < MAX_LAYOUTS {
                self.layouts.push(layout);
            }
        }
    }

    /// They as they are now. The window writes them to the settings when they differ from what is stored.
    pub fn profile_layouts(&self) -> &[ListLayout] {
        &self.layouts
    }

    pub(crate) fn own_layout(&self, name: &str) -> Option<&ListLayout> {
        let name = fold(name);
        self.layouts.iter().find(|own| fold(&own.name_de) == name)
    }

    fn may_keep_layouts(&self) -> Result<(), CommandError> {
        if self.profile.is_allowed() {
            return Ok(());
        }
        Err(CommandError::Refused(only_in_program(
            "Lists of your own",
            "Eigene Listen",
        )))
    }

    /// The lists are kept in the settings, so together they must not be larger than those can be.
    fn keep_layouts(&mut self, layouts: Vec<ListLayout>) -> Result<(), CommandError> {
        if layouts.len() > MAX_LAYOUTS {
            return Err(refused(
                format!("There can be up to {MAX_LAYOUTS} lists of your own."),
                format!("Es kann bis zu {MAX_LAYOUTS} eigene Listen geben."),
            ));
        }
        let size = serde_json::to_vec_pretty(&layouts).map_or(usize::MAX, |bytes| bytes.len());
        if size > LARGEST_WHOLE {
            let most = LARGEST_WHOLE >> 10;
            return Err(refused(
                format!(
                    "All your own lists together can take up to {most} KiB. Nothing was changed."
                ),
                format!(
                    "Alle eigenen Listen zusammen können bis zu {most} KiB groß sein. Es wurde nichts geändert."
                ),
            ));
        }
        self.layouts = layouts;
        self.revision += 1;
        Ok(())
    }

    /// The own fields of the drawing: key and titles.
    fn own_fields(&self) -> Vec<(String, Message)> {
        let columns = self.history.state().names.field_columns().into_iter();
        let fields = columns.filter_map(|column| {
            let ColumnField::Attribute(key) = column.field else {
                return None;
            };
            let title = |label: Option<String>| label.unwrap_or_else(|| key.clone());
            let title = Message::new(title(column.label_en), title(column.label_de));
            Some((key, title))
        });
        fields.collect()
    }

    /// The headings of own fields are those of the drawing.
    pub(crate) fn with_titles(&self, mut layout: ListLayout) -> ListLayout {
        let fields = self.own_fields();
        for column in &mut layout.columns {
            if let ColumnField::Formula(formula) = &column.field {
                // With all titles it may be too long for a heading; then the usual one has to do.
                let label = formula_label(formula, &fields);
                let fits = |text: &String| text.chars().count() <= MAX_LAYOUT_TEXT;
                if fits(&label.de) && fits(&label.en) {
                    column.label_de.get_or_insert(label.de);
                    column.label_en.get_or_insert(label.en);
                }
                continue;
            }
            let ColumnField::Attribute(key) = &column.field else {
                continue;
            };
            if let Some((_, title)) = fields.iter().find(|(own, _)| own == key) {
                column.label_de.get_or_insert_with(|| title.de.clone());
                column.label_en.get_or_insert_with(|| title.en.clone());
            }
        }
        layout
    }

    /// The field that somebody means by a word, or the formula behind a `=`.
    fn field_named(&self, word: &str, old: &ListLayout) -> Option<ColumnField> {
        if let Some(text) = word.trim().strip_prefix('=') {
            let formula = self.formula_of(text, old).ok()?;
            return Some(ColumnField::Formula(Box::new(formula)));
        }
        let wanted = fold(word);
        for before in ["share:", "anteil ", "share of "] {
            if let Some(rest) = wanted.strip_prefix(before) {
                let inner = self.field_named(rest, old)?;
                let share = ColumnField::from_key(&format!("share:{}", inner.key()));
                return matches!(share, ColumnField::Share(_)).then_some(share);
            }
        }
        self.plain_field(word, old)
    }

    /// The formula that somebody typed, or the part of it that says nothing.
    fn formula_of(&self, text: &str, old: &ListLayout) -> Result<Formula, String> {
        let name = |word: &str| {
            let known = || self.plain_field(word, old);
            let own = || word.strip_prefix("attr:").filter(|key| is_name(key));
            known().or_else(|| own().map(|key| ColumnField::Attribute(key.trim().to_owned())))
        };
        Formula::read(text, &name)
    }

    /// The field that somebody means by a word, no share and no formula.
    fn plain_field(&self, word: &str, old: &ListLayout) -> Option<ColumnField> {
        let wanted = fold(word);
        let says = |label: &Message| fold(&label.de) == wanted || fold(&label.en) == wanted;
        let is_meant = |field: &ColumnField| field.key() == wanted || says(&field_label(field));
        if let Some(field) = ColumnField::all().find(is_meant) {
            return Some(field);
        }
        let own = self.own_fields().into_iter().find(|(key, title)| {
            fold(key) == wanted || fold(&format!("attr:{key}")) == wanted || says(title)
        });
        if let Some((key, _)) = own {
            return Some(ColumnField::Attribute(key));
        }
        // What the list has already is known, also from another drawing or a newer version.
        let columns = old.columns.iter().map(|column| &column.field);
        let mut there = columns
            .chain(old.sort.iter().map(|key| &key.field))
            .chain(&old.group_by);
        there.find(|field| field.key() == word.trim()).cloned()
    }

    fn field_of(
        &self,
        name: &str,
        word: &str,
        old: &ListLayout,
    ) -> Result<ColumnField, CommandError> {
        if let Some(field) = self.field_named(word, old) {
            return Ok(field);
        }
        if let Some(key) = word.trim().strip_prefix("attr:").filter(|key| is_name(key)) {
            return Ok(ColumnField::Attribute(key.trim().to_owned()));
        }
        if let Some(text) = word.trim().strip_prefix('=') {
            let rest = shorten(&self.formula_of(text, old).err().unwrap_or_default());
            return Err(bad(
                name,
                format!(
                    "the formula cannot be read from \"{rest}\" on. It has fields that are numbers, numbers, + - * / and brackets, for example =count*length/1000"
                ),
                format!(
                    "Die Formel ist ab „{rest}“ nicht zu lesen. Sie besteht aus Feldern mit Zahlen, Zahlen, + - * / und Klammern, zum Beispiel =Anzahl*Länge/1000"
                ),
            ));
        }
        let word = shorten(word);
        let labels: Vec<Message> = offered().map(|field| field_label(&field)).collect();
        let list = |of: fn(&Message) -> &str| labels.iter().map(of).collect::<Vec<_>>().join(", ");
        Err(bad(
            name,
            format!(
                "there is no field \"{word}\". There are: {}",
                list(|label| &label.en)
            ),
            format!(
                "Ein Feld „{word}“ gibt es nicht. Es gibt: {}",
                list(|label| &label.de)
            ),
        ))
    }

    /// `left`: the columns of the list that none of the entries before this one meant.
    fn column_of(
        &self,
        text: &str,
        old: &ListLayout,
        left: &mut Vec<&ColumnSpec>,
    ) -> Result<ColumnSpec, CommandError> {
        let words: Vec<&str> = text.split(':').collect();
        // The key of a field may have a colon in it, so the longest one that is known counts.
        let known = (1..=words.len()).rev().find_map(|count| {
            let word = words.get(..count)?.join(":");
            Some((self.field_named(&word, old)?, count))
        });
        let (field, count) = match known {
            Some(known) => known,
            None => {
                let count = if words.first() == Some(&"attr") { 2 } else { 1 };
                let word = words.get(..count).unwrap_or(&words).join(":");
                (self.field_of("columns", &word, old)?, count)
            }
        };
        let rest = words.get(count..).unwrap_or_default();
        let part = |at: usize| {
            rest.get(at)
                .map(|word| word.trim())
                .filter(|w| !w.is_empty())
        };
        let unit = match part(0) {
            None => None,
            Some(word) => {
                let unit = unit_named(word).filter(|unit| field.units().contains(unit));
                Some(unit.ok_or_else(|| {
                    let units: Vec<&str> = field.units().into_iter().map(Unit::symbol).collect();
                    let (word, units) = (shorten(word), units.join(", "));
                    let label = field_label(&field);
                    bad(
                        "columns",
                        format!(
                            "{} cannot be shown in {word}. Units: {}",
                            label.en,
                            if units.is_empty() { "none" } else { &units }
                        ),
                        format!(
                            "{} geht nicht in {word}. Einheiten: {}",
                            label.de,
                            if units.is_empty() { "keine" } else { &units }
                        ),
                    )
                })?)
            }
        };
        let decimals = match part(1) {
            None => None,
            Some(word) => Some(word.parse::<u8>().ok().filter(|d| *d <= 9).ok_or_else(|| {
                bad(
                    "columns",
                    format!("{} is no number of decimals from 0 to 9", shorten(word)),
                    format!(
                        "{} ist keine Zahl von Nachkommastellen von 0 bis 9",
                        shorten(word)
                    ),
                )
            })?),
        };
        let heading = rest.get(2..).unwrap_or_default().join(":");
        let heading = heading.trim();
        if heading.chars().count() > MAX_LAYOUT_TEXT {
            return Err(bad(
                "columns",
                format!("a heading has at most {MAX_LAYOUT_TEXT} characters"),
                format!("Eine Überschrift hat höchstens {MAX_LAYOUT_TEXT} Zeichen"),
            ));
        }
        let is_headed = |column: &ColumnSpec| {
            let labels = [&column.label_de, &column.label_en].into_iter().flatten();
            let labels: Vec<&String> = labels.collect();
            labels.iter().any(|label| *label == heading)
                || (labels.is_empty() && heading.is_empty())
        };
        // Of two columns of a field the one that is more like the entry is meant.
        let own = left.iter().enumerate();
        let own = own.filter(|(_, column)| column.field == field);
        let before = own.max_by_key(|(at, column)| {
            let same = [
                column.unit == unit,
                column.decimals == decimals,
                is_headed(column),
            ];
            (same.iter().filter(|same| **same).count(), usize::MAX - at)
        });
        let before = before.map(|(at, _)| at).map(|at| left.remove(at).clone());
        let mut column = before.unwrap_or_else(|| ColumnSpec::new(field));
        (column.unit, column.decimals) = (unit, decimals);
        if decimals.is_some() {
            column.extra.remove("decimals");
        }
        if !is_headed(&column) {
            let heading = (!heading.is_empty()).then(|| heading.to_owned());
            (column.label_de, column.label_en) = (heading.clone(), heading);
        }
        Ok(column)
    }

    fn sort_of(&self, text: &str, old: &ListLayout) -> Result<SortKey, CommandError> {
        let (word, descending) = match text.rsplit_once(char::is_whitespace) {
            Some((word, way)) => match fold(way).as_str() {
                "ab" | "absteigend" | "fallend" | "down" | "desc" => (word, true),
                "auf" | "aufsteigend" | "steigend" | "up" | "asc" => (word, false),
                _ => (text, false),
            },
            None => (text, false),
        };
        let field = self.field_of("sort", word, old)?;
        Ok(SortKey { field, descending })
    }

    /// The list that these values make: a changed one, or a new one from another.
    fn layout_of(&self, args: &Args) -> Result<ListLayout, CommandError> {
        let name = need(args.text("name"), "name")?.trim();
        let wrong_name = |param: &str| {
            bad(
                param,
                "must have 1 to 80 characters in one line and not be the name of a delivered list",
                "Der Name muss 1 bis 80 Zeichen in einer Zeile haben und darf nicht der einer mitgelieferten Liste sein",
            )
        };
        if !is_name(name) || is_delivered(name) {
            return Err(wrong_name("name"));
        }
        let mut layout = match args
            .text("from")
            .map(str::trim)
            .filter(|from| !from.is_empty())
        {
            Some(from) => match self.own_layout(from) {
                Some(own) => own.clone(),
                // With the columns that it shows for this drawing.
                None => {
                    let from = delivered(from).ok_or_else(|| unknown(from))?;
                    self.list_layout(&from.id, false)?
                }
            },
            None => match self.own_layout(name) {
                Some(own) => own.clone(),
                None => self.list_layout(crate::doc::PRODUCTION, false)?,
            },
        };
        if !layout.id.starts_with(OWN) {
            layout.base = layout.id.clone();
        }
        let old = layout.clone();
        if let Some(text) = args.text("columns") {
            let mut left: Vec<&ColumnSpec> = old.columns.iter().collect();
            let columns = entries(text).map(|text| self.column_of(text, &old, &mut left));
            layout.columns = columns.collect::<Result<_, _>>()?;
            if layout.columns.is_empty() {
                return Err(bad(
                    "columns",
                    "a list needs at least one column",
                    "Eine Liste braucht mindestens eine Spalte",
                ));
            }
        }
        if let Some(text) = args.text("sort") {
            let keys = entries(text).map(|text| self.sort_of(text, &old));
            layout.sort = keys.collect::<Result<_, _>>()?;
        }
        if let Some(text) = args.text("subtotals") {
            let fields = entries(text).map(|text| self.field_of("subtotals", text, &old));
            layout.group_by = fields.collect::<Result<_, _>>()?;
            let mut groups = layout.group_by.iter();
            if groups.any(|field| matches!(field, ColumnField::Formula(_))) {
                return Err(bad(
                    "subtotals",
                    "a formula makes no groups; name a field",
                    "Eine Formel bildet keine Gruppen; ein Feld nennen",
                ));
            }
        }
        for (param, patterns) in [
            ("only_names", &mut layout.filter.names),
            ("only_groups", &mut layout.filter.groups),
            ("only_materials", &mut layout.filter.materials),
        ] {
            if let Some(text) = args.text(param) {
                *patterns = entries(text).map(str::to_owned).collect();
            }
        }
        if let Some(kinds) = args.choices("only_sections") {
            let all = [SectionKind::Rect, SectionKind::Round, SectionKind::Panel];
            let kinds = all
                .into_iter()
                .filter(|kind| kinds.contains(&section_key(*kind)));
            layout.filter.sections = kinds.collect();
            if layout.filter.sections.len() == all.len() {
                layout.filter.sections.clear();
            }
        }
        layout.merge_equal = args.flag("merge").unwrap_or(layout.merge_equal);
        layout.grand_total = args.flag("total").unwrap_or(layout.grand_total);
        let new_name = args
            .text("new_name")
            .map(str::trim)
            .filter(|name| !name.is_empty());
        if let Some(new) = new_name {
            let other = self.own_layout(new).filter(|_| fold(new) != fold(name));
            if !is_name(new) || is_delivered(new) || other.is_some() {
                return Err(match other {
                    Some(_) => refused(
                        format!("There is a list {} already.", shorten(new)),
                        format!("Eine Liste „{}“ gibt es schon.", shorten(new)),
                    ),
                    None => wrong_name("new_name"),
                });
            }
        }
        checked(named(layout, new_name.unwrap_or(name))).map_err(|_| {
            refused(
                "So a list cannot be: at most 100 columns, 4 subtotals, 20 fields to sort by, 50 names in a choice.",
                "So geht die Liste nicht: höchstens 100 Spalten, 4 Zwischensummen, 20 Felder zum Sortieren, 50 Namen in einer Auswahl.",
            )
        })
    }

    fn layout_set(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        self.may_keep_layouts()?;
        let layout = self.layout_of(args)?;
        let name = fold(need(args.text("name"), "name")?);
        let id = layout.id.clone();
        let mut next = self.layouts.clone();
        match next.iter_mut().find(|own| fold(&own.name_de) == name) {
            Some(slot) => *slot = layout,
            None => next.push(layout),
        }
        self.keep_layouts(next)?;
        Ok(Outcome {
            value: json!({ "layout": id }),
            ..Outcome::default()
        })
    }

    fn layout_delete(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        self.may_keep_layouts()?;
        let name = need(args.text("name"), "name")?;
        if self.own_layout(name).is_none() {
            return Err(unknown(name));
        }
        let name = fold(name);
        self.layouts.retain(|own| fold(&own.name_de) != name);
        self.revision += 1;
        Ok(Outcome::default())
    }

    /// The delivered lists that have a layout, then those of one's own.
    pub(crate) fn layout_views(&self) -> Vec<LayoutView> {
        let all = builtin_layouts().into_iter();
        all.chain(self.layouts.iter().cloned()).map(view).collect()
    }

    /// The fields that a column can show.
    pub(crate) fn layout_fields(&self) -> Vec<LayoutField> {
        let own = self.own_fields().into_iter();
        let own = own.map(|(key, title)| (ColumnField::Attribute(key), title));
        let share = |of: ColumnField| ColumnField::Share(Box::new(of));
        let shares = [
            ColumnField::Count,
            ColumnField::Volume,
            ColumnField::Weight,
            ColumnField::Price,
        ];
        let known = offered().chain(shares.map(share));
        let known = known.map(|field| {
            let label = field_label(&field);
            (field, label)
        });
        // The formulas of one's own lists can be taken into another one.
        let titles = self.own_fields();
        let mut formulas: Vec<(ColumnField, Message)> = Vec::new();
        for column in self.layouts.iter().flat_map(|layout| &layout.columns) {
            if let ColumnField::Formula(formula) = &column.field
                && !formulas.iter().any(|(own, _)| *own == column.field)
            {
                formulas.push((column.field.clone(), formula_label(formula, &titles)));
            }
        }
        let fields = known
            .chain(own)
            .chain(formulas)
            .map(|(field, label)| LayoutField {
                units: field.units().into_iter().map(Unit::symbol).collect(),
                is_number: field.kind() != FieldKind::Text,
                key: field.key(),
                label,
            });
        fields.collect()
    }

    fn layout_list(&self) -> Outcome {
        let lists = self.layout_views().into_iter().map(|list| {
            let columns = list.columns.iter().map(|column| {
                json!({
                    "field": column.field, "unit": column.unit, "decimals": column.decimals,
                    "heading": column.heading,
                })
            });
            json!({
                "name": list.name.get(self.csv.language), "own": list.is_own,
                "columns": columns.collect::<Vec<_>>(),
                "sort": list.sort, "subtotals": list.subtotals,
                "only_names": list.only_names, "only_groups": list.only_groups,
                "only_materials": list.only_materials, "only_sections": list.only_sections,
                "merge": list.merge, "total": list.total,
            })
        });
        let fields = self.layout_fields().into_iter().map(|field| {
            json!({
                "field": field.key, "label": field.label.get(self.csv.language),
                "units": field.units,
            })
        });
        let value = json!({
            "lists": lists.collect::<Vec<_>>(), "fields": fields.collect::<Vec<_>>(),
        });
        Outcome {
            value,
            notes: self.about_layouts(),
            ..Outcome::default()
        }
    }

    /// The answer of `list.layouts` for people.
    fn about_layouts(&self) -> Vec<Message> {
        let own: Vec<String> = self
            .layouts
            .iter()
            .map(|own| shorten(&own.name_de))
            .collect();
        let own = match own.as_slice() {
            [] => Message::new(
                "There are no lists of your own yet.",
                "Es gibt noch keine eigenen Listen.",
            ),
            own => {
                let own = own.join(", ");
                Message::new(format!("Own lists: {own}"), format!("Eigene Listen: {own}"))
            }
        };
        let fields = self.layout_fields();
        let list = |of: fn(&Message) -> &str| {
            let labels = fields.iter().map(|field| of(&field.label));
            labels.collect::<Vec<_>>().join(", ")
        };
        let fields = Message::new(
            format!("Fields for the columns: {}", list(|label| &label.en)),
            format!("Felder für die Spalten: {}", list(|label| &label.de)),
        );
        vec![own, fields]
    }

    fn export_layouts(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let path = PathBuf::from(need(args.text("path"), "path")?);
        let name = args
            .text("name")
            .map(str::trim)
            .filter(|name| !name.is_empty());
        let lists = match name {
            Some(name) => vec![self.own_layout(name).ok_or_else(|| unknown(name))?.clone()],
            None => self.layouts.clone(),
        };
        if lists.is_empty() {
            return Err(refused(
                "There are no lists of your own yet.",
                "Es gibt noch keine eigenen Listen.",
            ));
        }
        let count = lists.len();
        let file = LayoutFile {
            fratocad_lists: handed_on::VERSION,
            lists,
        };
        let bytes = serde_json::to_vec_pretty(&file).map_err(|_| {
            refused(
                "The lists cannot be written.",
                "Die Listen lassen sich nicht schreiben.",
            )
        })?;
        handed_on::write(&path, &bytes, Kind::Layouts)?;
        Ok(said(count, ["written", "geschrieben"], None))
    }

    fn import_layouts(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        self.may_keep_layouts()?;
        let path = PathBuf::from(need(args.text("path"), "path")?);
        let file: LayoutFile = handed_on::read_json(&path, Kind::Layouts)?;
        if file.lists.is_empty() || file.lists.len() > MAX_LAYOUTS {
            return Err(refused(
                format!("The file must have 1 to {MAX_LAYOUTS} lists."),
                format!("Die Datei muss 1 bis {MAX_LAYOUTS} Listen enthalten."),
            ));
        }
        let mut next = self.layouts.clone();
        let (mut read, mut known, mut notes) = (Vec::new(), 0, Vec::new());
        for layout in file.lists {
            let name = layout.name_de.clone();
            let mut layout = checked(layout).map_err(|_| unusable(&name))?;
            let name = layout.name_de.clone();
            // It may have come in before, with a number behind its name.
            let is_known = |own: &ListLayout| {
                let numbered = own.name_de.strip_prefix(shortened(&name));
                let number = numbered.and_then(|rest| rest.strip_prefix(" (")?.strip_suffix(')'));
                let is_numbered = number.is_some_and(|number| number.parse::<u32>().is_ok());
                (is_numbered || fold(&own.name_de) == fold(&name))
                    && named(own.clone(), &name) == layout
            };
            if next.iter().any(is_known) {
                known += 1;
                continue;
            }
            let is_free = |name: &str| {
                let taken = next.iter().any(|own| fold(&own.name_de) == fold(name));
                !taken && !is_delivered(name)
            };
            if !is_free(&name) {
                let mut names =
                    (2..=MAX_LAYOUTS + 2).map(|n| format!("{} ({n})", shortened(&name)));
                let free = names
                    .find(|name| is_free(name))
                    .ok_or_else(|| unusable(&name))?;
                notes.push(Message::new(
                    format!("There is another list {name} here. The one of the file is called {free}."),
                    format!("Eine andere Liste „{name}“ gibt es hier schon. Die aus der Datei heißt „{free}“."),
                ));
                layout = named(layout, &free);
            }
            read.push(layout.name_de.clone());
            next.push(layout);
        }
        self.keep_layouts(next)?;
        let mut outcome = said(read.len(), ["read", "gelesen"], Some(&read));
        if known > 0 {
            outcome.notes.push(Message::new(
                format!(
                    "{known} {} here already.",
                    plural(known, "list is", "lists are")
                ),
                format!(
                    "{known} {} schon da.",
                    plural(known, "Liste ist", "Listen sind")
                ),
            ));
        }
        outcome.notes.extend(notes);
        outcome.value = json!({ "lists": read });
        Ok(outcome)
    }
}

fn said(count: usize, [en, de]: [&str; 2], names: Option<&[String]>) -> Outcome {
    let names = names.filter(|names| !names.is_empty());
    let names = names.map_or_else(String::new, |names| {
        let few: Vec<String> = names.iter().take(10).map(|name| shorten(name)).collect();
        format!(": {}", few.join(", "))
    });
    let mut outcome = Outcome::default();
    outcome.notes.push(Message::new(
        format!("{count} {} {en}{names}", plural(count, "list", "lists")),
        format!("{count} {} {de}{names}", plural(count, "Liste", "Listen")),
    ));
    outcome
}

/// A formula with the headings of its fields, those of the drawing for its own ones. It can be typed like that.
fn formula_label(formula: &Formula, titles: &[(String, Message)]) -> Message {
    let label = |field: &ColumnField| {
        let title = titles.iter().find(|(key, _)| match field {
            ColumnField::Attribute(own) => own == key,
            _ => false,
        });
        title.map_or_else(|| field_label(field), |(_, title)| title.clone())
    };
    Message::new(
        formula.text(&|field| label(field).en, " ", '.'),
        formula.text(&|field| label(field).de, " ", ','),
    )
}

fn view(layout: ListLayout) -> LayoutView {
    let columns = layout.columns.iter().map(|column| LayoutColumn {
        field: column.field.key(),
        unit: column.unit.map_or("", Unit::symbol),
        decimals: column.decimals,
        heading: column.label_de.clone().unwrap_or_default(),
    });
    let sort = layout.sort.iter().map(|key| {
        let down = if key.descending { " down" } else { "" };
        format!("{}{down}", key.field.key())
    });
    let sections = layout.filter.sections.iter();
    LayoutView {
        is_own: layout.id.starts_with(OWN),
        columns: columns.collect(),
        sort: sort.collect::<Vec<_>>().join("; "),
        subtotals: (layout.group_by.iter().map(ColumnField::key))
            .collect::<Vec<_>>()
            .join("; "),
        only_names: layout.filter.names.join("; "),
        only_groups: layout.filter.groups.join("; "),
        only_materials: layout.filter.materials.join("; "),
        only_sections: sections.map(|kind| section_key(*kind)).collect(),
        merge: layout.merge_equal,
        total: layout.grand_total,
        name: Message::new(
            layout.name(Language::English),
            layout.name(Language::German),
        ),
        id: layout.id,
    }
}
