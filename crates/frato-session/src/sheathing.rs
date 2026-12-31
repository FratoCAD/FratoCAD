//! The command that says how sheets are fastened to the timbers behind them, and what there is to say about
//! it. Specification: `docs/specs/sheathing-fasteners.md`. The spacings are presets and prove nothing, which
//! every answer says.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use frato_command::{
    Choice, CommandError, CommandGroup, CommandSpec, Fallback, Language, Message, Outcome,
    ParamKind, ParamSpec, Text, number, plural,
};
use frato_timber::{ElementId, Kind, Model};
use frato_wall::{
    Beyond, Fastener, Fixing, FixingKind, Layer, LayerRole, MAX_CORNERS, MAX_PLACES, ON_SITE,
    SiteFixing,
};
use serde_json::{Map, Value, json};

use crate::commands::{nothing_selected, refused};
use crate::constructions::Construction;
use crate::doc::Doc;
use crate::layer_slots::{LayerAt, Slot};
use crate::modules::Module;
use crate::params::{Args, bad, need, shorten};
use crate::recipe::Recipe;
use crate::session::Session;
use crate::sheathing_rows::{Fastening, MAX_FASTENERS, SheathingRow, SheetFixing, TooLong};
use crate::specs::{ELEMENTS, choice, p, spec, t};
use crate::wall_layers;

pub(crate) static MODULE: Module = Module {
    specs: SPECS,
    run: |session, id, args| match id {
        "list.sheathing_fasteners" => session.list_sheathing(args),
        _ => session.fasten_sheets(args),
    },
    available: |session, id, selection| {
        if id == "sheathing.fasten" && selection && session.selection.is_empty() {
            return Err(nothing_selected());
        }
        session.need_elements()
    },
};

static KINDS: [Choice; 5] = [
    choice("staple", "Staples", "Klammern"),
    choice("nail", "Nails", "Nägel"),
    choice("screw", "Screws", "Schrauben"),
    Choice {
        also: &["unbefestigt"],
        ..choice("none", "Not fastened", "Nicht befestigt")
    },
    Choice {
        also: &["schicht"],
        ..choice(
            "layer",
            "As its layer, for single sheets",
            "Wie die Schicht, für einzelne Platten",
        )
    },
];

static SITE_KINDS: [Choice; 4] = [
    choice("same", "As in the workshop", "Wie im Werk"),
    choice("staple", "Staples", "Klammern"),
    choice("nail", "Ring nails", "Rillennägel"),
    choice("screw", "Screws", "Schrauben"),
];

const fn value(
    name: &'static str,
    en: &'static str,
    de: &'static str,
    kind: ParamKind,
) -> ParamSpec {
    p(name, en, de, kind, Fallback::Optional)
}

static SPECS: &[CommandSpec] = &[
    spec(
        "sheathing.fasten",
        t("sheathing", "beplankung"),
        t("Fasten sheathing", "Beplankung befestigen"),
        t(
            "Says how the sheets of walls, floors and roofs are held: staples, nails or screws, their size and their spacing. One rule for a whole layer, or for single sheets with `only`. Every number follows from it and from the timbers behind each sheet. The spacings are presets, not a proof. With `elements` alone it changes nothing and says how they are fastened.",
            "Sagt, womit die Platten von Wänden, Decken und Dächern gehalten werden: Klammern, Nägel oder Schrauben, ihre Größe und ihr Abstand. Eine Regel gilt für die ganze Schicht, mit „only“ für einzelne Platten. Jede Stückzahl folgt daraus und aus den Hölzern hinter der Platte. Die Abstände sind Vorgaben, kein Nachweis. Mit „elements“ allein ändert der Befehl nichts und nennt die Befestigung.",
        ),
        CommandGroup::Modify,
        None,
        &[
            ELEMENTS,
            value(
                "layer",
                "Place of the sheets in the build-up: `1`, or `above 1` and `below 1` in floors and roofs",
                "Platz der Platten im Aufbau: „1“, in Decken und Dächern „oben 1“ oder „unten 1“",
                ParamKind::Text,
            ),
            value(
                "kind",
                "What holds them",
                "Womit",
                ParamKind::Choice(&KINDS),
            ),
            value(
                "size",
                "Diameter x length, such as `1.8x50`",
                "Durchmesser x Länge, etwa „1,8x50“",
                ParamKind::Text,
            ),
            value(
                "crown",
                "Width of the back of a staple, 4 to 40",
                "Rückenbreite einer Klammer, 4 bis 40",
                ParamKind::Length,
            ),
            value(
                "edge",
                "Spacing at the edges, 10 to 1000",
                "Abstand am Rand, 10 bis 1000",
                ParamKind::Length,
            ),
            value(
                "field",
                "Spacing on the timbers between, 10 to 1000",
                "Abstand im Feld, 10 bis 1000",
                ParamKind::Length,
            ),
            value(
                "distance",
                "From the edge of the sheet to the row, 5 to 150; `none`: on the middle of the timber",
                "Vom Plattenrand bis zur Reihe, 5 bis 150; „keine“: mittig auf dem Holz",
                ParamKind::Text,
            ),
            value(
                "rows",
                "Rows at each edge, 1 or 2",
                "Reihen an jedem Rand, 1 oder 2",
                ParamKind::Count,
            ),
            value(
                "site",
                "Spacing where a sheet is fastened to the next element on the site, 10 to 1000; `none`: as at the edges",
                "Abstand, wo eine Platte erst auf der Baustelle am Nachbarelement befestigt wird, 10 bis 1000; „keine“: wie am Rand",
                ParamKind::Text,
            ),
            value(
                "site_kind",
                "What is used there",
                "Womit dort",
                ParamKind::Choice(&SITE_KINDS),
            ),
            value(
                "site_size",
                "Its diameter x length, such as `2.1x50`",
                "Durchmesser x Länge dort, etwa „2,1x50“",
                ParamKind::Text,
            ),
            p(
                "only",
                "Only these sheets, not their layer",
                "Nur diese Platten, nicht ihre Schicht",
                ParamKind::Flag,
                Fallback::Flag(false),
            ),
        ],
    ),
    spec(
        "list.sheathing_fasteners",
        t("sheathinglist", "beplankungsliste"),
        t(
            "Export list of sheathing fasteners",
            "Befestigungsliste der Beplankung ausgeben",
        ),
        t(
            "Counts the staples, nails and screws that hold the sheets, by element, layer and size, and writes the list as a CSV file, or for Excel (.xlsx) or to print (.pdf) if the name ends so. Reckoned from the presets of `sheathing.fasten`, not a proof.",
            "Zählt die Klammern, Nägel und Schrauben, die die Platten halten, nach Element, Schicht und Größe und schreibt die Liste als CSV-Datei oder, wenn der Name so endet, für Excel (.xlsx) oder zum Drucken (.pdf). Gerechnet aus den Vorgaben von „Beplankung befestigen“, kein Nachweis.",
        ),
        CommandGroup::List,
        None,
        &[value("path", "File", "Datei", ParamKind::Path)],
    ),
];

