//! Part lists from the document and the volumes of the solids.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};

use frato_command::coverage::{Coverage, Decision};
use frato_command::{
    Among, Choice, CommandError, CommandGroup, CommandSpec, CuttingChoice, Fallback, InsulationBy,
    InsulationChoice, Language, ListColumn, ListKind, ListRow, ListView, Message, Next, Outcome,
    ParamKind, ParamSpec, PartFilter, Text, colour, plural,
};
use frato_geom::{DVec3, Frame, Shape};
use frato_lists::{
    Align, BuiltList, ColumnField, ColumnSpec, CsvSettings, CutGroup, CuttingPlan, CuttingSettings,
    Filter, GroupPlan, LeftOut, ListContext, ListItem, ListLayout, ListTable, MissingVolume,
    Numbering, PartInput, PlacedPiece, RowKind, Section as ListSection, StockLength, Unweighed,
    build_list, builtin_layouts, column_keys, cut_groups, cut_section, cutting_table, list_to_csv,
    plan_sections, to_xlsx,
};
use frato_materials::{Filling, Material, Materials};
use frato_timber::{Body, ElementId, Kind, MAX_DIMENSION, Role, Section};
use serde_json::{Value, json};

use crate::boards::short;
use crate::building::{Mark, state_label};
use crate::commands::{list_error, refused, write_file};
use crate::doc::{Doc, ORDER, PRODUCTION};
use crate::element_list::ELEMENT_LIST;
use crate::element_screws_list::SCREW_LIST;
use crate::engine::{Engine, PlannedPart};
use crate::insulation_list::{INSULATION_LIST, no_insulation};
use crate::list_each::EACH;
use crate::list_print::is_pdf;
use crate::loads::{LOAD_LIST, no_plan};
use crate::metre_boards::Sorted;
use crate::modules::Module;
use crate::numbers::NUMBER_BY;
use crate::own_lists::OWN;
use crate::params::{Args, bad, need, shorten};
use crate::plan_sheets::drawing_list::DRAWING_LIST;
use crate::room_list::ROOM_LIST;
use crate::session::Session;
use crate::specs::{choice, p, spec, t};
use crate::storey_names::IN_STOREY;
use crate::views::{IN_VIEW, PARTS, among};

pub(crate) static MODULE: Module = Module {
    specs: SPECS,
    run: |session, id, args| match id {
        "list.number" => session.list_number(args),
        "list.export" => session.list_export(args),
        "list.cutting" => session.list_cutting(args),
        _ => Err(CommandError::Unknown(id.to_owned())),
    },
    available: |session, _, _| session.need_elements(),
};

pub(crate) static PURPOSES: [Choice; 2] = [
    choice(
        "production",
        "Production (drawings, cutting)",
        "Produktion (Zeichnung, Abbund)",
    ),
    choice("order", "Order (buying timber)", "Bestellung (Holz kaufen)"),
];

static SOLIDS: [Choice; 2] = [
    choice("summary", "Summary", "Summe"),
    choice("omit", "Omit", "Ohne"),
];
pub(crate) static LAYOUTS: [Choice; 10] = [
    choice("production", "Production list", "Produktionsliste"),
    choice("order", "Order list", "Bestellliste"),
    choice("sheets", "Panel list", "Plattenliste"),
    choice("material", "Material summary", "Materialzusammenstellung"),
    choice(ELEMENT_LIST, "Element list", "Elementliste"),
    Choice {
        key: ROOM_LIST,
        label: Text::new("Room list", "Raumliste"),
        also: &["room", "raum", "räume"],
    },
    Choice {
        key: LOAD_LIST,
        label: Text::new("Load plan", "Verladeliste"),
        also: &["load", "ladung", "ladungen", "verladeplan"],
    },
    Choice {
        key: DRAWING_LIST,
        label: Text::new("Drawing list", "Zeichnungsliste"),
        also: &["drawing", "plans", "zeichnungen", "pläne"],
    },
    Choice {
        key: INSULATION_LIST,
        label: Text::new("Insulation and membranes", "Dämmung und Folien"),
        also: &["membranes", "dämmung", "dämmliste", "folien"],
    },
    crate::element_screws_list::CHOICE,
];

const STATE_FIELD: &str = "_building_state";

static LANGUAGES: [Choice; 2] = [
    choice("de", "German", "Deutsch"),
    choice("en", "English", "Englisch"),
];

pub(crate) const GROUP: ParamSpec = p(
    "group",
    "Only this group (* stands for any text)",
    "Nur diese Gruppe (* steht für beliebigen Text)",
    ParamKind::Text,
    Fallback::Optional,
);

pub(crate) const LANGUAGE: ParamSpec = p(
    "language",
    "Language of the list",
    "Sprache der Liste",
    ParamKind::Choice(&LANGUAGES),
    Fallback::Optional,
);

/// The bars where neither the command nor the material nor the settings say a length.
const USUAL_STOCK: &str = "13000";
/// The lengths of boards, where nobody set any.
const BOARD_STOCK: &str = "3000 4000 5000";
const USUAL_KERF: f64 = 5.0;
const USUAL_TRIM: f64 = 10.0;
/// No saw for timber or boards takes more than this. A stock length or a trim that got into the saw kerf does.
const WIDEST_KERF: f64 = 30.0;
/// The most different stock lengths one cutting plan takes.
const MOST_STOCK: usize = 50;
/// Most parts that a note names.
pub(crate) const MOST_NAMED: usize = 10;
/// Most lines to type that a note has for materials.
const MOST_LINES: usize = 3;
/// A list has sums on this many levels at most.
const MOST_GROUPS: usize = 4;
/// A list takes this many columns at most.
const MOST_COLUMNS: usize = 100;

static SPECS: &[CommandSpec] = &[
    spec(
        "list.number",
        t("number", "nummern"),
        t("Number parts", "Teile nummerieren"),
        t(
            "Gives equal pieces the same part number and keeps numbers that are still right.",
            "Gibt gleichen Teilen dieselbe Positionsnummer und behält Nummern, die noch stimmen.",
        ),
        CommandGroup::List,
        None,
        &[
            p(
                "purpose",
                "Number for",
                "Nummer für",
                ParamKind::Choice(&PURPOSES),
                Fallback::Text("production"),
            ),
            p(
                "start",
                "First number",
                "Erste Nummer",
                ParamKind::Count,
                Fallback::Number(1.0),
            ),
            p(
                "keep",
                "Keep numbers that are still right",
                "Gültige Nummern behalten",
                ParamKind::Flag,
                Fallback::Flag(true),
            ),
            p(
                "by",
                "Give new numbers by",
                "Neue Nummern vergeben nach",
                ParamKind::Choice(&NUMBER_BY),
                Fallback::Text("group"),
            ),
            p(
                "block",
                "Room for each assembly (100: 1, 101, 201)",
                "Platz für jede Baugruppe (100: 1, 101, 201)",
                ParamKind::Count,
                Fallback::Optional,
            ),
            PARTS,
            IN_STOREY,
            IN_VIEW,
            p(
                "single",
                "A number of its own for every part, also for equal ones",
                "Jedem Teil eine eigene Nummer, auch gleichen",
                ParamKind::Flag,
                Fallback::Flag(false),
            ),
            p(
                "gapless",
                "New numbers in one row, where so many are free",
                "Neue Nummern am Stück, wo so viele frei sind",
                ParamKind::Flag,
                Fallback::Flag(false),
            ),
        ],
    ),
    spec(
        "list.export",
        t("list", "liste"),
        t("Export list", "Liste ausgeben"),
        t(
            "Writes a list as a table. The file name ends in .csv, in .xlsx for Excel or in .pdf to print.",
            "Schreibt eine Liste als Tabelle. Der Dateiname endet auf .csv, für Excel auf .xlsx oder zum Drucken auf .pdf.",
        ),
        CommandGroup::List,
        None,
        &[
            p(
                "layout",
                "List",
                "Liste",
                ParamKind::Choice(&LAYOUTS),
                Fallback::Text("production"),
            ),
            p("path", "File", "Datei", ParamKind::Path, Fallback::Required),
            GROUP,
            IN_STOREY,
            IN_VIEW,
            PARTS,
            LANGUAGE,
            p(
                "colour",
                "Colour (a column; parts of different colours get a row each)",
                "Farbe (eine Spalte; Teile mit verschiedenen Farben bekommen je eine Zeile)",
                ParamKind::Flag,
                Fallback::Flag(false),
            ),
            p(
                "by_element",
                "By elements (a column for the element of each part, and sums for each element)",
                "Nach Elementen (eine Spalte für das Element jedes Teils, dazu Summen je Element)",
                ParamKind::Flag,
                Fallback::Flag(false),
            ),
            p(
                "by_assembly",
                "By assemblies (a column for the assembly of each part, and sums for each assembly)",
                "Nach Baugruppen (eine Spalte für die Baugruppe jedes Teils, dazu Summen je Baugruppe)",
                ParamKind::Flag,
                Fallback::Flag(false),
            ),
            p(
                "own",
                "List of your own, by its name",
                "Eigene Liste, mit ihrem Namen",
                ParamKind::Text,
                Fallback::Optional,
            ),
            EACH,
            p(
                "state",
                "Building state (production list)",
                "Bauzustand (Produktionsliste)",
                ParamKind::Choice(&[
                    choice("existing", "Existing", "Bestand"),
                    choice("demolished", "Demolished", "Abbruch"),
                    choice("new", "New", "Neubau"),
                    choice("after", "After", "Nachher"),
                ]),
                Fallback::Optional,
            ),
            p(
                "solid",
                "Solid walls",
                "Massivwände",
                ParamKind::Choice(&SOLIDS),
                Fallback::Text("summary"),
            ),
        ],
    ),
    spec(
        "list.cutting",
        t("cutting", "zuschnitt"),
        t("Cutting plan", "Zuschnittplan"),
        t(
            "Divides the beams among bars of the lengths in stock with as little waste as possible. Without `stock` the lengths in a material row of your own count, then those of the settings, then the shipped ones of the material, else 13000.",
            "Verteilt die Balken mit möglichst wenig Verschnitt auf Stangen der vorhandenen Längen. Ohne `stock` gelten die Lagerlängen einer eigenen Materialzeile, dann die der Einstellungen, dann die mitgelieferten des Materials, sonst 13000.",
        ),
        CommandGroup::List,
        None,
        &[
            p(
                "stock",
                "Stock lengths (for example 6000 13000 or 5x8000)",
                "Lagerlängen (zum Beispiel 6000 13000 oder 5x8000)",
                ParamKind::Text,
                Fallback::Optional,
            ),
            p(
                "kerf",
                "Saw kerf",
                "Sägeschnitt",
                ParamKind::Length,
                Fallback::Number(USUAL_KERF),
            ),
            p(
                "trim",
                "Trim at the start (without trim_end at the end too)",
                "Besäumen vorn (ohne trim_end auch hinten)",
                ParamKind::Length,
                Fallback::Number(USUAL_TRIM),
            ),
            p(
                "trim_end",
                "Trim at the end (otherwise as at the start)",
                "Besäumen hinten (sonst wie vorn)",
                ParamKind::Length,
                Fallback::Optional,
            ),
            GROUP,
            IN_STOREY,
            IN_VIEW,
            PARTS,
            p("path", "File", "Datei", ParamKind::Path, Fallback::Required),
            LANGUAGE,
        ],
    ),
];

/// A list that is ready to be written.
pub(crate) struct Listed {
    pub table: ListTable,
    /// What the answer says about each element, if it is the list of them.
    pub elements: Option<Vec<Value>>,
    pub notes: Vec<Message>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Omitted {
    State,
    Solid,
    Bought,
    Infill,
    Aid,
    Scope,
    Group,
    Layout,
    Name,
}

const BOUGHT: (&str, &str) = ("bought in", "zugekauft");
const INFILL: (&str, &str) = ("bought infill", "zugekaufte Ausfachung");
const AID: (&str, &str) = ("auxiliary part", "Hilfsteil");
const SOLID: (&str, &str) = ("solid course", "Massivschicht");

impl Omitted {
    /// Why a solid course or a part with the role of an auxiliary one is in no list.
    fn never_made(
        id: ElementId,
        is_solid: bool,
        bought: &HashSet<ElementId>,
        infill: &HashSet<ElementId>,
    ) -> Self {
        if is_solid {
            Self::Solid
        } else if infill.contains(&id) {
            Self::Infill
        } else if bought.contains(&id) {
            Self::Bought
        } else {
            Self::Aid
        }
    }
}

/// What a file for the saw leaves out as the lists do, each kind with its number.
pub(crate) fn never_made(doc: &Doc, ids: &[ElementId]) -> Option<Message> {
    let (bought, windows) = (doc.bought(), doc.constructions.bought());
    let infill = doc.constructions.timberwall_infill().collect();
    let kinds = [
        BOUGHT,
        (
            "bought for windows and doors",
            "zugekauft für Fenster und Türen",
        ),
        INFILL,
        AID,
        SOLID,
    ];
    let mut counts = [0_usize; 5];
    for &id in ids {
        let [own, window, fill, aid, solid] = &mut counts;
        let is_solid = doc.model.element(id).is_some_and(|own| own.is_solid);
        *match Omitted::never_made(id, is_solid, &bought, &infill) {
            Omitted::Solid => solid,
            Omitted::Infill => fill,
            Omitted::Bought if windows.contains(&id) => window,
            Omitted::Bought => own,
            _ => aid,
        } += 1;
    }
    let there = kinds.iter().zip(counts).filter(|(_, count)| *count > 0);
    let (en, de): (Vec<_>, Vec<_>) = there
        .map(|((en, de), count)| (format!("{en} ({count})"), format!("{de} ({count})")))
        .unzip();
    (!en.is_empty()).then(|| {
        Message::new(
            format!("Not in the file, as in the lists: {}.", en.join(", ")),
            format!("Wie in den Listen nicht in der Datei: {}.", de.join(", ")),
        )
    })
}

/// Check each table separately, but explain a selected part only once across saved views.
pub(crate) struct ListCheck {
    state: Option<&'static str>,
    batch: bool,
    selected: bool,
    outside: Option<BTreeSet<ElementId>>,
    left: BTreeMap<ElementId, Omitted>,
    details: Vec<Message>,
}

impl ListCheck {
    pub(crate) fn new(among: Among) -> Self {
        Self {
            selected: among == Among::Selected,
            state: None,
            batch: false,
            outside: None,
            left: BTreeMap::new(),
            details: Vec::new(),
        }
    }

    /// Parts already absent from the production inputs. Use the same scope as for the stock.
    fn non_stock(
        doc: &Doc,
        only: Option<&BTreeSet<ElementId>>,
        filter: &Filter,
        selected: bool,
        purchase: Option<&Filter>,
    ) -> (Self, BTreeSet<ElementId>) {
        // Send marked non-stock parts through the same state count as the production inputs.
        let marks = purchase.map(|_| doc.part_marks()).unwrap_or_default();
        let mut old = BTreeSet::new();
        let mut check = Self::new(Among::All);
        let bought = doc.bought();
        let infill = doc.constructions.timberwall_infill().collect();
        for (id, e) in doc.model.elements() {
            if only.is_some_and(|ids| !ids.contains(&id))
                || !(e.is_solid || doc.role(e) == Role::Auxiliary)
            {
                continue;
            }
            let a = &e.attributes;
            let why = if !filter.takes_group(&a.group) {
                if !selected {
                    continue;
                }
                Omitted::Group
            } else if purchase.is_some_and(|layout| {
                use frato_lists::SectionKind;
                let kind = match &e.kind {
                    Kind::Panel { .. } => SectionKind::Panel,
                    Kind::Beam { section, .. } | Kind::Body(Body { section, .. }) => {
                        match section {
                            Section::Rect { .. } => SectionKind::Rect,
                            Section::Round { .. } => SectionKind::Round,
                        }
                    }
                };
                !layout.takes_fields(&a.name, &a.group, &a.material, "", kind)
            }) {
                if !selected {
                    continue;
                }
                Omitted::Layout
            } else if marks.contains_key(&id) && !bought.contains(&id) {
                old.insert(id);
                continue;
            } else {
                Omitted::never_made(id, e.is_solid, &bought, &infill)
            };
            check.left.insert(id, why);
        }
        (check, old)
    }

    pub(crate) fn report(mut self, doc: &Doc) -> Outcome {
        if let Some(ids) = self.outside {
            self.left
                .extend(ids.into_iter().map(|id| (id, Omitted::Scope)));
        }
        let mut out = Outcome {
            details: self.details,
            ..Outcome::default()
        };
        for (why, en, de) in [
            (Omitted::State, "building state", "Bauzustand"),
            (Omitted::Bought, BOUGHT.0, BOUGHT.1),
            (Omitted::Aid, AID.0, AID.1),
            (Omitted::Infill, INFILL.0, INFILL.1),
            (Omitted::Solid, SOLID.0, SOLID.1),
            (
                Omitted::Scope,
                "outside the view or storey",
                "außerhalb der Ansicht oder des Geschosses",
            ),
            (Omitted::Group, "another group", "andere Gruppe"),
            (Omitted::Layout, "list filter", "Listenfilter"),
            (
                Omitted::Name,
                "excluded by name",
                "über den Namen ausgeschlossen",
            ),
        ] {
            let ids = self.left.iter().filter(|(_, reason)| **reason == why);
            let mut names = ids.map(|(id, _)| doc.model.called(*id));
            let mut few = names.by_ref().take(3).collect::<Vec<_>>();
            if few.is_empty() {
                continue;
            }
            // What a filter leaves out is wanted. Its number is enough.
            let is_wanted = !self.selected
                || matches!(
                    why,
                    Omitted::Scope | Omitted::Group | Omitted::Layout | Omitted::State
                );
            let more = if is_wanted {
                names.count()
            } else {
                let start = out.details.len();
                out.details
                    .extend(names.map(|name| {
                        Message::new(format!("{name}: {en}"), format!("{name}: {de}"))
                    }));
                out.details.len() - start
            };
            if more > 0 {
                few.push(format!("+{more}"));
            }
            let parts = if !self.selected
                || matches!(
                    why,
                    Omitted::State | Omitted::Solid | Omitted::Infill | Omitted::Bought
                ) {
                let count = self.left.values().filter(|&&reason| reason == why).count();
                format!("{count} ({})", few.join(", "))
            } else {
                few.join(", ")
            };
            let note = Message::new(
                format!("Not listed ({en}): {parts}."),
                format!("Nicht in der Liste ({de}): {parts}."),
            );
            out.notes.push(match why {
                Omitted::Bought | Omitted::Aid => note.warning(),
                _ => note,
            });
        }
        out
    }
}

/// Whether a list has a column of weights, also within another one.
fn shows_weight(layout: &ListLayout) -> bool {
    let mut fields = (layout.columns.iter()).flat_map(|column| column.field.parts());
    fields.any(|field| matches!(field, ColumnField::Weight | ColumnField::WeightEach))
}

/// What has to be entered before everything has a weight.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct ToEnter {
    /// Materials whose density nobody knows.
    pub materials: BTreeSet<String>,
    /// Parts without a material.
    pub unnamed: BTreeSet<u64>,
    /// Whether something that is no part has none, like a window.
    pub is_more_unnamed: bool,
}

impl ToEnter {
    pub fn add(&mut self, other: &Self) {
        self.materials.extend(other.materials.iter().cloned());
        self.unnamed.extend(&other.unnamed);
        self.is_more_unnamed |= other.is_more_unnamed;
    }

    /// How that is done, with lines that work as they stand: that of a material with the number behind it, that of parts
    /// without one at once.
    pub fn how(&self) -> [String; 2] {
        // What a line cannot take, the window can.
        let is_typed = |name: &&String| {
            !name.contains('"')
                && !name.contains(char::is_control)
                && name.chars().count() <= frato_materials::MAX_TEXT
        };
        let typed = self.materials.iter().filter(is_typed).take(MOST_LINES);
        let typed: Vec<String> = typed
            .map(|name| match name.chars().all(char::is_alphabetic) {
                true => name.clone(),
                false => format!("\"{name}\""),
            })
            .collect();
        let (mut en, mut de) = (String::new(), String::new());
        if !typed.is_empty() {
            let lines = |[before, density, after]: [&str; 3]| {
                let lines = typed
                    .iter()
                    .map(|name| format!("{before} {name} {density}={after}"));
                lines.collect::<Vec<_>>().join(", ")
            };
            en += &format!(
                " Enter the density, with the number in kg/m³ at the end: {}",
                lines(["`materialrow", "density", "`"])
            );
            de += &format!(
                " Trag die Rohdichte ein, mit der Zahl in kg/m³ am Ende: {}",
                lines(["„materialzeile", "rohdichte", "“"])
            );
        } else if !self.materials.is_empty() {
            en += " Enter the density in the list of materials.";
            de += " Trag die Rohdichte in der Materialliste ein.";
        }
        if !typed.is_empty() && (self.is_more_unnamed || !self.unnamed.is_empty()) {
            en.push('.');
            de.push('.');
        }
        if !self.unnamed.is_empty() {
            let (numbers, is_all) = in_runs(&self.unnamed);
            let [some_en, some_de] = match is_all {
                true => ["", ""],
                false => [" (the first of them)", " (die ersten davon)"],
            };
            en += &format!(
                " Give a material, for example `attributes {numbers} material=C24`{some_en}."
            );
            de += &format!(
                " Gib ein Material an, zum Beispiel „attribute {numbers} material=C24“{some_de}."
            );
        } else if self.is_more_unnamed {
            en += " What has no material gets one in its properties.";
            de += " Was kein Material hat, bekommt eines in seinen Eigenschaften.";
        }
        [en, de]
    }

    /// Where it is done, for a button: the properties of the parts without a material, or the list of materials.
    pub fn next(&self) -> Next {
        if self.unnamed.is_empty() {
            return to_materials();
        }
        let mut params = serde_json::Map::new();
        params.insert("elements".to_owned(), json!(self.unnamed));
        Next {
            id: "edit.select",
            label: t("Select them", "Auswählen"),
            params,
        }
    }
}

/// These parts as a line takes them, `#1-3,#7`, and whether these are all. No range has another part in it.
fn in_runs(ids: &BTreeSet<u64>) -> (String, bool) {
    let mut runs: Vec<(u64, u64)> = Vec::new();
    for id in ids {
        let is_full = runs.len() == MOST_NAMED;
        match runs.last_mut() {
            Some((_, last)) if last.checked_add(1) == Some(*id) => *last = *id,
            _ if is_full => return (typed_runs(&runs), false),
            _ => runs.push((*id, *id)),
        }
    }
    (typed_runs(&runs), true)
}

fn typed_runs(runs: &[(u64, u64)]) -> String {
    let runs = runs.iter().map(|(first, last)| match first == last {
        true => format!("#{first}"),
        false => format!("#{first}-{last}"),
    });
    runs.collect::<Vec<_>>().join(",")
}

/// The names of these materials, the first of many.
pub(crate) fn materials_named(materials: &BTreeSet<String>) -> String {
    let names = materials.iter().take(MOST_NAMED);
    let mut names: Vec<String> = names.map(|name| shorten(name)).collect();
    if materials.len() > MOST_NAMED {
        names.push("…".to_owned());
    }
    names.join(", ")
}

/// The way to the list of materials, for a button.
pub(crate) fn to_materials() -> Next {
    Next {
        id: "material.list",
        label: t("Materials", "Materialien"),
        params: serde_json::Map::new(),
    }
}