/// The values that change a rule; without any of them the command only answers.
const CHANGES: [&str; 10] = [
    "kind",
    "size",
    "crown",
    "edge",
    "field",
    "distance",
    "rows",
    "site",
    "site_kind",
    "site_size",
];

/// What is fastened by one rule.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Target {
    Layer(u64, LayerAt),
    Sheet(ElementId),
}

/// `65` and `1,8`, without places that say nothing.
pub(crate) fn plain(value: f64, language: Language) -> String {
    let text = number(value, 2, language);
    let text = text.trim_end_matches('0').trim_end_matches([',', '.']);
    text.to_owned()
}

/// `1,8x65`.
pub(crate) fn size_text(rule: &Fixing, language: Language) -> String {
    let own = |value| plain(value, language);
    format!("{}x{}", own(rule.diameter), own(rule.length))
}

const fn short_kind(kind: FixingKind) -> Text {
    match kind {
        FixingKind::Staple => t("Staples", "Kl"),
        FixingKind::Nail => t("Nails", "Nä"),
        FixingKind::Screw => t("Screws", "Schr"),
    }
}

/// The rule in short, such as `Kl 1,8x65 e = 150 / 300`: at the edges and on the timbers between.
pub fn fixing_text(rule: &Fixing, language: Language) -> String {
    let kind = short_kind(rule.kind);
    let size = size_text(rule, language);
    let [edge, field] = [rule.edge, rule.field].map(|own| plain(own, language));
    let rows = match (rule.rows, language) {
        (0 | 1, _) => "",
        (_, Language::English) => ", 2 rows",
        (_, Language::German) => ", 2 Reihen",
    };
    format!("{} {size} e = {edge} / {field}{rows}", kind.get(language))
}

/// `1612 Klammern`.
pub(crate) fn fasteners(kind: FixingKind, count: u32, language: Language) -> String {
    let (one, many) = match kind {
        FixingKind::Staple => (t("staple", "Klammer"), t("staples", "Klammern")),
        FixingKind::Nail => (t("nail", "Nagel"), t("nails", "Nägel")),
        FixingKind::Screw => (t("screw", "Schraube"), t("screws", "Schrauben")),
    };
    let word = plural(count as usize, one.get(language), many.get(language));
    format!("{count} {word}")
}

pub(crate) fn kind_key(kind: FixingKind) -> &'static str {
    match kind {
        FixingKind::Staple => "staple",
        FixingKind::Nail => "nail",
        FixingKind::Screw => "screw",
    }
}

pub(crate) fn both(of: impl Fn(Language) -> String) -> Message {
    Message::new(of(Language::English), of(Language::German))
}

/// What may be wrong with how a layer is fastened. The word is its key for programs.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Remark {
    pub about: &'static str,
    pub message: Message,
    /// The sheets it is about.
    pub sheets: Vec<ElementId>,
}

/// A layer or a sheet with its rule and what follows from it.
pub(crate) struct Summary {
    pub target: Target,
    pub rule: Option<Fixing>,
    pub sheets: usize,
    pub count: u32,
    pub on_site: u32,
    /// So many of these keep the spacing of the edges.
    pub on_site_as_edges: u32,
    pub rows: usize,
    pub remarks: Vec<Remark>,
    /// `OSB 15 of Wall 1`.
    pub title: Message,
    /// How many sheets of the layer have a rule of their own.
    pub others: usize,
    pub free: (usize, f64),
}

const NOT_A_PROOF: Text = t("Presets, not a proof.", "Vorgaben, kein Nachweis.");

/// Some of them, with the number of those left out.
fn some(model: &Model, ids: &BTreeSet<ElementId>, language: Language) -> String {
    let names: Vec<String> = ids.iter().take(5).map(|id| model.called(*id)).collect();
    let more = match ids.len().saturating_sub(5) {
        0 => String::new(),
        more => format!(" {} {more}", t("and", "und").get(language)),
    };
    format!("{}{more}", names.join(", "))
}

/// The sheets that none are reckoned for, by the reason.
fn by_reason<'a>(
    beyond: impl Iterator<Item = (&'a ElementId, &'a Beyond)>,
) -> BTreeMap<Beyond, BTreeSet<ElementId>> {
    let mut all: BTreeMap<Beyond, BTreeSet<ElementId>> = BTreeMap::new();
    for (sheet, why) in beyond {
        all.entry(*why).or_default().insert(*sheet);
    }
    all
}

/// Why sheets get no fasteners, and what helps.
fn not_reckoned(why: Beyond, names: &dyn Fn(Language) -> String) -> Message {
    both(|language| {
        let names = names(language);
        match (why, language) {
            (Beyond::Places, Language::English) => format!(
                "Too many fasteners at {names}, so none are reckoned: at most {MAX_PLACES} on a sheet and {MAX_FASTENERS} in a drawing. A wider spacing helps."
            ),
            (Beyond::Places, Language::German) => format!(
                "Zu viele Befestigungsmittel bei {names}, daher sind keine gerechnet: höchstens {MAX_PLACES} auf einer Platte und {MAX_FASTENERS} in einer Zeichnung. Ein größerer Abstand hilft."
            ),
            (Beyond::Corners, Language::English) => format!(
                "The outline of {names} has more than {MAX_CORNERS} corners, so no fasteners are reckoned. Draw it with fewer corners, or leave it unfastened with `only=yes` and `kind=none`."
            ),
            (Beyond::Corners, Language::German) => format!(
                "Der Umriss von {names} hat mehr als {MAX_CORNERS} Ecken, daher sind keine Befestigungsmittel gerechnet. Zeichne ihn mit weniger Ecken oder lass die Platte mit „nur=ja“ und „womit=unbefestigt“ unbefestigt."
            ),
        }
    })
}