/// What the weights of a list leave out. None if they have everything.
pub(crate) fn without_weight(lacks: &Unweighed) -> Option<Message> {
    let (count, unnamed) = (lacks.parts, lacks.without_material);
    if count == 0 {
        return None;
    }
    let mut en = format!(
        "Without the weight of {count} {}.",
        plural(count as usize, "part", "parts")
    );
    let mut de = format!(
        "Ohne das Gewicht von {count} {}.",
        plural(count as usize, "Teil", "Teilen")
    );
    if unnamed > 0 {
        en += &match unnamed {
            _ if unnamed == count => " No material is given.".to_owned(),
            _ => format!(
                " {unnamed} of them {} no material.",
                plural(unnamed as usize, "has", "have")
            ),
        };
        de += &match unnamed {
            _ if unnamed == count => " Es ist kein Material angegeben.".to_owned(),
            1 => " 1 davon hat kein Material.".to_owned(),
            _ => format!(" {unnamed} davon haben kein Material."),
        };
    }
    if !lacks.materials.is_empty() {
        let names = materials_named(&lacks.materials);
        en += &format!(" The density is not known of: {names}.");
        de += &format!(" Die Rohdichte ist nicht bekannt von: {names}.");
    }
    let enter = ToEnter {
        materials: lacks.materials.clone(),
        unnamed: lacks.unnamed.clone(),
        is_more_unnamed: false,
    };
    let [how_en, how_de] = enter.how();
    Some(Message::new(en + &how_en, de + &how_de).going_on(enter.next()))
}

pub(crate) fn no_elements() -> CommandError {
    refused(
        "There is no wall with studs, no floor and no roof in elements for this list.",
        "Für diese Liste gibt es keine Wand mit Ständern, keine Decke und kein Dach in Elementen.",
    )
}

/// What a list without rows says.
fn nothing_in_it(is_narrowed: bool) -> Message {
    if is_narrowed {
        return Message::new(
            "The list is empty: no part fits the choice of view, storey, group or parts.",
            "Die Liste ist leer: Kein Teil passt zur Auswahl von Ansicht, Geschoss, Gruppe oder Teilen.",
        );
    }
    Message::new(
        "The list is empty: no part belongs into it.",
        "Die Liste ist leer: Kein Teil gehört hinein.",
    )
}

/// Whether a list goes into a file for Excel.
pub(crate) fn is_excel(path: &Path) -> bool {
    let ending = path.extension();
    ending.is_some_and(|ending| ending.eq_ignore_ascii_case("xlsx"))
}

/// Whether the list has a row for each part number and is no summary.
fn is_of_parts(layout: &ListLayout) -> bool {
    matches!(layout.id.as_str(), "production" | "order")
}

/// Puts the rows of each element together, in the order of the numbers of the elements, with its number and name in
/// front and its sums below. A list that is in groups already keeps them within each element.
fn by_element(layout: &mut ListLayout) {
    let own = [ColumnField::Element, ColumnField::ElementNumber];
    in_groups(layout, &own, ColumnField::ElementNumber);
}

/// The same for assemblies, in the order of their numbers and names.
fn by_assembly(layout: &mut ListLayout) {
    in_groups(layout, &[ColumnField::Assembly], ColumnField::Assembly);
}

/// Puts the rows with the same `group` together, above the groups that the list has, with these columns in front.
fn in_groups(layout: &mut ListLayout, own: &[ColumnField], group: ColumnField) {
    layout.group_by.retain(|field| !own.contains(field));
    layout.group_by.insert(0, group);
    layout.group_by.truncate(MOST_GROUPS);
    let is_there = |field: &ColumnField| layout.columns.iter().any(|own| own.field == *field);
    let missing = own.iter().filter(|field| !is_there(field)).cloned();
    let missing: Vec<ColumnSpec> = missing.map(ColumnSpec::new).collect();
    layout.columns.splice(0..0, missing);
    layout.columns.truncate(MOST_COLUMNS);
}

fn check_scope(
    layout: &str,
    group: Option<&str>,
    storey: Option<&str>,
) -> Result<(), CommandError> {
    if matches!(layout, ROOM_LIST | LOAD_LIST) && group.is_some_and(|s| !s.trim().is_empty()) {
        return Err(bad(
            "group",
            "rooms and loads cannot be listed by part group",
            "Räume und Ladungen lassen sich nicht nach Bauteilgruppe filtern",
        ));
    }
    if layout == LOAD_LIST && storey.is_some_and(|s| !s.trim().is_empty()) {
        return Err(bad(
            "storey",
            "a load can span several storeys; list the whole load plan",
            "Eine Ladung kann mehrere Geschosse umfassen. Gib den ganzen Verladeplan aus",
        ));
    }
    Ok(())
}

impl Session {
    fn list_export(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let path = PathBuf::from(need(args.text("path"), "path")?);
        let wanted = need(args.choice("layout"), "layout")?;
        let mut notes = Vec::new();
        let own = match args
            .text("own")
            .map(str::trim)
            .filter(|own| !own.is_empty())
        {
            None => None,
            Some(name) => {
                let own = self.own_layout(name).cloned();
                if own.is_none() {
                    notes.push(not_here(name, wanted));
                }
                own
            }
        };
        let view = args.text("view").filter(|view| !view.trim().is_empty());
        let each = args.choice("each");
        if args.given("state") && (wanted != PRODUCTION || own.is_some()) {
            return Err(bad(
                "state",
                "only for the production list",
                "nur für die Produktionsliste",
            ));
        }
        let is_of_none = own.is_none() && matches!(wanted, ROOM_LIST | LOAD_LIST);
        if is_of_none {
            check_scope(wanted, args.text("group"), args.text("storey"))?;
        }
        let is_of_drawings = own.is_none() && wanted == DRAWING_LIST;
        let among = among(args);
        let narrowed = (among != Among::All).then_some("parts");
        let in_one_go = each.map(|_| "each");
        let misfit = match (is_of_none, is_of_drawings) {
            (true, _) => view.map(|_| "view").or(in_one_go).or(narrowed),
            (_, true) => in_one_go,
            _ => None,
        };
        if let Some(param) = misfit {
            return Err(bad(
                param,
                "goes with lists of parts and elements, not with this one",
                "geht mit Listen von Teilen und Elementen, nicht mit dieser",
            ));
        }
        if let Some(each) = each {
            let mut outcome = self.lists_for_each(&path, wanted, own.as_ref(), each, args)?;
            outcome.notes.splice(0..0, notes);
            return Ok(outcome);
        }
        if is_of_drawings {
            let only = self.parts_meant(among, args.text("storey"), view)?;
            let (group, language) = (args.text("group"), self.list_language(args));
            let (table, value, remarks) = self.drawing_table(only.as_ref(), group, language)?;
            self.write_list(&path, &table, args)?;
            notes.extend(remarks);
            return Ok(Outcome {
                value,
                notes,
                ..Outcome::default()
            });
        }
        if !is_of_none {
            let only = self.parts_meant(among, args.text("storey"), view)?;
            let mut check = ListCheck::new(among);
            let listed = self.listed(wanted, own.as_ref(), only.as_ref(), args, &mut check)?;
            let report = check.report(self.history.state());
            notes.extend(report.notes);
            if listed.elements.as_ref().is_some_and(Vec::is_empty) {
                return Err(no_elements());
            }
            // It would be a file without even a heading.
            if own.is_none() && wanted == INSULATION_LIST && listed.table.rows.is_empty() {
                return Err(no_insulation());
            }
            self.write_list(&path, &listed.table, args)?;
            let group = args.text("group").filter(|group| !group.trim().is_empty());
            let is_narrowed = only.is_some() || group.is_some();
            notes.extend((listed.table.rows.is_empty()).then(|| nothing_in_it(is_narrowed)));
            notes.extend(listed.notes);
            let elements = listed.elements.map(|values| json!({ "elements": values }));
            return Ok(Outcome {
                value: elements.unwrap_or_default(),
                details: report.details,
                notes,
                ..Outcome::default()
            });
        }
        if wanted == ROOM_LIST {
            let language = self.list_language(args);
            let (table, value, remarks) = self.room_table(args.text("storey"), language)?;
            self.write_list(&path, &table, args)?;
            notes.extend(remarks);
            return Ok(Outcome {
                value,
                notes,
                ..Outcome::default()
            });
        }
        if self.history.state().loads.is_empty() {
            return Err(CommandError::Refused(self.with_kit_note(no_plan())));
        }
        let (table, value, remarks) = self.load_table(self.list_language(args))?;
        self.write_list(&path, &table, args)?;
        notes.extend(remarks);
        Ok(Outcome {
            value,
            notes,
            ..Outcome::default()
        })
    }

    /// A list of parts or of the elements, of `only` these parts if they are given.
    pub(crate) fn listed(
        &self,
        wanted: &str,
        own: Option<&ListLayout>,
        only: Option<&BTreeSet<ElementId>>,
        args: &Args,
        check: &mut ListCheck,
    ) -> Result<Listed, CommandError> {
        let (group, language) = (args.text("group"), self.list_language(args));
        if own.is_none() && wanted == ELEMENT_LIST {
            let (table, values, notes) = self.element_table(only, group, language)?;
            return Ok(Listed {
                table,
                elements: Some(values),
                notes,
            });
        }
        if own.is_none() && wanted == INSULATION_LIST {
            return self.insulation_table(only, args);
        }
        if own.is_none() && wanted == SCREW_LIST {
            return self.listed_element_screws(only, args);
        }
        let with_colour = args.flag("colour") == Some(true);
        let mut layout = match own {
            Some(own) => self.with_titles(own.clone()),
            None => self.list_layout(wanted, with_colour)?,
        };
        if args.flag("by_assembly") == Some(true) {
            by_assembly(&mut layout);
        }
        if args.flag("by_element") == Some(true) {
            by_element(&mut layout);
        }
        check.state = args.choice("state");
        check.batch = args.given("each");
        let summary = own.is_none() && wanted == PRODUCTION && args.choice("solid") != Some("omit");
        let (mut built, numbering) =
            self.built_list(&layout, group, only, language, summary, check)?;
        // Whoever has only the file in hand has to know that the sum lacks something.
        let lacks = without_weight(&built.unweighed).filter(|_| shows_weight(&layout));
        built.table.notes.extend(lacks);
        Ok(Listed {
            notes: self.notes_on_list(&layout, &built, &numbering),
            table: built.table,
            elements: None,
        })
    }

    fn list_cutting(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let choice = CuttingChoice {
            boards: false,
            stock: args.text("stock").map(str::to_owned),
            kerf: typed(args, "kerf"),
            trim: typed(args, "trim"),
            trim_end: typed(args, "trim_end"),
        };
        let only = PartFilter {
            group: args.text("group"),
            storey: args.text("storey"),
            view: args.text("view"),
            among: among(args),
            ..PartFilter::default()
        };
        let planned = self.plan_bars(&choice, only)?;
        let plan = &planned.plan;
        let mut table = cutting_table(plan, self.list_language(args));
        table.notes.extend(planned.sorted.omitted.clone());
        self.write_list(Path::new(need(args.text("path"), "path")?), &table, args)?;
        let bars: usize = plan.groups.iter().map(|g| g.plan.bars.len()).sum();
        Ok(Outcome {
            value: json!({
                "bars": bars,
                "waste_percent": (bars > 0).then(|| round_tenth(plan.waste_percent())),
                "steel_waste_percent": plan.steel_apart().map(|(_, waste)| round_tenth(waste)),
                "groups": plan.groups.iter().map(group_value).collect::<Vec<_>>(),
                "boards": planned.boards.len(),
                "board_metres": round_tenth(planned.boards.iter().sum::<f64>() / 1000.0),
                "not_in_plan": planned.sorted.not_in_bars(),
                "without_solid": planned.unknown.iter().map(|item| item.part.id).collect::<Vec<_>>(),
            }),
            notes: self.notes_on_cutting(&choice, &planned),
            ..Outcome::default()
        })
    }

    /// The same plan for the window.
    pub(crate) fn cutting_view(
        &self,
        choice: &CuttingChoice,
        only: PartFilter<'_>,
    ) -> Result<ListView, CommandError> {
        if choice.boards {
            return self.board_view(choice, only);
        }
        let planned = self.plan_bars(choice, only)?;
        let table = cutting_table(&planned.plan, self.csv.language);
        let notes = self.notes_on_cutting(choice, &planned);
        Ok(shown(table, notes, self.csv.language))
    }