fn remarks(model: &Model, rule: &Fixing, sheets: &[(ElementId, &SheetFixing)]) -> Vec<Remark> {
    let which = |is_meant: &dyn Fn(&SheetFixing) -> bool| -> Vec<ElementId> {
        let own = sheets.iter().filter(|(_, own)| is_meant(own));
        own.map(|(id, _)| *id).collect()
    };
    let mut all = Vec::new();
    let mut say = |about, sheets: Vec<ElementId>, of: &dyn Fn(Language) -> String| {
        if !sheets.is_empty() {
            all.push(Remark {
                about,
                message: both(of),
                sheets,
            });
        }
    };
    let bare = which(&|own| own.is_bare);
    let n = bare.len();
    let names: BTreeSet<ElementId> = bare.iter().copied().collect();
    say("bare", bare, &|language| {
        let names = some(model, &names, language);
        match language {
            Language::English => format!(
                "Without fasteners, as no timber lies behind {}: {names}.",
                plural(n, "it", "them")
            ),
            Language::German => {
                format!("Ohne Befestigung, weil dahinter kein Holz liegt: {names}.")
            }
        }
    });
    let free = || {
        let own = sheets.iter().filter(|(_, own)| !own.is_bare);
        own.flat_map(|(_, own)| own.free.iter().copied())
    };
    let (n, length) = (free().count(), free().sum::<f64>());
    say(
        "free",
        which(&|own| !own.is_bare && !own.free.is_empty()),
        &|language| {
            let length = number(length, 0, language);
            match language {
                Language::English => format!(
                    "{n} free {} without a timber behind, {length} mm altogether.",
                    plural(n, "edge", "edges")
                ),
                Language::German => format!(
                    "{n} freie {} ohne Holz dahinter, zusammen {length} mm.",
                    plural(n, "Kante", "Kanten")
                ),
            }
        },
    );
    let tight: BTreeSet<ElementId> = sheets
        .iter()
        .flat_map(|(_, own)| own.tight.iter().copied())
        .collect();
    say("tight", which(&|own| !own.tight.is_empty()), &|language| {
        let names = some(model, &tight, language);
        match language {
            Language::English => format!(
                "Too little room: less than 10 mm from the row to the side of the timber at {names}."
            ),
            Language::German => format!(
                "Zu wenig Platz: weniger als 10 mm von der Reihe bis zur Holzkante bei {names}."
            ),
        }
    });
    let n: usize = sheets.iter().map(|(_, own)| own.other_distance).sum();
    say(
        "distance",
        which(&|own| own.other_distance > 0),
        &|language| {
            let wanted = plain(rule.distance.unwrap_or_default(), language);
            match language {
                Language::English => format!(
                    "{n} {} no room for a distance of {wanted}; the rows there sit on the middle of the timber.",
                    plural(n, "edge has", "edges have")
                ),
                Language::German => format!(
                    "{n} {} keinen Platz für einen Randabstand von {wanted}; dort sitzt die Reihe mittig auf dem Holz.",
                    plural(n, "Kante hat", "Kanten haben")
                ),
            }
        },
    );
    let n: usize = sheets.iter().map(|(_, own)| own.one_row).sum();
    say(
        "one_row",
        which(&|own| own.one_row > 0),
        &|language| match language {
            Language::English => format!(
                "{n} {} room for one row only.",
                plural(n, "edge has", "edges have")
            ),
            Language::German => format!(
                "{n} {} nur Platz für eine Reihe.",
                plural(n, "Kante hat", "Kanten haben")
            ),
        },
    );
    // What is driven in the workshop and on the site may need different depths.
    let mut needed: Vec<f64> = Vec::new();
    for own in sheets.iter().flat_map(|(_, own)| &own.short) {
        if !needed.contains(&own.needed) {
            needed.push(own.needed);
        }
    }
    for needed in needed {
        let is_short = |own: &SheetFixing| own.short.iter().any(|own| own.needed == needed);
        let all = sheets.iter().flat_map(|(_, own)| &own.short);
        let depths = all.filter(|own| own.needed == needed).map(|own| own.depth);
        let depth = depths.fold(needed, f64::min);
        say("short", which(&is_short), &|language| {
            let [depth, needed] = [depth.max(0.0), needed].map(|own| number(own, 1, language));
            match language {
                Language::English => {
                    format!("Too short: {depth} mm in the timber, {needed} are needed.")
                }
                Language::German => format!("Zu kurz: {depth} mm im Holz, nötig sind {needed}."),
            }
        });
    }
    // Equal timbers in one line.
    let mut long: BTreeMap<(String, [String; 2]), BTreeSet<ElementId>> = BTreeMap::new();
    let like = |own: &TooLong| {
        let timber = model.element(own.timber);
        let name = timber.map(|own| own.attributes.name.clone());
        (
            name.unwrap_or_default(),
            [own.wood, own.depth].map(|own| number(own, 1, Language::English)),
        )
    };
    for own in sheets.iter().flat_map(|(_, own)| &own.too_long) {
        long.entry(like(own)).or_default().insert(own.timber);
    }
    for (what, timbers) in long {
        let is_meant = |own: &SheetFixing| own.too_long.iter().any(|own| like(own) == what);
        let own = sheets.iter().filter(|(_, own)| is_meant(own));
        let own: Vec<&(ElementId, &SheetFixing)> = own.collect();
        let found = || {
            let all = own.iter().flat_map(|(_, own)| &own.too_long);
            all.filter(|own| like(own) == what)
        };
        let depth = found().next().map_or(0.0, |own| own.depth);
        let wood = found().map(|own| own.wood).fold(f64::INFINITY, f64::min);
        say("long", own.iter().map(|own| own.0).collect(), &|language| {
            let [depth, wood] = [depth, wood].map(|own| number(own, 1, language));
            let names = some(model, &timbers, language);
            match language {
                Language::English => format!(
                    "Too long: they reach {depth} mm behind the sheet, but there are only {wood} mm of wood at {names}."
                ),
                Language::German => format!(
                    "Zu lang: Sie reichen {depth} mm hinter die Platte, aber bei {names} sind dort nur {wood} mm Holz."
                ),
            }
        });
    }
    let crossing = || sheets.iter().flat_map(|(_, own)| &own.crossing);
    let timbers: BTreeSet<ElementId> = crossing().map(|own| own.timber).collect();
    let worst = crossing().max_by(|a, b| (a.depth - a.meets).total_cmp(&(b.depth - b.meets)));
    if let Some(worst) = worst {
        say(
            "crossing",
            which(&|own| !own.crossing.is_empty()),
            &|language| {
                let [depth, meets] = [worst.depth, worst.meets].map(|own| number(own, 1, language));
                let names = some(model, &timbers, language);
                match language {
                    Language::English => format!(
                        "The fasteners of the sheets on both sides can hit each other at {names}: they reach {depth} mm behind the sheet, and their axes meet at {meets} mm. A shorter fastener or a wider timber helps."
                    ),
                    Language::German => format!(
                        "Bei {names} können die Befestigungsmittel der Platten auf beiden Seiten aufeinandertreffen: Sie reichen {depth} mm hinter die Platte, und ihre Achsen treffen sich bei {meets} mm. Ein kürzeres Befestigungsmittel oder ein breiteres Holz hilft."
                    ),
                }
            },
        );
    }
    all
}

/// The layers of sheets of one wall, floor or roof.
fn sheet_layers(construction: &Construction, unit: u32) -> Vec<(LayerAt, &Layer)> {
    let own = construction.recipe.build_ups().into_iter();
    let own = own.filter(|(number, _, _)| *number == unit);
    own.flat_map(|(unit, slot, layers)| {
        let layers = layers.iter().enumerate();
        let sheets = layers.filter(|(_, layer)| layer.role == LayerRole::Panel);
        sheets.map(move |(index, layer)| (LayerAt { unit, slot, index }, layer))
    })
    .collect()
}

/// `OSB 15`, and which layer of its wall, floor or roof it is if another one has the same name.
fn sheet_layer(construction: &Construction, at: LayerAt) -> (Message, bool) {
    let layers = sheet_layers(construction, at.unit);
    let name = |layer: &Layer, language| {
        let name = if layer.material.is_empty() {
            &layer.name
        } else {
            &layer.material
        };
        let thickness = plain(layer.thickness, language);
        format!("{name} {thickness}").trim().to_owned()
    };
    let own = layers.iter().find(|(other, _)| *other == at);
    let own = both(|language| own.map_or_else(String::new, |(_, layer)| name(layer, language)));
    let same = layers.iter();
    let same = same.filter(|(_, other)| name(other, Language::English) == own.en);
    let is_twice = same.count() > 1 || matches!(at.slot, Slot::Dormer(_));
    (own, is_twice)
}

fn layer_place(at: LayerAt, language: Language) -> String {
    let layer = t("layer", "Schicht").get(language);
    format!("{layer} {}", at.typed(language))
}

/// `OSB 15` or `OSB 15, layer 2`.
pub(crate) fn layer_name(construction: &Construction, at: LayerAt) -> Message {
    let (sheet, is_twice) = sheet_layer(construction, at);
    both(|language| {
        let sheet = sheet.get(language);
        if is_twice {
            format!("{sheet}, {}", layer_place(at, language))
        } else {
            sheet.to_owned()
        }
    })
}

/// Adds the layers of sheets and their rules to what the window knows of a wall, a floor or a roof.
pub(crate) fn add_to_view(construction: &Construction, params: &mut Value) {
    let layers = |unit| {
        let own = sheet_layers(construction, unit).into_iter();
        let own = own.map(|(at, layer)| {
            let name = layer_name(construction, at);
            json!({
                "layer": at.typed(Language::English),
                "name": { "en": name.en, "de": name.de },
                "fixing": layer.fixing,
            })
        });
        own.collect::<Vec<Value>>()
    };
    let put = |params: &mut Value, unit| {
        let own = layers(unit);
        if let Some(params) = params.as_object_mut().filter(|_| !own.is_empty()) {
            params.insert("sheet_layers".into(), Value::Array(own));
        }
    };
    match &construction.recipe {
        Recipe::Walls(plan) => {
            let walls = params.get_mut("walls").and_then(Value::as_array_mut);
            for (params, wall) in walls.into_iter().flatten().zip(&plan.set.walls) {
                put(params, wall.id.0);
            }
        }
        Recipe::Floor(plan) => put(params, plan.number),
        Recipe::Roof(plan) => put(params, plan.number),
        _ => {}
    }
}

impl SheetFixing {
    /// `Kl 1,8x65 e = 150 / 300`, and `, Baustelle Nä 2,1x50 e = 70` if some of its rows are driven there by values of
    /// their own. Both spacings if some keep that of the edges: `e = 70 + 150`.
    pub fn text(&self, language: Language) -> String {
        self.text_for(language, self.on_site(), self.on_site_as_edges())
    }

    /// The same words for several sheets of one rule, with their combined site counts.
    pub(crate) fn text_for(&self, language: Language, site_count: u32, as_edges: u32) -> String {
        let text = fixing_text(&self.rule, language);
        match self.rule.site.filter(|_| site_count > 0) {
            Some(site) => {
                let on_site = t("on site", "Baustelle").get(language);
                let mut spacings = vec![site.spacing, self.rule.edge];
                spacings.retain(|own| match *own == site.spacing {
                    true => as_edges < site_count,
                    false => as_edges > 0,
                });
                spacings.dedup();
                let spacings = spacings.iter().map(|own| plain(*own, language));
                let spacings = spacings.collect::<Vec<_>>().join(" + ");
                let site = site_text(&self.rule, site, &spacings, language);
                format!("{text}, {on_site} {site}")
            }
            None => text,
        }
    }

    /// `Kl 1,8x65 e = 150 / 300: 62`.
    pub fn said(&self) -> Message {
        both(|language| format!("{}: {}", self.text(language), self.count()))
    }
}

/// `e = 70`, and `Nä 2,1x50 e = 70` with another fastener than in the workshop.
fn site_text(rule: &Fixing, site: SiteFixing, spacing: &str, language: Language) -> String {
    if site.fastener.is_none() {
        return format!("e = {spacing}");
    }
    let own = rule.on_site();
    let kind = short_kind(own.kind).get(language);
    format!("{kind} {} e = {spacing}", size_text(&own, language))
}

fn layer_title(construction: &Construction, at: LayerAt) -> Message {
    let unit = construction.recipe.unit_name(at.unit);
    let (sheet, is_twice) = sheet_layer(construction, at);
    both(|language| {
        let of = t("of", "von").get(language);
        let sheet = format!("{} {of} {}", sheet.get(language), unit.get(language));
        if is_twice {
            format!("{sheet}, {}", layer_place(at, language))
        } else {
            sheet
        }
    })
}

impl Fastening {
    /// Every rule of the drawing with what follows from it: layers first, then sheets with one of their own.
    pub fn summaries(&self, doc: &Doc) -> Vec<Summary> {
        let mut targets: BTreeSet<Target> = BTreeSet::new();
        for construction in doc.constructions.iter() {
            for unit in construction.recipe.units() {
                let layers = sheet_layers(construction, unit).into_iter();
                let ruled = layers.filter(|(_, layer)| layer.fixing.is_some());
                targets.extend(ruled.map(|(at, _)| Target::Layer(construction.id, at)));
            }
        }
        let own = doc.fixings.iter().filter(|(_, rule)| rule.is_some());
        targets.extend(own.map(|(id, _)| Target::Sheet(id)));
        let own = targets.into_iter();
        own.filter_map(|target| self.summary(doc, target)).collect()
    }