    /// The stock lengths for a material if nobody typed any. What somebody set goes before what ships.
    pub(crate) fn stock_of(
        &self,
        material: &str,
    ) -> Result<(Vec<StockLength>, StockFrom), CommandError> {
        let row = self.materials.find(material).map(|(row, _)| row);
        let row = row.filter(|row| !row.stock.is_empty());
        let lengths = |row: &Material| {
            let lengths = row.stock.iter().map(|length| StockLength {
                length: *length,
                available: None,
            });
            lengths.collect()
        };
        if let Some(own) = row.filter(|row| !row.has_shipped_stock()) {
            return Ok((lengths(own), StockFrom::OwnRow));
        }
        if let Some(setting) = &self.usual_bars.stock {
            return Ok((stock_lengths(setting)?, StockFrom::Settings));
        }
        Ok(match row {
            Some(row) if row.has_former_stock() => (lengths(row), StockFrom::Former),
            Some(shipped) => (lengths(shipped), StockFrom::Shipped),
            None => (stock_lengths(USUAL_STOCK)?, StockFrom::Usual),
        })
    }

    /// The same for the pieces of one section. Boards are shorter than timbers, if nobody set lengths. For a longer one
    /// there is the shortest timber that it comes from.
    fn stock_for(
        &self,
        group: &CutGroup,
        saw: &CuttingSettings,
    ) -> Result<StockOrigin, CommandError> {
        let material = group.material.clone();
        let (stock, from) = self.stock_of(&material)?;
        let is_set = matches!(from, StockFrom::OwnRow | StockFrom::Settings);
        let is_wood = self.materials.look(&material).filling == Filling::Timber;
        if is_set || !group.is_board || !is_wood {
            return Ok(StockOrigin {
                material,
                of_boards: false,
                stock,
                from,
            });
        }
        let mut own = stock_lengths(BOARD_STOCK)?;
        let lengths: Vec<f64> = own.iter().map(|one| one.length).collect();
        for piece in &group.pieces {
            if lengths.iter().any(|bar| saw.takes(*bar, piece.length)) {
                continue;
            }
            let longer = stock
                .iter()
                .filter(|one| saw.takes(one.length, piece.length));
            let next = longer.min_by(|a, b| a.length.total_cmp(&b.length));
            if let Some(next) = next.filter(|next| !own.contains(next)) {
                own.push(*next);
            }
        }
        own.sort_by(|a, b| a.length.total_cmp(&b.length));
        Ok(StockOrigin {
            material,
            of_boards: true,
            stock: own,
            from,
        })
    }

    /// The longest timber in stock of a material.
    pub(crate) fn longest_in_stock(&self, material: &str) -> Option<f64> {
        let (stock, _) = self.stock_of(material).ok()?;
        let lengths = stock.iter().map(|one| one.length);
        lengths.reduce(f64::max)
    }

    /// The parts of a group, a storey, a saved view and what is visible or chosen that belong into a cutting plan, and how
    /// many of them their names keep out of it.
    pub(crate) fn items_to_cut(
        &self,
        only: PartFilter<'_>,
    ) -> Result<(Vec<ListItem>, usize, Option<Message>), CommandError> {
        let storey = self.parts_meant(only.among, only.storey, only.view)?;
        let (mut items, _) = self.list_items(storey.as_ref(), self.csv.language)?;
        let filter = Filter {
            groups: groups(only.group),
            ..Filter::default()
        };
        items.retain(|item| filter.takes(item));
        let all = items.len();
        self.keep_in_list(&mut items, "cutting");
        let kept_out = all - items.len();
        let doc = self.history.state();
        let (extra, mut old) = ListCheck::non_stock(
            doc,
            storey.as_ref(),
            &filter,
            false,
            Some(&Filter::default()),
        );
        let omitted = self.for_building(
            &mut items,
            "cutting",
            self.csv.language,
            &mut Vec::new(),
            &mut old,
            None,
        );
        let other = extra.report(doc);
        let omitted = omitted.into_iter().chain(other.notes).reduce(|a, b| {
            Message::new(format!("{} {}", a.en, b.en), format!("{} {}", a.de, b.de))
        });
        Ok((items, kept_out, omitted))
    }

    fn plan_bars(
        &self,
        choice: &CuttingChoice,
        only: PartFilter<'_>,
    ) -> Result<PlannedBars, CommandError> {
        let typed = choice.stock.as_deref().map(stock_lengths).transpose()?;
        let usual = &self.usual_bars;
        let trim = choice.trim.or(usual.trim).unwrap_or(USUAL_TRIM);
        // Whoever types only the start means both ends.
        let end = choice.trim_end.or(choice.trim).or(usual.trim_end);
        let settings = CuttingSettings {
            stock: Vec::new(),
            kerf: choice.kerf.or(usual.kerf).unwrap_or(USUAL_KERF),
            trim_start: trim,
            trim_end: end.unwrap_or(trim),
            // Trims that somebody set are meant.
            yields: choice.trim.or(usual.trim).is_none() && end.is_none(),
        };
        check_kerf(settings.kerf)?;
        if let Some(typed) = &typed {
            check_trims(&settings, typed)?;
        }
        let sorted = self.sorted_out(self.items_to_cut(only)?)?;
        // What has no solid is no timber that somebody could saw.
        let solid = self.with_engine(|engine| {
            let parts = engine.plan().into_iter().flat_map(|plan| &plan.parts);
            let solid = parts.filter(|planned| {
                let done = engine.evaluated(&planned.key);
                done.is_some_and(|done| done.is_solid())
            });
            solid.map(|planned| planned.id.0).collect::<BTreeSet<u64>>()
        });
        let solid = solid.unwrap_or_default();
        let items = sorted.bars.iter().cloned();
        let (items, unknown): (Vec<_>, Vec<_>) =
            items.partition(|item| solid.contains(&item.part.id));
        let rules = self.oversize_rules();
        let groups = cut_groups(&items, &rules, &self.materials).map_err(list_error)?;
        let mut origins: Vec<StockOrigin> = Vec::new();
        let model = &self.history.state().model;
        let mut plan = CuttingPlan {
            groups: Vec::new(),
            without_solid: (unknown.iter())
                .map(|item| LeftOut {
                    label: model.called(ElementId(item.part.id)),
                    material: item.part.material.clone(),
                    section: cut_section(item, &rules),
                })
                .collect(),
        };
        let mut sections = Vec::new();
        for group in &groups {
            let mut settings = settings.clone();
            settings.stock = match &typed {
                Some(typed) => typed.clone(),
                None => {
                    let origin = self.stock_for(group, &settings)?;
                    check_trims(&settings, &origin.stock)?;
                    let stock = origin.stock.clone();
                    if !origins.contains(&origin) {
                        origins.push(origin);
                    }
                    stock
                }
            };
            sections.push((group, settings));
        }
        plan.groups = plan_sections(&sections).map_err(list_error)?;
        let boards = items.iter().filter(|item| item.board.is_some());
        Ok(PlannedBars {
            boards: boards.map(|item| item.part.length).collect(),
            plan,
            unknown,
            origins,
            sorted,
        })
    }

    /// What of a choice cannot be, with the reason that the command gives.
    pub(crate) fn wrong_in(&self, choice: &CuttingChoice) -> Vec<(&'static str, Message)> {
        let command = choice.command();
        let spec = crate::modules::SPECS.iter().find(|spec| spec.id == command);
        let params = spec.map_or(&[][..], |spec| spec.params);
        let values = choice.values().into_iter().filter_map(|(name, value)| {
            let param = params.iter().find(|param| param.name == name)?;
            Some((param, value?))
        });
        let wrong = values.filter_map(|(param, value)| {
            let mut read = crate::params::check(command, param, &value, &self.lookup());
            if let (Ok(()), Some(text)) = (&read, value.as_str()) {
                read = if choice.boards {
                    crate::boards::board_sizes(text).map(|_| ())
                } else {
                    stock_lengths(text).map(|_| ())
                };
            }
            if let (Ok(()), "kerf", Some(kerf)) = (&read, param.name, value.as_f64()) {
                read = check_kerf(kerf);
            }
            match read.err()? {
                CommandError::BadParameter { message, .. } => Some((param.name, message)),
                _ => None,
            }
        });
        wrong.collect()
    }

    fn notes_on_cutting(&self, choice: &CuttingChoice, planned: &PlannedBars) -> Vec<Message> {
        let (plan, unknown) = (&planned.plan, &planned.unknown);
        let model = &self.history.state().model;
        let of_steel = plan.steel_apart();
        let bars: usize = plan.groups.iter().map(|g| g.plan.bars.len()).sum();
        let bars = bars - of_steel.map_or(0, |(bars, _)| bars);
        let left: usize = plan.groups.iter().map(|g| g.plan.unplaced.len()).sum();
        let waste = plan.waste_percent();
        let mut notes = Vec::new();
        // What is missing goes first, and without bars there is no waste to speak of.
        let unplaced = plan.groups.iter().flat_map(|group| &group.plan.unplaced);
        if let Some(longest) = unplaced.map(|piece| piece.length).reduce(f64::max) {
            notes.push(Message::new(
                format!(
                    "{left} {} no bar, because the stock lengths are too short or used up. The longest is {} mm. Longer or more bars are needed for that.",
                    plural(left, "piece has", "pieces have"),
                    short(longest, Language::English)
                ),
                format!(
                    "{left} {} keine Stange, weil die Lagerlängen zu kurz oder aufgebraucht sind. Das längste ist {} mm lang. Dafür brauchst du längere oder mehr Stangen.",
                    plural(left, "Teil hat", "Teile haben"),
                    short(longest, Language::German)
                ),
            ));
        }
        if plan.groups.is_empty() && unknown.is_empty() {
            notes.push(Message::new(
                "There is no timber to saw here: none fits the choice of view, storey, group or parts, or there are only panels.",
                "Hier gibt es kein Holz zu sägen: Keines passt zur Auswahl von Ansicht, Geschoss, Gruppe oder Teilen, oder es sind nur Platten.",
            ));
        }
        if bars > 0 {
            notes.push(Message::new(
                format!("{bars} {}, {waste:.1} % waste", plural(bars, "bar", "bars")),
                format!(
                    "{bars} {}, {waste:.1} % Verschnitt",
                    plural(bars, "Stange", "Stangen")
                )
                .replace('.', ","),
            ));
        }
        if !planned.boards.is_empty() {
            let count = planned.boards.len();
            let metres = planned.boards.iter().sum::<f64>() / 1000.0;
            notes.push(Message::new(
                format!(
                    "Among the pieces {} {count} {}, {metres:.1} running metres.",
                    plural(count, "is", "are"),
                    plural(count, "board", "boards")
                ),
                format!(
                    "Unter den Zuschnitten {} {count} {}, {} Laufmeter.",
                    plural(count, "ist", "sind"),
                    plural(count, "Brett", "Bretter"),
                    format!("{metres:.1}").replace('.', ",")
                ),
            ));
        }
        notes.extend(self.note_on_left_out(&planned.sorted, false));
        if let Some((steel, waste)) = of_steel.filter(|(steel, _)| *steel > 0) {
            notes.push(Message::new(
                format!(
                    "Besides {steel} {} of steel, {waste:.1} % waste. It does not count with the timber.",
                    plural(steel, "bar", "bars")
                ),
                format!(
                    "{}, {} % Verschnitt. Das zählt nicht beim Holz mit.",
                    match steel {
                        1 => "Dazu 1 Stange aus Stahl".to_owned(),
                        _ => format!("Dazu {steel} Stangen aus Stahl"),
                    },
                    format!("{waste:.1}").replace('.', ",")
                ),
            ));
        }
        if plan.groups.iter().any(|group| !group.plan.optimal) {
            notes.push(Message::new(
                "Not every plan is proven to be the best: it is the best one found.",
                "Nicht jeder Plan ist nachweislich der beste, sondern der beste, den das Programm gefunden hat.",
            ));
        }
        let tight = plan.groups.iter().flat_map(|group| &group.plan.bars);
        let tight = tight.filter(|bar| bar.is_tight).count();
        if tight > 0 {
            notes.push(Message::new(
                format!(
                    "{tight} {} as long as {} or up to {} mm shorter: nothing is left there for trimming both ends. If that is needed, type `trim=10`, and the next length counts.",
                    plural(tight, "piece is", "pieces are"),
                    plural(tight, "its bar", "their bars"),
                    2.0 * USUAL_TRIM
                ),
                format!(
                    "{tight} {} so lang wie {} Stange oder bis zu {} mm kürzer: Zum Besäumen beider Enden bleibt da nichts. Muss das sein, tipp „besäumen=10“ ein, dann gilt die nächste Länge.",
                    plural(tight, "Zuschnitt ist", "Zuschnitte sind"),
                    plural(tight, "seine", "ihre"),
                    2.0 * USUAL_TRIM
                ),
            ));
        }
        notes.extend(note_on_stock(&planned.origins, &self.materials));
        notes.extend(note_on_saw(choice, &self.usual_bars));
        if !unknown.is_empty() {
            let few = unknown.iter().take(MOST_NAMED);
            let mut en: Vec<String> = Vec::new();
            let mut de: Vec<String> = Vec::new();
            for item in few {
                let id = ElementId(item.part.id);
                let name = model.called(id);
                let why = self.why_no_solid(id);
                en.push(format!("{name} ({})", why.en));
                de.push(format!("{name} ({})", why.de));
            }
            if unknown.len() > MOST_NAMED {
                en.push("…".to_owned());
                de.push("…".to_owned());
            }
            notes.push(Message::new(
                format!(
                    "Not in the cutting plan: {}. There is no solid of it, so nobody knows what to saw.",
                    en.join(", ")
                ),
                format!(
                    "Nicht im Zuschnittplan: {}. Davon gibt es keinen Körper, also weiß niemand, was zu sägen ist.",
                    de.join(", ")
                ),
            ));
        }
        notes
    }