    pub fn summary(&self, doc: &Doc, target: Target) -> Option<Summary> {
        let (rule, title, sheets, others) = match target {
            Target::Sheet(id) => {
                let by_layer;
                let own = match doc.fixings.get(id) {
                    Some(own) => own,
                    None => {
                        by_layer = doc.constructions.layer_rules();
                        by_layer.get(&id).copied()
                    }
                };
                let sheets = self.sheets.get(&id).map(|own| (id, own));
                let title = both(|_| doc.model.called(id));
                (own.cloned(), title, Vec::from_iter(sheets), 0)
            }
            Target::Layer(id, at) => {
                let construction = doc.constructions.iter().find(|own| own.id == id)?;
                let layer = construction.recipe.layer(at)?;
                let recipe = &construction.recipe;
                let parts = construction.part_keys();
                let others = parts.filter(|(key, sheet)| {
                    doc.fixings.get(*sheet).is_some() && recipe.layer_at(key) == Some(at)
                });
                let own = self.sheets.iter();
                let own = own.filter(|(_, own)| !own.is_own && own.layer == Some((id, at)));
                (
                    layer.fixing.clone(),
                    layer_title(construction, at),
                    own.map(|(id, own)| (*id, own)).collect(),
                    others.count(),
                )
            }
        };
        let mut remarks = rule
            .as_ref()
            .map(|rule| remarks(&doc.model, rule, &sheets))
            .unwrap_or_default();
        let beyond = self.beyond.iter().filter(|(sheet, _)| match target {
            Target::Sheet(id) => id == **sheet,
            Target::Layer(id, at) => {
                let construction = doc.constructions.iter().find(|own| own.id == id);
                doc.fixings.get(**sheet).is_none()
                    && construction.is_some_and(|own| {
                        own.part_keys().any(|(key, part)| {
                            part == **sheet && own.recipe.layer_at(key) == Some(at)
                        })
                    })
            }
        });
        for (why, sheets) in by_reason(beyond) {
            let names = |language| some(&doc.model, &sheets, language);
            remarks.push(Remark {
                about: "beyond",
                message: not_reckoned(why, &names),
                sheets: sheets.iter().copied().collect(),
            });
        }
        let free = sheets.iter().filter(|(_, own)| !own.is_bare);
        let free = free.flat_map(|(_, own)| own.free.iter());
        let free = free.fold((0, 0.0), |(count, sum), length| (count + 1, sum + length));
        Some(Summary {
            target,
            rule,
            sheets: sheets.len(),
            count: sheets.iter().map(|(_, own)| own.count()).sum(),
            on_site: sheets.iter().map(|(_, own)| own.on_site()).sum(),
            on_site_as_edges: sheets.iter().map(|(_, own)| own.on_site_as_edges()).sum(),
            rows: sheets.iter().map(|(_, own)| own.rows.len()).sum(),
            remarks,
            title,
            others,
            free,
        })
    }
}

impl Summary {
    fn message(&self) -> Message {
        let Some(rule) = &self.rule else {
            return both(|language| {
                let title = self.title.get(language);
                let none = t("not fastened", "nicht befestigt").get(language);
                format!("{title}: {none}.")
            });
        };
        both(|language| {
            let own = |value| plain(value, language);
            // Another fastener on the site is counted for itself.
            let other = rule.site.and_then(|site| site.fastener);
            let apart = other.map_or(0, |_| self.on_site);
            let own_count = self.count.saturating_sub(apart);
            let all = fasteners(rule.kind, own_count, language);
            let size = size_text(rule, language);
            let title = self.title.get(language);
            let (edge, field) = (own(rule.edge), own(rule.field));
            let proof = NOT_A_PROOF.get(language);
            let n = self.sheets;
            let on = match (language, self.target) {
                (_, Target::Sheet(_)) => String::new(),
                (Language::English, _) => format!(" on {n} {}", plural(n, "sheet", "sheets")),
                (Language::German, _) => format!(" auf {n} {}", plural(n, "Platte", "Platten")),
            };
            let apart = |spacing: f64| match language {
                Language::English => format!("{} apart", own(spacing)),
                Language::German => format!("im Abstand {}", own(spacing)),
            };
            let every = rule.site.map(|site| match self.on_site_as_edges {
                0 => apart(site.spacing),
                all if all == self.on_site => apart(rule.edge),
                some => {
                    let next = self.on_site - some;
                    let [there, edge] = [site.spacing, rule.edge].map(own);
                    match language {
                        Language::English => format!("{next} at {there} and {some} at {edge}"),
                        Language::German => {
                            format!("{next} im Abstand {there} und {some} im Abstand {edge}")
                        }
                    }
                }
            });
            let is_mixed = (1..self.on_site).contains(&self.on_site_as_edges);
            // `39 of them on site, 70 apart`, with two spacings `109 of them on site: 39 at 70 and 70 at 150`.
            let (comma, blank) = if is_mixed { (": ", ": ") } else { (", ", " ") };
            let site = match (language, self.on_site, other) {
                (_, 0, _) => String::new(),
                (Language::English, count, None) => {
                    let every = every
                        .map(|every| format!("{comma}{every}"))
                        .unwrap_or_default();
                    format!(", {count} of them on site{every}")
                }
                (Language::German, count, None) => {
                    let every = every.map(|every| format!("{blank}{every}"));
                    format!(
                        ", davon {count} auf der Baustelle{}",
                        every.unwrap_or_default()
                    )
                }
                (_, count, Some(other)) => {
                    let size = size_text(&rule.on_site(), language);
                    let count = fasteners(other.kind, count, language);
                    let every = every.unwrap_or_default();
                    match language {
                        Language::English => format!("; on site {count} {size}{comma}{every}"),
                        Language::German => {
                            format!("; auf der Baustelle {count} {size}{blank}{every}")
                        }
                    }
                }
            };
            match language {
                Language::English => format!(
                    "{title}: {all} {size}{on}, {edge} at edges, {field} inside{site}. {proof}"
                ),
                Language::German => format!(
                    "{title}: {all} {size}{on}, {edge} am Rand, {field} im Feld{site}. {proof}"
                ),
            }
        })
    }

    /// The answer in words: the line, then what there is to say about it.
    fn notes(&self) -> Vec<Message> {
        let mut notes = vec![self.message()];
        if self.others > 0 && matches!(self.target, Target::Layer(..)) {
            let n = self.others;
            notes.push(Message::new(
                format!(
                    "{n} {} of this layer {} a rule of {} own.",
                    plural(n, "sheet", "sheets"),
                    plural(n, "keeps", "keep"),
                    plural(n, "its", "their")
                ),
                format!(
                    "{n} {} dieser Schicht {} eine eigene Regel.",
                    plural(n, "Platte", "Platten"),
                    plural(n, "behält", "behalten")
                ),
            ));
        }
        notes.extend(self.remarks.iter().map(|own| own.message.clone()));
        notes
    }

    /// What programs get.
    fn value(&self, doc: &Doc) -> Value {
        let mut entry = Map::new();
        let mut set = |name: &str, value: Value| {
            entry.insert(name.to_owned(), value);
        };
        set("name", json!(self.title.get(Language::English)));
        match self.target {
            Target::Sheet(id) => set("sheet", json!(id.0)),
            Target::Layer(id, at) => {
                let mut all = doc.constructions.iter();
                if let Some(construction) = all.find(|own| own.id == id) {
                    set("of", json!(construction.recipe.kind()));
                    if let Some(layer) = construction.recipe.layer(at) {
                        set("material", json!(layer.material));
                        set("thickness", json!(layer.thickness));
                    }
                }
                set("unit", json!(at.unit));
                set("layer", json!(at.typed(Language::English)));
                set("own_rules", json!(self.others));
            }
        }
        set("fixing", json!(self.rule));
        if let Some(rule) = &self.rule {
            set("text", json!(fixing_text(rule, Language::English)));
            set("sheets", json!(self.sheets));
            set("count", json!(self.count));
            set("on_site", json!(self.on_site));
            set("rows", json!(self.rows));
            let (count, length) = self.free;
            set(
                "free_edges",
                json!({ "count": count, "length": length.round() }),
            );
            let remarks = self.remarks.iter();
            let remarks = remarks.map(
                |own| json!({ "about": own.about, "text": own.message.get(Language::English) }),
            );
            set("remarks", remarks.collect());
        }
        Value::Object(entry)
    }
}

/// Reads `2`, `above 1`, `unten 1` or `dormer 3 2`.
fn read_place(text: &str) -> Option<(Slot, usize)> {
    let text = text.trim().to_lowercase();
    let mut words = text.split_whitespace();
    let first = words.next()?;
    let slot = match first {
        "above" | "oben" => Slot::Above,
        "below" | "unten" => Slot::Below,
        "dormer" | "gaube" => Slot::Dormer(words.next()?.parse().ok()?),
        _ => Slot::Wall,
    };
    let place = if slot == Slot::Wall {
        first
    } else {
        words.next()?
    };
    let place = place.parse::<usize>().ok()?.checked_sub(1)?;
    words.next().is_none().then_some((slot, place))
}

fn say_layers(construction: &Construction, unit: u32) -> Message {
    let layers = sheet_layers(construction, unit);
    both(|language| {
        let layers = layers.iter().map(|(at, layer)| {
            let thickness = plain(layer.thickness, language);
            format!("{} ({} {thickness})", at.typed(language), layer.material)
        });
        layers.collect::<Vec<_>>().join(", ")
    })
}

/// The layer that is meant in this wall, floor or roof.
fn chosen_layer(
    construction: &Construction,
    unit: u32,
    place: Option<&str>,
) -> Result<LayerAt, CommandError> {
    let name = construction.recipe.unit_name(unit);
    let layers = sheet_layers(construction, unit);
    if layers.is_empty() {
        return Err(refused(
            format!("{} has no layer of sheets.", name.en),
            format!("{} hat keine Schicht aus Platten.", name.de),
        ));
    }
    let own = say_layers(construction, unit);
    let Some(place) = place else {
        if let [(at, _)] = layers.as_slice() {
            return Ok(*at);
        }
        return Err(bad(
            "layer",
            format!(
                "{} has several layers of sheets; say which one: {}",
                name.en, own.en
            ),
            format!(
                "{} hat mehrere Schichten aus Platten; welche ist gemeint: {}",
                name.de, own.de
            ),
        ));
    };
    let wanted = read_place(place);
    let mut layers = layers.iter().map(|(at, _)| *at);
    let found = layers.find(|at| wanted == Some((at.slot, at.index)));
    found.ok_or_else(|| {
        let place = shorten(place);
        bad(
            "layer",
            format!(
                "{} has no sheets in layer `{place}`, but in: {}",
                name.en, own.en
            ),
            format!(
                "{} hat in Schicht „{place}“ keine Platten, aber in: {}",
                name.de, own.de
            ),
        )
    })
}

/// What the command is about.
fn targets(
    doc: &Doc,
    args: &Args,
    is_change: bool,
    skipped: &mut Vec<Message>,
) -> Result<BTreeSet<Target>, CommandError> {
    let all = args.text("elements") == Some("all");
    let every;
    let chosen = if all {
        every = doc.model.elements().map(|(id, _)| id).collect::<Vec<_>>();
        every.as_slice()
    } else {
        need(args.elements("elements"), "elements")?
    };
    let is_sheet = |id: &ElementId| {
        let own = doc.model.element(*id);
        own.is_some_and(|own| matches!(own.kind, Kind::Panel { .. }))
    };
    let place = args.text("layer").filter(|text| !text.trim().is_empty());
    if args.flag("only") == Some(true) {
        if all {
            return Err(bad(
                "only",
                "Choose individual sheets for only=yes, or omit only to fasten whole layers.",
                "Für nur=ja einzelne Platten wählen oder nur weglassen, um ganze Schichten zu befestigen.",
            ));
        }
        if place.is_some() {
            return Err(bad(
                "only",
                "either single sheets or a layer",
                "Entweder einzelne Platten oder eine Schicht",
            ));
        }
        if let Some(other) = chosen.iter().find(|id| !is_sheet(id)) {
            let name = doc.model.called(*other);
            return Err(bad(
                "only",
                format!("goes with sheets, and {name} is none"),
                format!("Nur für Platten, und {name} ist keine"),
            ));
        }
        return Ok(chosen.iter().copied().map(Target::Sheet).collect());
    }
    let owners = doc.constructions.owners();
    let mut targets = BTreeSet::new();
    let mut units = BTreeSet::new();
    let has_sheets_only = place.is_none() && chosen.iter().all(is_sheet);
    if has_sheets_only {
        let wanted: BTreeSet<ElementId> = chosen.iter().copied().collect();
        let mut single = wanted.clone();
        for construction in doc.constructions.iter() {
            let own = construction
                .part_keys()
                .filter(|(_, id)| wanted.contains(id));
            for (key, id) in own {
                let at = construction.recipe.layer_at(key);
                let layer = at.and_then(|at| construction.recipe.layer(at));
                if let Some(at) =
                    at.filter(|_| layer.is_some_and(|own| own.role == LayerRole::Panel))
                {
                    targets.insert(Target::Layer(construction.id, at));
                    single.remove(&id);
                }
            }
        }
        targets.extend(single.into_iter().map(Target::Sheet));
        return Ok(targets);
    }
    for id in chosen {
        match owners.get(id) {
            Some(owner) => {
                units.insert(*owner);
            }
            None if is_sheet(id) && (!all || place.is_none()) => {
                targets.insert(Target::Sheet(*id));
            }
            None => {}
        }
    }
    let mut missing = None;
    for construction in doc.constructions.iter() {
        let own = units.iter().filter(|(id, _)| *id == construction.id);
        for (_, unit) in own {
            let has_layers = construction
                .recipe
                .build_ups()
                .iter()
                .any(|own| own.0 == *unit);
            if all
                && (!has_layers
                    || sheet_layers(construction, *unit).is_empty()
                    || place.is_some_and(|place| {
                        !sheet_layers(construction, *unit)
                            .iter()
                            .any(|(at, _)| read_place(place) == Some((at.slot, at.index)))
                    }))
            {
                if has_layers && !sheet_layers(construction, *unit).is_empty() {
                    missing = chosen_layer(construction, *unit, place).err();
                }
                let name = construction.recipe.unit_name(*unit);
                skipped.push(Message::new(
                    format!("Skipped {}: no matching layer of sheets.", name.en),
                    format!("{} übersprungen: keine passende Plattenschicht.", name.de),
                ));
                continue;
            }
            if !has_layers {
                continue;
            }
            if is_change || place.is_some() {
                let at = chosen_layer(construction, *unit, place)?;
                targets.insert(Target::Layer(construction.id, at));
            } else {
                let layers = sheet_layers(construction, *unit).into_iter();
                targets.extend(layers.map(|(at, _)| Target::Layer(construction.id, at)));
            }
        }
    }
    if targets.is_empty() {
        if let Some(reason) = missing {
            return Err(reason);
        }
        return Err(refused(
            "Nothing of this has sheets. Choose a wall, a floor, a roof or a sheet.",
            "Nichts davon hat Platten. Wähle eine Wand, eine Decke, ein Dach oder eine Platte.",
        ));
    }
    Ok(targets)
}