    /// Why a part has no solid.
    pub(crate) fn why_no_solid(&self, id: ElementId) -> Message {
        let why = self.with_engine(|engine| {
            let plan = engine.plan().cloned()?;
            let error = engine.failure(&plan.part(id)?.key)?;
            Some(if error.nothing_left {
                Message::new(
                    "its cuts leave nothing of it",
                    "die Schnitte lassen davon nichts übrig",
                )
            } else {
                let mut text = error.text();
                text.en.truncate(text.en.trim_end_matches('.').len());
                text.de.truncate(text.de.trim_end_matches('.').len());
                text
            })
        });
        let of_shape = self.with_engine(|engine| {
            let plan = engine.plan()?;
            let done = engine.evaluated(&plan.part(id)?.key)?;
            Some(if done.is_too_large() {
                Message::new("it has too many faces", "zu viele Flächen")
            } else {
                done.flaw()?;
                Message::new(
                    "no solid can be made from its shape",
                    "aus der Form lässt sich kein Körper bilden",
                )
            })
        });
        why.flatten()
            .or(of_shape.flatten())
            .unwrap_or_else(|| Message::new("it encloses nothing", "es umschließt nichts"))
    }

    pub(crate) fn list_layout(
        &self,
        id: &str,
        with_colour: bool,
    ) -> Result<ListLayout, CommandError> {
        let mut layout = builtin_layouts()
            .into_iter()
            .find(|layout| layout.id == id)
            .ok_or_else(|| bad("layout", "is not known", "Diese Liste gibt es nicht"))?;
        let doc = self.history.state();
        let mut elements = doc.model.elements();
        let has_storeys = elements.any(|(_, element)| !element.attributes.storey.is_empty());
        let group_at = layout
            .columns
            .iter()
            .position(|c| c.field == ColumnField::Group);
        if let Some(at) = group_at.filter(|_| has_storeys) {
            layout
                .columns
                .insert(at, ColumnSpec::new(ColumnField::Storey));
        }
        if with_colour && is_of_parts(&layout) {
            let mut columns = layout.columns.iter();
            let at = columns.position(|column| column.field == ColumnField::Material);
            let at = at.map_or(layout.columns.len(), |at| at + 1);
            let colour = ColumnSpec::new(ColumnField::Colour);
            layout.columns.insert(at, colour);
        }
        if id == PRODUCTION && !doc.building.is_empty() {
            let mut column = ColumnSpec::new(ColumnField::Attribute(STATE_FIELD.to_owned()));
            column.label_en = Some("State".to_owned());
            column.label_de = Some("Bauzustand".to_owned());
            layout.columns.push(column);
        }
        // The own fields get a column each in the lists of parts, as many as there is room for; a summary has none.
        if is_of_parts(&layout) {
            let names = &doc.names;
            for column in names.field_columns() {
                let there = layout.columns.iter().any(|old| old.field == column.field);
                if !there && layout.columns.len() < MOST_COLUMNS {
                    layout.columns.push(column);
                }
            }
        }
        Ok(layout)
    }

    // Survey rows never enter the numbering, cutting, order or sheet inputs.
    fn add_solid_rows(
        &self,
        built: &mut BuiltList,
        mut solids: BTreeSet<ElementId>,
        language: Language,
    ) -> Result<(), CommandError> {
        use crate::recipe::Recipe;
        use frato_command::Cell;
        use frato_lists::{TableColumn, TableRow};
        let doc = self.history.state();
        let mut rows = Vec::new();
        let mut total = 0.0;
        let table = &mut built.table;
        let mut areas = None;
        let mut lines = Vec::new();
        let volumes = self.with_engine(|engine| {
            engine.wait_for_parts();
            engine
                .plan()
                .into_iter()
                .flat_map(|plan| &plan.parts)
                .filter(|p| solids.contains(&p.id))
                .filter_map(|p| {
                    let done = engine.evaluated(&p.key)?;
                    done.is_solid().then_some((p.id, done.volume))
                })
                .collect::<HashMap<_, _>>()
        });
        let measured = |id| {
            volumes
                .as_ref()
                .and_then(|values| values.get(&id))
                .copied()
                .ok_or_else(|| {
                    let name = doc.model.called(id);
                    refused(
                        format!("{name}: the solid volume is not available"),
                        format!("{name}: Massivvolumen nicht verfügbar"),
                    )
                })
        };
        for construction in doc.constructions.iter() {
            let Recipe::Walls(plan) = &construction.recipe else {
                continue;
            };
            for wall in plan.set.walls.iter().filter(|w| w.has_solid()) {
                let name = plan.wall_name(wall.id.0, language);
                let mut ids = Vec::new();
                let mut volume = 0.0;
                let mut area = None;
                let mut materials = BTreeSet::new();
                let solid = |l: &frato_wall::Layer| l.role == frato_wall::LayerRole::Solid;
                let core = wall
                    .bearing()
                    .filter(|_| wall.solid_core())
                    .or_else(|| wall.layers.iter().position(solid));
                let Some(core) = core else { continue };
                for (key, id) in construction.part_keys() {
                    let Some((owner, index)) = plan.layer_of(key) else {
                        continue;
                    };
                    if owner.id != wall.id || !solids.remove(&id) {
                        continue;
                    }
                    let v = measured(id)?;
                    ids.push(id.0);
                    volume += v / 1e9;
                    if let Some(layer) = wall.layers.get(index) {
                        materials.insert(layer.material.as_str());
                        if index == core {
                            *area.get_or_insert(0.0) += v / layer.thickness / 1e6;
                        }
                    }
                }
                if ids.is_empty() {
                    continue;
                }
                let material = materials.into_iter().collect::<Vec<_>>().join(", ");
                lines.push((
                    t("Solid wall", "Massivwand"),
                    name,
                    &wall.storey,
                    material,
                    volume,
                    area,
                    ids,
                ));
            }
        }
        // Dissolving a wall keeps its bodies, not the information about its core.
        for id in solids {
            if let Some(e) = doc.model.element(id) {
                let own = &e.attributes;
                lines.push((
                    t("Solid course", "Massivschicht"),
                    own.group.clone(),
                    &own.storey,
                    own.material.clone(),
                    measured(id)? / 1e9,
                    None,
                    vec![id.0],
                ));
            }
        }
        let area_cell = |area: Option<f64>| {
            area.map_or(Cell::Empty, |value| Cell::Number { value, decimals: 6 })
        };
        let marks = doc.part_marks();
        let state_key = ColumnField::Attribute(STATE_FIELD.to_owned()).key();
        for (title, name, storey, material, volume, area, ids) in lines {
            let mut cells: Vec<_> = table
                .columns
                .iter()
                .map(|column| match column.key.as_str() {
                    key if key == state_key => {
                        let label = match ids.first().and_then(|id| marks.get(&ElementId(*id))) {
                            Some(Mark::Existing) => t("Existing", "Bestand"),
                            Some(Mark::Demolished) => t("Demolished", "Abbruch"),
                            None => t("New", "Neubau"),
                        };
                        Cell::Text(label.get(language).to_owned())
                    }
                    "name" => Cell::Text(title.get(language).to_owned()),
                    "group" => Cell::Text(name.clone()),
                    "storey" => Cell::Text(storey.clone()),
                    "material" => Cell::Text(material.clone()),
                    "volume" | "volume_each" => Cell::Number {
                        value: volume,
                        decimals: 6,
                    },
                    _ => Cell::Empty,
                })
                .collect();
            cells.push(area_cell(area));
            built.quantities.push(ids.len());
            rows.push(TableRow {
                kind: RowKind::Data,
                cells,
                elements: ids,
            });
            total += volume;
            if let Some(area) = area {
                *areas.get_or_insert(0.0) += area;
            }
        }
        if !rows.is_empty() {
            for row in &mut table.rows {
                row.cells.push(Cell::Empty);
            }
            if !table.totals.is_empty() {
                for (column, cell) in table.columns.iter().zip(&mut table.totals) {
                    if column.key == "volume" {
                        let old = match cell {
                            Cell::Number { value, .. } => *value,
                            _ => 0.0,
                        };
                        *cell = Cell::Number {
                            value: old + total,
                            decimals: 6,
                        };
                    }
                }
                table.totals.push(area_cell(areas));
            }
            table.columns.push(TableColumn {
                key: "solid_area".to_owned(),
                label: Message::new("Net core area", "Nettofläche Kern"),
                unit: "m²".to_owned(),
                align: Align::Right,
                sums: true,
                width: None,
            });
            table.rows.extend(rows);
        }
        Ok(())
    }

    fn built_list(
        &self,
        layout: &ListLayout,
        group: Option<&str>,
        only: Option<&BTreeSet<ElementId>>,
        language: Language,
        summary: bool,
        check: &mut ListCheck,
    ) -> Result<(BuiltList, Numbering), CommandError> {
        let (mut items, numbering) = self.list_items(only, language)?;
        let filter = Filter {
            groups: groups(group),
            ..Filter::default()
        };
        let doc = self.history.state();
        let mut left = Vec::new();
        let mut solids = BTreeSet::new();
        if summary {
            for (id, e) in doc.model.elements() {
                if e.is_solid
                    && only.is_none_or(|ids| ids.contains(&id))
                    && filter.takes_group(&e.attributes.group)
                {
                    solids.insert(id);
                }
            }
        }
        let list = if layout.base.is_empty() {
            &layout.id
        } else {
            &layout.base
        };
        let purchase = matches!(list.as_str(), ORDER | "material");
        let mut extra = ListCheck::new(Among::All);
        if purchase || check.selected {
            let (outside, old) = ListCheck::non_stock(
                doc,
                only,
                &filter,
                check.selected,
                purchase.then_some(&layout.filter),
            );
            extra = outside;
            // These are also outside the production rows; for_building removes them before output.
            solids.extend(old);
            extra.left.retain(|id, _| !solids.contains(id));
        }
        let asked = if let Some(ids) = only.filter(|_| check.selected) {
            let outside = check
                .outside
                .get_or_insert_with(|| self.selection.iter().copied().collect());
            for id in ids {
                outside.remove(id);
            }
            left.extend(extra.left.iter().map(|(&id, &why)| (id, why)));
            Coverage::new(ids.iter().copied(), [])
        } else {
            Coverage::new(
                items.iter().map(|item| ElementId(item.part.id)),
                solids.iter().copied(),
            )
        };
        let mut names = doc.names.resolver();
        items.retain(|item| {
            let why = if !filter.takes(item) {
                Omitted::Group
            } else if !names.settings(&item.part.name).in_list(list) {
                Omitted::Name
            } else {
                return true;
            };
            left.push((ElementId(item.part.id), why));
            false
        });
        let omitted = if doc.building.is_empty() && check.state.is_none() {
            None
        } else {
            items.retain(|item| {
                if layout.filter.takes(item) {
                    return true;
                }
                left.push((ElementId(item.part.id), Omitted::Layout));
                false
            });
            self.for_building(
                &mut items,
                list,
                language,
                &mut left,
                &mut solids,
                check.state,
            )
        };
        if layout.shows(&ColumnField::Surface) {
            self.measure_surfaces(&mut items);
        }
        let context = ListContext {
            numbering: Some(&numbering),
            materials: &self.materials,
            oversize: &self.oversize_rules(),
            missing_volume: MissingVolume::Gross,
            numbers: &self.history.state().names.number_fields(),
            language,
        };
        let mut built = build_list(&items, layout, &context).map_err(list_error)?;
        built.table.notes.extend(omitted);
        if purchase {
            extra
                .left
                .retain(|_, why| !matches!(why, Omitted::Group | Omitted::Layout));
            if list == "material" {
                let ids: BTreeSet<_> = extra
                    .left
                    .iter()
                    .filter_map(|(&id, &why)| (why == Omitted::Infill).then_some(id))
                    .collect();
                if !ids.is_empty() {
                    let parts = self
                        .inputs(doc, true, PRODUCTION, true)?
                        .into_iter()
                        .filter(|p| {
                            let id = ElementId(p.id);
                            ids.contains(&id)
                        })
                        .collect::<Vec<_>>();
                    if parts.len() == ids.len()
                        && let Some(amounts) = frato_lists::infill_amounts(parts.into_iter())
                    {
                        extra.left.retain(|id, _| !ids.contains(id));
                        for (name, (area, volume)) in amounts {
                            let say = |label: &str, lang| {
                                let area = frato_command::number(area, 3, lang);
                                let volume = frato_command::number(volume, 6, lang);
                                format!("{label} {name}: {area} m², {volume} m³.")
                            };
                            built.table.notes.push(Message::new(
                                say("Infill outside the total:", Language::English),
                                say("Ausfachung außerhalb der Summe:", Language::German),
                            ));
                        }
                    }
                }
            }
            extra.selected = check.selected;
            let report = extra.report(doc);
            check.details.extend(report.details);
            built.table.notes.extend(report.notes);
        }
        if !solids.is_empty() {
            self.add_solid_rows(&mut built, solids, language)?;
        }
        let filtered = built
            .filtered
            .iter()
            .map(|&id| (ElementId(id), Omitted::Layout));
        let left = left.into_iter().chain(filtered);
        // Each session item is one piece. Subtotals repeat IDs and have no shares of their own.
        let rows = built
            .table
            .rows
            .iter()
            .filter(|row| row.kind == RowKind::Data);
        let placed = rows.enumerate().flat_map(|(place, row)| {
            row.elements
                .iter()
                .enumerate()
                .map(move |(share, &id)| (ElementId(id), place, share))
        });
        for (id, decision) in asked.finish(&built.quantities, placed, left)? {
            if let Decision::Left(why) = decision
                && if why == Omitted::State {
                    // A completely filtered table is skipped in a batch.
                    built.table.rows.is_empty() && check.batch && !purchase
                } else {
                    check.selected
                        && (!purchase
                            || matches!(why, Omitted::Group | Omitted::Name | Omitted::Layout))
                }
            {
                check.left.insert(id, why);
            }
        }
        Ok((built, numbering))
    }

    /// The area of every finished part, all its faces together, from the solid. Measured only for a list that shows
    /// it: the kernel takes a while.
    fn measure_surfaces(&self, items: &mut [ListItem]) {
        let found = self.with_engine(|engine| {
            engine.wait_for_parts();
            let plan = engine.plan().cloned();
            let parts = plan.iter().flat_map(|plan| plan.parts.iter());
            let areas = parts.filter_map(|part| Some((part.id.0, engine.area(&part.key)?)));
            areas.collect::<HashMap<u64, f64>>()
        });
        let found = found.unwrap_or_default();
        for item in items {
            item.surface = found.get(&item.part.id).copied();
        }
    }

    /// What there is to say about a list, in a file as in the window.
    fn notes_on_list(
        &self,
        layout: &ListLayout,
        built: &BuiltList,
        numbering: &Numbering,
    ) -> Vec<Message> {
        let mut notes = Vec::new();
        let mut columns = layout.columns.iter();
        if columns.any(|column| column.field == ColumnField::Number) {
            notes = self.notes_on_numbers(&built.table, numbering);
        }
        if layout.group_by.first() == Some(&ColumnField::ElementNumber)
            && !built.table.rows.is_empty()
            && self.elements_of_parts().is_empty()
        {
            notes.push(Message::new(
                "No part belongs to an element. Walls, floors and roofs of this program are elements.",
                "Kein Teil gehört zu einem Element. Elemente sind Wände, Decken und Dächer, die mit den Befehlen dafür gezeichnet sind.",
            ));
        }
        if layout.group_by.contains(&ColumnField::Assembly)
            && !built.table.rows.is_empty()
            && self.assemblies_of_parts().is_empty()
        {
            notes.push(Message::new(
                "No part is in an assembly with a name or a number.",
                "Kein Teil gehört zu einer Baugruppe mit Namen oder Nummer.",
            ));
        }
        if !built.missing_volume.is_empty() {
            let missing = &built.missing_volume;
            let model = &self.history.state().model;
            let few = missing.iter().take(MOST_NAMED);
            let mut names: Vec<String> = few.map(|id| model.called(ElementId(*id))).collect();
            if missing.len() > MOST_NAMED {
                names.push("…".to_owned());
            }
            let names = names.join(", ");
            notes.push(Message::new(
                format!(
                    "No solid could be made of {names}. Length, volume and weight there are those of the raw timber. The check of the model (clash) says why."
                ),
                format!(
                    "Von {names} gibt es keinen Körper. Länge, Volumen und Gewicht sind dort die des Rohlings. Warum, sagt die Prüfung (kollision)."
                ),
            ));
        }
        let listed = built.table.rows.iter().flat_map(|row| &row.elements);
        let listed = listed.filter(|id| !built.missing_volume.contains(id));
        let lacking = self.without_solid(&listed.map(|id| ElementId(*id)).collect());
        if !lacking.is_empty() {
            let model = &self.history.state().model;
            let few = lacking.iter().take(MOST_NAMED);
            let mut names: Vec<String> = few.map(|id| model.called(*id)).collect();
            if lacking.len() > MOST_NAMED {
                names.push("…".to_owned());
            }
            let names = names.join(", ");
            notes.push(Message::new(
                format!("No solid could be made of {names}. Volume and weight there are what the surface encloses."),
                format!("Von {names} gibt es keinen Körper. Volumen und Gewicht sind dort das, was die Oberfläche umschließt."),
            ));
        }
        notes.extend(built.table.notes.iter().cloned());
        if let Some(note) = without_weight(&built.unweighed).filter(|_| shows_weight(layout))
            && !notes.contains(&note)
        {
            notes.push(note);
        }
        notes
    }

    /// What there is to say about the numbers in a list that shows them.
    fn notes_on_numbers(&self, table: &ListTable, numbering: &Numbering) -> Vec<Message> {
        let rows = table.rows.iter().flat_map(|row| &row.elements);
        let listed: BTreeSet<u64> = rows.copied().collect();
        let mut notes = Vec::new();
        notes.extend(self.mixed_numbers(numbering, |id| listed.contains(&id)));
        let (known, open): (Vec<_>, Vec<_>) =
            (numbering.classes.iter()).partition(|class| self.is_numbered(&class.elements));
        let open = open.iter().flat_map(|class| &class.elements);
        let open = open.filter(|id| listed.contains(id)).count();
        // A drawing without any numbers is a list to look at. Beside real numbers they look like real ones.
        if open > 0 && !known.is_empty() {
            notes.push(Message::new(
                format!(
                    "{open} {} no number yet and {} the next free ones in the list only. Number them first (number).",
                    plural(open, "part has", "parts have"),
                    plural(open, "shows", "show")
                ),
                format!(
                    "{open} {} noch keine Nummer, die nächste freie steht nur in der Liste. Erst nummerieren (nummern).",
                    plural(open, "Teil hat", "Teile haben")
                ),
            ));
        }
        notes
    }

    /// The list `list.export` would write, for the window.
    pub(crate) fn list_view(
        &self,
        id: &str,
        only: PartFilter<'_>,
    ) -> Result<ListView, CommandError> {
        check_scope(id, only.group, only.storey)?;
        // The rooms look for their storey themselves: an attic without walls has no parts.
        let named = only.storey.filter(|_| id != ROOM_LIST);
        let storey = self.parts_meant(only.among, named, only.view)?;
        let (table, notes, own_decimals) = if id == ELEMENT_LIST {
            let language = self.csv.language;
            let (table, _, notes) = self.element_table(storey.as_ref(), only.group, language)?;
            (table, notes, Vec::new())
        } else if id == SCREW_LIST {
            let (table, _, notes) =
                self.element_screw_table(storey.as_ref(), only.group, self.csv.language)?;
            (table, notes, Vec::new())
        } else if id == ROOM_LIST {
            let (table, _, notes) = self.room_table(only.storey, self.csv.language)?;
            (table, notes, Vec::new())
        } else if id == DRAWING_LIST {
            let (table, _, notes) =
                self.drawing_table(storey.as_ref(), only.group, self.csv.language)?;
            (table, notes, Vec::new())
        } else if id == LOAD_LIST {
            let (mut table, _, mut notes) = self.load_table(self.csv.language)?;
            if !table.rows.is_empty() {
                // The remarks of a load are in its sum already; again above the rows, they would hide them.
                notes = std::mem::take(&mut table.notes);
            }
            (table, notes, Vec::new())
        } else if id == INSULATION_LIST {
            let choice = InsulationChoice {
                by: if only.by_element {
                    InsulationBy::Element
                } else {
                    InsulationBy::Material
                },
                ..InsulationChoice::default()
            };
            return self.insulation_view(&choice, only);
        } else {
            let mut notes = Vec::new();
            let mut layout = match id
                .strip_prefix(OWN)
                .map(|name| (name, self.own_layout(name)))
            {
                Some((_, Some(own))) => self.with_titles(own.clone()),
                Some((name, None)) => {
                    notes.push(not_here(name, PRODUCTION));
                    self.list_layout(PRODUCTION, false)?
                }
                None => self.list_layout(id, false)?,
            };
            if only.by_assembly {
                by_assembly(&mut layout);
            }
            if only.by_element {
                by_element(&mut layout);
            }
            let mut check = ListCheck::new(only.among);
            let (built, numbering) = self.built_list(
                &layout,
                only.group,
                storey.as_ref(),
                self.csv.language,
                id == PRODUCTION,
                &mut check,
            )?;
            let report = check.report(self.history.state());
            notes.extend(report.notes);
            notes.extend(report.details);
            notes.extend(self.notes_on_list(&layout, &built, &numbering));
            // By their keys: a column of prices that would be empty is not in the table.
            let keys = column_keys(&layout.columns).into_iter();
            let chosen = keys.zip(&layout.columns);
            let chosen = chosen.filter(|(_, column)| column.decimals.is_some());
            (built.table, notes, chosen.map(|(key, _)| key).collect())
        };
        let mut view = shown(table, notes, self.csv.language);
        for column in &mut view.columns {
            column.has_own_decimals = own_decimals.contains(&column.key);
        }
        if let Some(at) = view
            .columns
            .iter()
            .position(|column| column.key == "number")
        {
            let mut is_any_known = false;
            for row in view.rows.iter_mut().filter(|row| !row.is_subtotal) {
                let has_number =
                    !matches!(row.cells.get(at), None | Some(frato_command::Cell::Empty));
                let is_known = self.is_numbered(&row.elements);
                is_any_known |= is_known;
                row.is_number_proposed = has_number && !is_known;
            }
            let is_proposed = view.rows.iter().any(|row| row.is_number_proposed);
            // Beside real numbers there is a note already, in the file too.
            if is_proposed && !is_any_known {
                view.notes.push(Message::new(
                    "The parts have no numbers yet. Those in brackets are proposed; “number” gives them to the parts.",
                    "Die Teile haben noch keine Nummern. Die in Klammern sind ein Vorschlag, „nummern“ vergibt sie.",
                ));
            }
        }
        Ok(view)
    }