fn read_size(text: &str) -> Option<(f64, f64)> {
    let text = text.to_lowercase().replace('×', "x");
    let (diameter, length) = text.split_once('x')?;
    let number = |text: &str| wall_layers::number(text.trim());
    Some((number(diameter)?, number(length)?))
}

/// What the command says of the rows on the site.
fn changed_site(
    rule: &Fixing,
    usual: Option<f64>,
    args: &Args,
) -> Result<Option<SiteFixing>, CommandError> {
    let mut site = rule.site;
    if let Some(text) = args.text("site") {
        let text = text.trim().to_lowercase();
        if matches!(text.as_str(), "none" | "keine" | "kein") {
            if let Some(name) = ["site_kind", "site_size"]
                .into_iter()
                .find(|name| args.given(name))
            {
                return Err(bad(
                    name,
                    "does not go with `site=none`",
                    "Geht nicht zusammen mit „baustelle=keine“",
                ));
            }
            return Ok(None);
        }
        let spacing = wall_layers::number(&text).ok_or_else(|| {
            let text = shorten(&text);
            bad(
                "site",
                format!("`{text}` is no spacing; write millimetres or `none`"),
                format!("„{text}“ ist kein Abstand; Millimeter oder „keine“ angeben"),
            )
        })?;
        let fastener = site.and_then(|site| site.fastener);
        site = Some(SiteFixing { spacing, fastener });
    }
    let kind = match args.choice("site_kind") {
        Some("same") => {
            if let Some(site) = &mut site {
                site.fastener = None;
            }
            None
        }
        Some("nail") => Some(FixingKind::Nail),
        Some("screw") => Some(FixingKind::Screw),
        Some("staple") => Some(FixingKind::Staple),
        _ => None,
    };
    let size = args
        .text("site_size")
        .map(|text| size_of("site_size", text));
    let size = size.transpose()?;
    if kind.is_none() && size.is_none() {
        return Ok(site);
    }
    let was = site.and_then(|site| site.fastener);
    let kind = kind.unwrap_or(was.map_or(rule.kind, |was| was.kind));
    let mut own = was
        .filter(|was| was.kind == kind)
        .unwrap_or_else(|| Fastener::on_site(kind));
    if kind == FixingKind::Staple && rule.crown.is_some() {
        own.crown = rule.crown;
    }
    if let Some((diameter, length)) = size {
        (own.diameter, own.length) = (diameter, length);
    }
    let spacing = site.map_or(usual.unwrap_or(rule.edge), |site| site.spacing);
    Ok(Some(SiteFixing {
        spacing,
        fastener: Some(own),
    }))
}

fn size_of(param: &str, text: &str) -> Result<(f64, f64), CommandError> {
    read_size(text).ok_or_else(|| {
        let text = shorten(text);
        bad(
            param,
            format!("`{text}` is no size; write diameter x length, such as `1.8x50`"),
            format!("„{text}“ ist keine Größe; Durchmesser x Länge, etwa „1,8x50“"),
        )
    })
}

/// The rule after the change; `None` takes it off. `on_site` is the usual spacing on the site.
fn changed(
    rule: Option<&Fixing>,
    (usual, on_site): (FixingKind, Option<f64>),
    args: &Args,
) -> Result<Option<Fixing>, CommandError> {
    let kind = match args.choice("kind") {
        Some("none") => return Ok(None),
        Some("nail") => Some(FixingKind::Nail),
        Some("screw") => Some(FixingKind::Screw),
        Some("staple") => Some(FixingKind::Staple),
        _ => None,
    };
    let old = rule.cloned();
    let mut new = old.unwrap_or_else(|| Fixing {
        site: on_site.map(|spacing| SiteFixing {
            spacing,
            fastener: None,
        }),
        ..Fixing::preset(kind.unwrap_or(usual))
    });
    if let Some(kind) = kind.filter(|kind| *kind != new.kind) {
        new = new.with_kind(kind);
    }
    if let Some(text) = args.text("size") {
        (new.diameter, new.length) = size_of("size", text)?;
    }
    if let Some(crown) = args.number("crown") {
        if new.kind != FixingKind::Staple {
            return Err(bad(
                "crown",
                "only a staple has a back",
                "Nur eine Klammer hat einen Rücken",
            ));
        }
        new.crown = Some(crown);
    }
    new.edge = args.number("edge").unwrap_or(new.edge);
    new.field = args.number("field").unwrap_or(new.field);
    if let Some(rows) = args.count("rows") {
        new.rows = u32::try_from(rows).unwrap_or(u32::MAX);
    }
    if let Some(text) = args.text("distance") {
        let text = text.trim().to_lowercase();
        new.distance = match text.as_str() {
            "none" | "auto" | "keine" | "kein" => None,
            text => Some(wall_layers::number(text).ok_or_else(|| {
                let text = shorten(text);
                bad(
                    "distance",
                    format!("`{text}` is no distance; write millimetres or `none`"),
                    format!("„{text}“ ist kein Abstand; Millimeter oder „keine“ angeben"),
                )
            })?),
        };
    }
    new.site = changed_site(&new, on_site, args)?;
    new.check().map_err(|fault| {
        let [least, most] =
            [fault.least, fault.most].map(|own| both(|language| plain(own, language)));
        let what = match fault.value {
            "size" | "site_size" if most.en == "12" => t("the diameter ", "Der Durchmesser "),
            "size" | "site_size" => t("the length ", "Die Länge "),
            _ => t("", ""),
        };
        bad(
            fault.value,
            format!("{}has to be between {} and {}", what.en, least.en, most.en),
            if what.de.is_empty() {
                format!("Der Wert muss zwischen {} und {} liegen", least.de, most.de)
            } else {
                format!(
                    "{}muss zwischen {} und {} liegen",
                    what.de, least.de, most.de
                )
            },
        )
    })?;
    Ok(Some(new))
}