    /// The production parts, all or `only` some, with their numbers and what else a list shows.
    pub(crate) fn list_items(
        &self,
        only: Option<&BTreeSet<ElementId>>,
        language: Language,
    ) -> Result<(Vec<ListItem>, Numbering), CommandError> {
        let inputs = self.part_inputs(true, PRODUCTION)?;
        let numbering = self.numbering_now(&inputs)?;
        let finished = self.finished_lengths();
        let doc = self.history.state();
        let model = &doc.model;
        let mut names = doc.names.resolver();
        let in_element = self.elements_of_parts();
        let mut in_assembly = self.assemblies_of_parts();
        let is_meant = |id: u64| only.is_none_or(|only| only.contains(&ElementId(id)));
        let inputs = inputs.into_iter().filter(|part| is_meant(part.id));
        // The name if it is a usual one.
        let in_words = |rgb| match colour::name_of(rgb) {
            Some(name) => name.get(language).to_owned(),
            None => colour::to_hex(rgb),
        };
        let items = inputs.map(|mut part| {
            // Numbers compare the parts as they are drawn and cut; what is read and sawn is the finished one.
            if let Some(length) = finished.get(&ElementId(part.id)) {
                part.length = *length;
            }
            let id = ElementId(part.id);
            let element = model.element(id);
            let own = element.map(|element| &element.attributes);
            let values = element.map(|element| doc.own_values(id, element));
            ListItem {
                profile_area: element.and_then(|e| e.profile()).map(|p| p.area()),
                attributes: values.unwrap_or_default(),
                storey: own.map(|own| own.storey.clone()).unwrap_or_default(),
                element: in_element.get(&ElementId(part.id)).cloned(),
                assembly: (in_assembly.remove(&ElementId(part.id))).unwrap_or_default(),
                // That of its material says nothing that the material does not say.
                colour: own
                    .and_then(|own| names.colour_of(own))
                    .map(in_words)
                    .unwrap_or_default(),
                ..ListItem::new(part)
            }
        });
        let mut items: Vec<ListItem> = items.collect();
        self.mark_boards(&mut items)?;
        Ok((items, numbering))
    }

    /// The assembly of each part that is in one, by its number and name: the innermost that has either. Parts that are
    /// only joined are in none.
    fn assemblies_of_parts(&self) -> HashMap<ElementId, String> {
        let assemblies = &self.history.state().assemblies;
        let (owner, parent) = assemblies.owners();
        let called = |id: &ElementId| {
            let mut around = assemblies.ancestors(*id, &owner, &parent).into_iter();
            around.find_map(|up| {
                let assembly = assemblies.get(up)?;
                let number = assembly.label();
                let text = [number.as_deref().unwrap_or_default(), assembly.name.trim()].join(" ");
                let text = text.trim();
                (!text.is_empty()).then(|| text.to_owned())
            })
        };
        let parts = owner.keys();
        parts.filter_map(|id| Some((*id, called(id)?))).collect()
    }

    /// Omit only parts the caller would otherwise have listed; counts refer to the current scope.
    fn for_building(
        &self,
        items: &mut Vec<ListItem>,
        list: &str,
        language: Language,
        left: &mut Vec<(ElementId, Omitted)>,
        solids: &mut BTreeSet<ElementId>,
        state: Option<&str>,
    ) -> Option<Message> {
        let doc = self.history.state();
        if doc.building.is_empty() && state.is_none() {
            return None;
        }
        let marks = doc.part_marks();
        let policy = state.unwrap_or(match list {
            ORDER | "material" | "sheets" | "cutting" => list,
            _ => "all",
        });
        let (omitted, note) = doc.output(
            policy,
            items
                .iter()
                .map(|i| ElementId(i.part.id))
                .chain(solids.iter().copied()),
        );
        left.extend(omitted.iter().map(|id| (*id, Omitted::State)));
        let keep = |id| !omitted.contains(&id);
        solids.retain(|&id| keep(id));
        items.retain_mut(|item| {
            let id = ElementId(item.part.id);
            if !keep(id) {
                return false;
            }
            if list == PRODUCTION && !doc.building.is_empty() {
                let label = state_label(marks.get(&id).copied());
                item.attributes
                    .insert(STATE_FIELD.to_owned(), label.get(language).to_owned());
            }
            true
        });
        note
    }

    /// Leaves out the parts whose name keeps them out of this list.
    fn keep_in_list(&self, items: &mut Vec<ListItem>, list: &str) {
        let mut names = self.history.state().names.resolver();
        items.retain(|item| names.settings(&item.part.name).in_list(list));
    }

    pub(crate) fn list_language(&self, args: &Args) -> Language {
        args.language().unwrap_or(self.csv.language)
    }

    /// As the name ends: .xlsx, .pdf or .csv. `check_ending` has refused every other name.
    pub(crate) fn write_list(
        &self,
        path: &Path,
        table: &ListTable,
        args: &Args,
    ) -> Result<(), CommandError> {
        let language = self.list_language(args);
        // What a list says of itself stands below the project.
        let head = self.history.state().project.list_head().into_iter();
        let table = &ListTable {
            head: head.chain(table.head.iter().cloned()).collect(),
            ..table.clone()
        };
        if is_pdf(path) {
            let pages = self.list_pages(std::iter::once(table), language)?;
            return write_file(path, &pages);
        }
        let bytes = if is_excel(path) {
            to_xlsx(table, language)
        } else {
            list_to_csv(table, &self.csv_in(language))
        };
        write_file(path, &bytes.map_err(list_error)?)
    }

    /// How a CSV file in this language is written.
    pub(crate) fn csv_in(&self, language: Language) -> CsvSettings {
        match language {
            _ if language == self.csv.language => self.csv,
            Language::German => CsvSettings::german(),
            Language::English => CsvSettings::international(),
        }
    }

    /// The length of every finished timber, from the first to the last point of its solid along its axis.
    /// Panels, and what has no solid, are not in it. Waits for the solids.
    pub(crate) fn finished_lengths(&self) -> HashMap<ElementId, f64> {
        self.of_finished(Engine::finished_length)
    }

    /// From where to where each of them goes along its axis, in the frame of the element.
    pub(crate) fn finished_spans(&self) -> HashMap<ElementId, (f64, f64)> {
        self.of_finished(Engine::span)
    }

    fn of_finished<T>(
        &self,
        measure: impl Fn(&Engine, &PlannedPart) -> Option<T>,
    ) -> HashMap<ElementId, T> {
        let measured = self.with_engine(|engine| {
            engine.wait_for_parts();
            let plan = engine.plan().cloned();
            let parts = plan.iter().flat_map(|plan| plan.parts.iter());
            parts
                .filter_map(|planned| Some((planned.id, measure(engine, planned)?)))
                .collect()
        });
        measured.unwrap_or_default()
    }

    /// The parts that appear in lists, one per production element. With `volumes`, waits for the
    /// solids and gives exact volumes; without, only for the parts themselves. Those to order have the
    /// length of the finished part, all others that of the raw one.
    pub(crate) fn part_inputs(
        &self,
        volumes: bool,
        purpose: &str,
    ) -> Result<Vec<PartInput>, CommandError> {
        self.inputs(self.history.state(), volumes, purpose, false)
    }

    /// The parts of the lists as they were in another state of the drawing, whose solids are still there.
    pub(crate) fn inputs_of(
        &self,
        doc: &Doc,
        purpose: &str,
    ) -> Result<Vec<PartInput>, CommandError> {
        self.inputs(doc, true, purpose, false)
    }

    /// The same for the production list with the parts that are in no list.
    pub(crate) fn inputs_with_aids(&self) -> Result<Vec<PartInput>, CommandError> {
        self.inputs(self.history.state(), false, PRODUCTION, true)
    }

    fn inputs(
        &self,
        doc: &Doc,
        volumes: bool,
        purpose: &str,
        with_aids: bool,
    ) -> Result<Vec<PartInput>, CommandError> {
        let (plan, measured) = self
            .with_engine(|engine| {
                if volumes {
                    engine.wait_for_parts();
                } else {
                    engine.wait_for_plan();
                }
                let plan = engine.plan().cloned();
                let measured: HashMap<ElementId, f64> = plan
                    .iter()
                    .flat_map(|plan| plan.parts.iter())
                    .filter_map(|planned| {
                        engine
                            .evaluated(&planned.key)
                            .and_then(|done| done.known_volume())
                            .map(|volume| (planned.id, volume))
                    })
                    .collect();
                (plan, measured)
            })
            .ok_or_else(|| {
                CommandError::Refused(Message::new(
                    "The geometry is busy; try again.",
                    "Die Geometrie ist beschäftigt; bitte noch einmal versuchen.",
                ))
            })?;
        let Some(plan) = plan else {
            return Ok(Vec::new());
        };
        let finished = if purpose == ORDER {
            self.finished_lengths()
        } else {
            HashMap::new()
        };
        let order_rules = (purpose == ORDER).then(|| doc.names.oversize_rules());
        let mut inputs = Vec::new();
        for planned in &plan.parts {
            let Some(element) = doc.model.element(planned.id) else {
                continue;
            };
            // The name may make a part auxiliary, or a production part of an auxiliary one.
            if element.is_solid || !with_aids && doc.role(element) == Role::Auxiliary {
                continue;
            }
            let part = &planned.part;
            let section = match &part.kind {
                Kind::Beam { section, .. } | Kind::Body(Body { section, .. }) => match *section {
                    Section::Rect { width, height } => ListSection::Rect { width, height },
                    Section::Round { diameter } => ListSection::Round { diameter },
                },
                Kind::Panel { outline, thickness } => {
                    let (low, high) = outline
                        .outer()
                        .iter()
                        .fold((f64::MAX, f64::MIN), |(l, h), c| (l.min(c.y), h.max(c.y)));
                    ListSection::Panel {
                        thickness: *thickness,
                        width: high - low,
                    }
                }
            };
            let a = &element.attributes;
            let finished = finished.get(&planned.id).copied();
            let length = finished.unwrap_or_else(|| part.gross_length());
            let mut input = PartInput {
                id: planned.id.0,
                name: a.name.clone(),
                group: a.group.clone(),
                subgroup: a.subgroup.clone(),
                material: a.material.clone(),
                comment: a.comment.clone(),
                section,
                profile: element.profile().map(|p| p.to_string()).unwrap_or_default(),
                length,
                blank: part.blank.clone(),
                cuts: Vec::new(),
                net_volume: if volumes && purpose != ORDER {
                    measured.get(&planned.id).copied()
                } else {
                    None
                },
                part_number: doc.number(purpose, planned.id),
            };
            if let Some(rules) = &order_rules {
                // Apply the rule to the drawn sides before turning the stock on its side.
                // Both the comparison and its plain block must describe the bought size.
                let size = rules.order_size(&input);
                input.length = size.length;
                let (width, height) = match &mut input.section {
                    ListSection::Rect { width, height } => {
                        let w = size.width.unwrap_or(*width);
                        let h = size.height.unwrap_or(*height);
                        *width = w.min(h);
                        *height = w.max(h);
                        (*width, *height)
                    }
                    ListSection::Round { diameter } => {
                        *diameter = size.width.unwrap_or(*diameter);
                        (*diameter, *diameter)
                    }
                    ListSection::Panel { thickness, width } => {
                        *width = size.width.unwrap_or(*width);
                        *thickness = size.height.unwrap_or(*thickness);
                        (*width, *thickness)
                    }
                };
                let Ok(block) = Shape::block(Frame::WORLD, DVec3::new(size.length, width, height))
                else {
                    continue;
                };
                input.blank = block;
            } else {
                input.cuts = part.cuts.iter().map(|c| c.cut.clone()).collect();
            }
            inputs.push(input);
        }
        Ok(inputs)
    }
}

/// Where the stock lengths of a cutting plan are from, the strongest first.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum StockFrom {
    OwnRow,
    Settings,
    Shipped,
    /// Shipped by an earlier version, and still in a row that somebody made.
    Former,
    Usual,
}

/// The plan for bars and what there is to say about it.
struct PlannedBars {
    plan: CuttingPlan,
    /// The timbers that are not in it because they have no solid.
    unknown: Vec<ListItem>,
    /// Where the lengths of each material are from, if they were not typed.
    origins: Vec<StockOrigin>,
    /// The length of each board by the metre in it.
    boards: Vec<f64>,
    /// All parts that were asked for, by the plan that has them.
    sorted: Sorted,
}

/// A material, its lengths and where they are from.
#[derive(Debug, Clone, PartialEq)]
struct StockOrigin {
    material: String,
    /// The lengths are those of boards only.
    of_boards: bool,
    stock: Vec<StockLength>,
    from: StockFrom,
}

/// Where the lengths are from, materials with the same ones together.
fn note_on_stock(origins: &[StockOrigin], known: &Materials) -> Option<Message> {
    let mut groups: Vec<(Vec<&str>, &StockOrigin)> = Vec::new();
    for origin in origins {
        let alike = |own: &StockOrigin| {
            (own.of_boards, &own.stock, own.from) == (origin.of_boards, &origin.stock, origin.from)
        };
        match groups.iter_mut().find(|(_, own)| alike(own)) {
            Some((materials, _)) => materials.push(&origin.material),
            None => groups.push((vec![&origin.material], origin)),
        }
    }
    let said = |language: Language| {
        let groups = groups.iter().map(|(materials, origin)| {
            let StockOrigin { stock, from, .. } = origin;
            let mut names: Vec<String> = Vec::new();
            for name in materials {
                let none = Text::new("no material", "ohne Material").get(language);
                let word = if name.is_empty() {
                    none.to_owned()
                } else {
                    shorten(&known.word(name, language == Language::German))
                };
                // `Fichte` and `Spruce` are one word to the reader.
                if !names.contains(&word) {
                    names.push(word);
                }
            }
            if names.len() > MOST_NAMED {
                names.truncate(MOST_NAMED);
                names.push("…".to_owned());
            }
            let few = stock
                .iter()
                .take(MOST_NAMED)
                .map(|bar| match bar.available {
                    Some(count) => format!("{count}x{}", bar.length),
                    None => bar.length.to_string(),
                });
            let mut lengths: Vec<String> = few.collect();
            if stock.len() > MOST_NAMED {
                lengths.push("…".to_owned());
            }
            let from = match from {
                StockFrom::OwnRow => Text::new("material row of your own", "eigene Materialzeile"),
                StockFrom::Settings => Text::new("settings", "Einstellungen"),
                StockFrom::Shipped => Text::new("shipped", "mitgeliefert"),
                StockFrom::Former => Text::new(
                    "shipped earlier, still in your material row",
                    "früher mitgeliefert, noch in deiner Materialzeile",
                ),
                StockFrom::Usual => Text::new("usual length", "übliche Länge"),
            };
            let (names, lengths) = (names.join(", "), lengths.join(" "));
            let boards = if origin.of_boards {
                Text::new("boards of ", "Bretter aus ").get(language)
            } else {
                ""
            };
            format!("{boards}{names} {lengths} ({})", from.get(language))
        });
        groups.collect::<Vec<_>>().join("; ")
    };
    (!groups.is_empty()).then(|| {
        Message::new(
            format!("Stock lengths: {}", said(Language::English)),
            format!("Lagerlängen: {}", said(Language::German)),
        )
    })
}

/// The saw cut and the trims that were not typed but are from the settings.
pub(crate) fn note_on_saw(typed: &CuttingChoice, usual: &CuttingChoice) -> Option<Message> {
    let kerf = usual.kerf.filter(|_| typed.kerf.is_none());
    let start = usual.trim.filter(|_| typed.trim.is_none());
    let is_end_open = typed.trim_end.is_none() && typed.trim.is_none();
    let end = usual.trim_end.filter(|_| is_end_open);
    let at_start = if is_end_open && end.is_none() {
        Text::new("trim at both ends", "Besäumen vorn und hinten")
    } else {
        Text::new("trim at the start", "Besäumen vorn")
    };
    let said = [
        (Text::new("saw kerf", "Sägeschnitt"), kerf),
        (at_start, start),
        (Text::new("trim at the end", "Besäumen hinten"), end),
    ];
    let say = |language: Language| {
        let said = said.iter().filter_map(|(name, value)| {
            let value = short((*value)?, language);
            Some(format!("{} {value} mm", name.get(language)))
        });
        said.collect::<Vec<_>>().join(", ")
    };
    let [en, de] = [Language::English, Language::German].map(say);
    (!en.is_empty()).then(|| {
        Message::new(
            format!("Taken for the saw: {en} (settings)"),
            format!("Für die Säge gilt: {de} (Einstellungen)"),
        )
    })
}

/// A number that somebody typed, not the one that counts without.
pub(crate) fn typed(args: &Args, name: &str) -> Option<f64> {
    args.number(name).filter(|_| args.given(name))
}

/// A table for the window.
pub(crate) fn shown(table: ListTable, notes: Vec<Message>, language: Language) -> ListView {
    let table = table.for_reading(language, 1);
    let columns = table.columns.into_iter().map(|column| ListColumn {
        key: column.key,
        label: column.label,
        unit: column.unit,
        numeric: column.align == Align::Right,
        has_own_decimals: false,
    });
    let rows = table.rows.into_iter().map(|row| ListRow {
        is_subtotal: row.kind != RowKind::Data,
        cells: row.cells,
        elements: row.elements,
        is_number_proposed: false,
    });
    ListView {
        columns: columns.collect(),
        rows: rows.collect(),
        totals: table.totals,
        notes,
    }
}

/// A list of one's own that this machine does not have.
fn not_here(name: &str, instead: &str) -> Message {
    let name = shorten(name);
    let list = LAYOUTS.iter().find(|list| list.key == instead);
    let list = list.map_or(Text::new("", ""), |list| list.label);
    Message::new(
        format!(
            "There is no list {name} of your own on this machine. This is the delivered one: {}.",
            list.en
        ),
        format!(
            "Eine eigene Liste „{name}“ gibt es auf diesem Rechner nicht. Das ist die mitgelieferte {}.",
            list.de
        ),
    )
}

/// The lists by the names `list.export` knows them by.
pub(crate) fn kinds() -> Vec<ListKind> {
    let kind = |layout: ListLayout| ListKind {
        id: layout.id,
        title: Message::new(layout.name_en, layout.name_de),
    };
    let is_other = |layout: &&Choice| {
        [ELEMENT_LIST, ROOM_LIST, LOAD_LIST, DRAWING_LIST, SCREW_LIST].contains(&layout.key)
    };
    let others = LAYOUTS.iter().filter(is_other).map(|layout| ListKind {
        id: layout.key.to_owned(),
        title: Message::from(layout.label),
    });
    builtin_layouts()
        .into_iter()
        .map(kind)
        .chain(others)
        .collect()
}

pub(crate) fn groups(pattern: Option<&str>) -> Vec<String> {
    let group = pattern.map(str::trim).filter(|group| !group.is_empty());
    group.into_iter().map(str::to_owned).collect()
}

/// `6000 13000` or, with the number in stock, `5x8000`.
pub(crate) fn stock_lengths(text: &str) -> Result<Vec<StockLength>, CommandError> {
    let wrong = |word: &str| {
        let word = shorten(word);
        bad(
            "stock",
            format!("{word:?} is not a length in mm like 6000 or 5x8000"),
            format!("„{word}“ ist keine Länge in mm wie 6000 oder 5x8000"),
        )
    };
    let mut stock = Vec::new();
    // As the notes write it, with spaces around the sign.
    let sides: Vec<&str> = text.split(['x', 'X', '×']).map(str::trim).collect();
    for word in sides.join("x").split_whitespace() {
        let (available, length) = match word.split_once('x') {
            Some((count, length)) => (Some(count.parse().map_err(|_| wrong(word))?), length),
            None => (None, word),
        };
        let length: f64 = length.parse().map_err(|_| wrong(word))?;
        if !(length > 0.0 && length <= MAX_DIMENSION) {
            return Err(wrong(word));
        }
        stock.push(StockLength { length, available });
        if stock.len() > MOST_STOCK {
            return Err(bad(
                "stock",
                format!("takes at most {MOST_STOCK} lengths"),
                format!("Höchstens {MOST_STOCK} Längen sind möglich"),
            ));
        }
    }
    if stock.is_empty() {
        return Err(wrong(""));
    }
    Ok(stock)
}

/// Refuses a saw kerf that no saw has, for bars and boards alike.
pub(crate) fn check_kerf(kerf: f64) -> Result<(), CommandError> {
    if kerf <= WIDEST_KERF {
        return Ok(());
    }
    // As it was given: 30.01 rounded would be what is allowed.
    let en = kerf.to_string();
    let de = en.replace('.', ",");
    Err(bad(
        "kerf",
        format!(
            "{en} mm is wider than any saw cuts. Usual are {USUAL_KERF} mm, and at most {WIDEST_KERF} mm are taken"
        ),
        format!(
            "{de} mm sägt keine Säge weg. Üblich sind {USUAL_KERF} mm, mehr als {WIDEST_KERF} mm gehen nicht"
        ),
    ))
}

/// Refuses trims that leave nothing of the longest bar.
fn check_trims(settings: &CuttingSettings, stock: &[StockLength]) -> Result<(), CommandError> {
    let trims = settings.trim_start + settings.trim_end;
    let longest = stock.iter().map(|bar| bar.length).reduce(f64::max);
    let Some(longest) = longest.filter(|longest| *longest <= trims) else {
        return Ok(());
    };
    let name = if settings.trim_end > settings.trim_start {
        "trim_end"
    } else {
        "trim"
    };
    let said = |language| {
        [settings.trim_start, settings.trim_end, longest].map(|value| short(value, language))
    };
    let ([start, end, bar], [vorn, hinten, stange]) =
        (said(Language::English), said(Language::German));
    Err(bad(
        name,
        format!(
            "{start} mm at the start and {end} mm at the end leave nothing of the longest bar of {bar} mm. Usual are {USUAL_TRIM} mm"
        ),
        format!(
            "{vorn} mm vorn und {hinten} mm hinten lassen von der längsten Stange mit {stange} mm nichts übrig. Üblich sind {USUAL_TRIM} mm"
        ),
    ))
}

pub(crate) fn round_tenth(value: f64) -> f64 {
    (value * 10.0).round() / 10.0
}

fn group_value(group: &GroupPlan) -> Value {
    let pieces = |pieces: &[PlacedPiece]| -> Vec<Value> {
        let one = |piece: &PlacedPiece| match piece.ripped {
            Some(width) => {
                json!({"name": piece.label, "length": piece.length, "ripped_to": width})
            }
            None => json!({"name": piece.label, "length": piece.length}),
        };
        pieces.iter().map(one).collect()
    };
    let bars = group.plan.bars.iter().map(|bar| {
        json!({
            "length": bar.stock_length,
            "pieces": pieces(&bar.pieces),
            "offcut": round_tenth(bar.offcut),
            "without_trims": bar.is_tight,
        })
    });
    json!({
        "material": group.material,
        "section": group.section,
        "bars": bars.collect::<Vec<_>>(),
        "not_placed": pieces(&group.plan.unplaced),
        "waste_percent": (!group.plan.bars.is_empty())
            .then(|| round_tenth(group.plan.waste_percent())),
        "best_possible": group.plan.optimal,
    })
}