impl Session {
    /// The fasteners of all sheets as the drawing is now.
    pub(crate) fn fastening(&self) -> Arc<Fastening> {
        let doc = self.history.snapshot();
        let mut kept = self.fastening.borrow_mut();
        // Keeping or editing a plan changes the document, not the seats of the fasteners.
        // Compare every input to Fastening::of before reusing its work across snapshots.
        if let Some((state, own)) = kept.as_mut()
            && (std::ptr::eq(state.as_ptr(), Arc::as_ptr(&doc))
                || state.upgrade().is_some_and(|old| {
                    old.model == doc.model
                        && old.constructions == doc.constructions
                        && old.fixings == doc.fixings
                }))
        {
            *state = Arc::downgrade(&doc);
            return Arc::clone(own);
        }
        let own = Arc::new(Fastening::of(&doc));
        *kept = Some((Arc::downgrade(&doc), Arc::clone(&own)));
        own
    }

    /// The rows of fasteners on these sheets, or on all if none is named: by sheet, edges before fields. The
    /// same drawing gives the same order and the same keys.
    pub fn sheathing_rows(&self, sheets: &[ElementId]) -> Arc<[SheathingRow]> {
        self.fastening().rows(sheets)
    }

    fn fasten_sheets(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let is_change = CHANGES.iter().any(|name| args.given(name));
        let doc = self.history.state();
        let mut skipped = Vec::new();
        let targets = targets(doc, args, is_change, &mut skipped)?;
        let is_single = args.flag("only") == Some(true);
        let as_layer = args.choice("kind") == Some("layer");
        if as_layer && !is_single {
            return Err(bad(
                "kind",
                "`layer` goes with `only=yes`: single sheets follow their layer again",
                "„womit=schicht“ geht nur mit „nur=ja“: Einzelne Platten folgen dann wieder ihrer Schicht",
            ));
        }
        let mut outcome = if is_change {
            self.set_fixings(args, &targets, as_layer)?
        } else {
            Outcome::default()
        };
        let fastening = self.fastening();
        let doc = self.history.state();
        let all = targets.iter();
        let all: Vec<Summary> = all
            .filter_map(|target| fastening.summary(doc, *target))
            .collect();
        outcome.notes.extend(skipped);
        outcome.notes.extend(all.iter().flat_map(Summary::notes));
        let entries: Vec<Value> = all.iter().map(|own| own.value(doc)).collect();
        outcome.value = json!({ "sheathing": entries });
        Ok(outcome)
    }

    fn set_fixings(
        &mut self,
        args: &Args,
        targets: &BTreeSet<Target>,
        as_layer: bool,
    ) -> Result<Outcome, CommandError> {
        let doc = self.history.state();
        let by_layer = doc.constructions.layer_rules();
        let walls = doc.constructions.iter();
        let walls = walls.filter(|own| matches!(own.recipe, Recipe::Walls(_)));
        let in_walls: BTreeSet<ElementId> = walls
            .flat_map(|own| own.part_keys().map(|(_, id)| id))
            .collect();
        let mut new = Vec::new();
        for target in targets {
            let (old, usual) = match target {
                Target::Layer(id, at) => {
                    let construction = doc.constructions.iter().find(|own| own.id == *id);
                    let recipe = construction.map(|own| &own.recipe);
                    let usual = match recipe.map(|own| own.kind()) {
                        Some("floor") => FixingKind::Screw,
                        _ => FixingKind::Staple,
                    };
                    let layer = recipe.and_then(|own| own.layer(*at));
                    let is_wall = matches!(recipe, Some(Recipe::Walls(_)));
                    let usual = (usual, is_wall.then_some(ON_SITE));
                    (layer.and_then(|layer| layer.fixing.as_ref()), usual)
                }
                Target::Sheet(id) => {
                    let layer = by_layer.get(id).copied();
                    let own = doc.fixings.get(*id).flatten();
                    let is_wall = in_walls.contains(id);
                    let usual = (FixingKind::Staple, is_wall.then_some(ON_SITE));
                    (own.or(layer), usual)
                }
            };
            let rule = if as_layer {
                None
            } else {
                changed(old, usual, args)?
            };
            new.push((*target, rule));
        }
        let owned = doc.constructions.owners();
        let is_loose = |id: &ElementId| !owned.contains_key(id);
        let new = new.into_iter().map(|(target, rule)| {
            let is_loose = matches!(&target, Target::Sheet(id) if is_loose(id));
            (target, rule, is_loose)
        });
        let new: Vec<(Target, Option<Fixing>, bool)> = new.collect();
        let name = Message::new("Fasten sheathing", "Beplankung befestigen");
        self.edit(name, None, |doc, _| {
            for (target, rule, is_loose) in new {
                match target {
                    Target::Layer(id, at) => doc.constructions.set_rule(id, at, rule),
                    // Without a layer there is nothing that would fasten it.
                    Target::Sheet(id) if as_layer || is_loose && rule.is_none() => {
                        doc.fixings.forget(id);
                    }
                    Target::Sheet(id) => doc.fixings.set(id, rule)?,
                }
            }
            let beyond = Fastening::of(doc).beyond;
            let Some((why, sheets)) = by_reason(beyond.iter()).pop_first() else {
                return Ok(());
            };
            let names = |language| some(&doc.model, &sheets, language);
            let message = not_reckoned(why, &names);
            Err(refused(message.en, message.de))
        })
    }
}
