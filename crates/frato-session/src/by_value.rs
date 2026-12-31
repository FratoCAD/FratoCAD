//! Stock and attribute values for selecting, comparing, showing and hiding.

mod columns;
pub(crate) mod filter;

use crate::commands::panel_extent;
use crate::engine::Key;
pub(crate) use columns::Columns;
use frato_command::{Choice, CommandError, ElementKind, Fallback, ParamKind, ParamSpec};
use frato_geom::DVec3;
use frato_timber::{Element, ElementId, Kind, Section, SteelProfile};

use crate::params::{Args, bad, shorten};
use crate::session::Session;
use crate::specs::{choice, p};
use crate::storey_names::is_same;
use crate::views;

use columns::Column;
use filter::{Round, Term, invalid, unknown};
use frato_command::{Message, SelectionPreview, SelectionValue};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

static ATTRIBUTES: [Choice; 16] = [
    choice("kind", "Kind", "Art"),
    choice("material", "Material", "Material"),
    choice("name", "Name", "Name"),
    choice("group", "Group", "Gruppe"),
    choice("subgroup", "Subgroup", "Untergruppe"),
    choice("colour", "Colour", "Farbe"),
    choice("width", "Width", "Breite"),
    choice("height", "Height", "Höhe"),
    choice("length", "Length", "Länge"),
    choice("section", "Section", "Querschnitt"),
    choice("storey", "Storey", "Geschoss"),
    choice("construction", "Construction", "Konstruktion"),
    choice("assembly", "Assembly", "Baugruppe"),
    choice("number", "Number", "Nummer"),
    choice("bought", "Bought", "Kaufteil"),
    choice("auxiliary", "Auxiliary", "Hilfsholz"),
];

static KINDS: [Choice; 5] = [
    choice("timber", "Timber", "Holz"),
    choice("round", "Round timber", "Rundholz"),
    choice("panel", "Panel", "Platte"),
    choice("steel", "Steel", "Stahl"),
    choice("body", "Body", "Körper"),
];

fn measure(key: &str) -> bool {
    matches!(key, "width" | "height" | "length")
}
fn folded(word: &str) -> String {
    word.trim().to_lowercase()
}
fn tenth(mm: f64) -> f64 {
    (mm * 10.).round() / 10.
}

pub(crate) fn text_value<'a>(key: &str, a: &'a frato_timber::Attributes) -> Option<&'a str> {
    match key {
        "material" => Some(&a.material),
        "storey" => Some(&a.storey),
        "name" => Some(&a.name),
        "group" => Some(&a.group),
        "subgroup" => Some(&a.subgroup),
        _ => None,
    }
}

static BY: [Choice; 6] = [
    choice("kind", "Kind", "Art"),
    choice("storey", "Storey", "Geschoss"),
    choice("group", "Group", "Gruppe"),
    choice("name", "Name", "Name"),
    choice("material", "Material", "Material"),
    choice("assembly", "Assembly", "Baugruppe"),
];

pub(crate) const BY_VALUE: ParamSpec = p(
    "by",
    "By what (with a value)",
    "Wonach (mit einem Wert)",
    ParamKind::Choice(&BY),
    Fallback::Optional,
);

pub(crate) const VALUE: ParamSpec = p(
    "value",
    "Value, for example C24; empty for elements that have none",
    "Wert, zum Beispiel C24; leer für Hölzer, die keinen haben",
    ParamKind::Text,
    Fallback::Optional,
);

fn kind_of(element: &Element) -> ElementKind {
    match &element.kind {
        Kind::Beam {
            section: Section::Rect { .. },
            ..
        } => ElementKind::Beam,
        Kind::Beam {
            section: Section::Round { .. },
            ..
        } => ElementKind::RoundBeam,
        Kind::Panel { .. } => ElementKind::Panel,
        Kind::Body(body) if body.profile.is_some() => ElementKind::SteelBeam,
        Kind::Body(_) => ElementKind::Body,
    }
}

/// The older show command counts steel as a body, not as a separate kind.
fn names_of(element: &Element) -> [&'static str; 3] {
    match kind_of(element) {
        ElementKind::Beam => ["beam", "beam", "balken"],
        ElementKind::RoundBeam => ["round", "round timber", "rundholz"],
        ElementKind::Panel => ["panel", "panel", "platte"],
        ElementKind::SteelBeam | ElementKind::Body => ["body", "body", "körper"],
    }
}

/// Stock along local X, Y, Z. The bounds for touching are a separate question.
fn stock(element: &Element) -> DVec3 {
    match &element.kind {
        Kind::Beam { section, length } => DVec3::new(*length, section.width(), section.height()),
        Kind::Panel { outline, thickness } => {
            let (length, width) = panel_extent(outline);
            DVec3::new(length, width, *thickness)
        }
        Kind::Body(body) => body.size(),
    }
}

impl Session {
    /// The elements that `by` and `value` mean, or `None` if the command got neither.
    pub(crate) fn with_value(
        &self,
        args: &Args,
    ) -> Result<Option<BTreeSet<ElementId>>, CommandError> {
        let (by, value) = match (args.choice("by"), args.text("value")) {
            (Some(by), Some(value)) => (by, value),
            (None, None) => return Ok(None),
            (Some(_), None) => {
                return Err(bad(
                    "value",
                    "says which elements are meant, for example C24 for a material",
                    "Es fehlt der Wert, zum Beispiel C24 bei einem Material",
                ));
            }
            (None, Some(_)) => {
                return Err(bad(
                    "by",
                    "says what the value is, for example material",
                    "Es fehlt, wonach gesucht wird, zum Beispiel Material",
                ));
            }
        };
        let doc = self.history.state();
        let (owner, parent) = match by {
            "assembly" => doc.assemblies.owners(),
            _ => (BTreeMap::new(), BTreeMap::new()),
        };
        let has = |id: ElementId, element: &Element| match by {
            "kind" => names_of(element).iter().any(|name| is_same(name, value)),
            "assembly" if value.trim().is_empty() => !owner.contains_key(&id),
            _ => {
                let own = &element.attributes;
                views::matches(by, value, id, own, &doc.assemblies, &owner, &parent)
            }
        };
        let found = doc.model.elements().filter(|(id, own)| has(*id, own));
        let found: BTreeSet<ElementId> = found.map(|(id, _)| id).collect();
        if found.is_empty() {
            let value = shorten(value.trim());
            return Err(bad(
                "value",
                format!("no element has the value “{value}” there"),
                format!("Den Wert „{value}“ hat dort kein Holz"),
            ));
        }
        Ok(Some(found))
    }
}

/// What one element is, for comparing.
pub(crate) struct Profile {
    kind: ElementKind,
    material: String,
    /// The one it is seen in.
    colour: [u8; 3],
    name: String,
    group: String,
    subgroup: String,
    comment: String,
    storey: String,
    /// Of a steel beam.
    steel: Option<SteelProfile>,
    /// Width and height, or diameter twice, or panel width and thickness.
    section: (f64, f64),
    length: f64,
    number: Option<u32>,
    key: Option<Key>,
    pub(crate) joints: BTreeSet<(&'static str, bool)>,
    /// The assembly that holds it, the innermost one.
    pub(crate) assembly: Option<u64>,
    /// The value of the own field that is asked for.
    pub(crate) field: Option<String>,
    /// Corners of the box around the element in the world.
    low: DVec3,
    high: DVec3,
}

/// The box around an element in the world: lowest and highest corner.
pub(crate) fn world_box(element: &Element) -> (DVec3, DVec3) {
    // Stock sizes lose the offset of a panel's outline from the frame origin.
    element
        .bounds()
        .map_or((DVec3::splat(f64::MAX), DVec3::splat(f64::MIN)), |bounds| {
            (bounds.min, bounds.max)
        })
}

impl Profile {
    pub(crate) fn of(
        element: &Element,
        colour: [u8; 3],
        number: Option<u32>,
        key: Option<Key>,
    ) -> Self {
        let size = stock(element);
        let kind = kind_of(element);
        let length = size.x;
        let section = (size.y, size.z);
        let (low, high) = world_box(element);
        let a = &element.attributes;
        Self {
            kind,
            material: a.material.clone(),
            colour,
            name: a.name.clone(),
            group: a.group.clone(),
            subgroup: a.subgroup.clone(),
            comment: a.comment.clone(),
            storey: a.storey.clone(),
            steel: element.profile(),
            section,
            length,
            number,
            key,
            joints: BTreeSet::new(),
            assembly: None,
            field: None,
            low,
            high,
        }
    }

    pub(crate) fn alike(&self, other: &Self, by: &[&str]) -> bool {
        const TOLERANCE: f64 = 0.1;
        by.iter().all(|criterion| match *criterion {
            "kind" => self.kind == other.kind,
            "material" => is_same(&self.material, &other.material),
            "colour" => self.colour == other.colour,
            "name" => is_same(&self.name, &other.name),
            "group" => is_same(&self.group, &other.group),
            "subgroup" => is_same(&self.subgroup, &other.subgroup),
            "comment" => is_same(&self.comment, &other.comment),
            "storey" => is_same(&self.storey, &other.storey),
            "section" => {
                (self.kind == ElementKind::RoundBeam) == (other.kind == ElementKind::RoundBeam)
                    && self.steel.map(|own| own.to_string())
                        == other.steel.map(|own| own.to_string())
                    && (self.section.0 - other.section.0).abs() < TOLERANCE
                    && (self.section.1 - other.section.1).abs() < TOLERANCE
            }
            "width" => (self.section.0 - other.section.0).abs() < TOLERANCE,
            "height" => (self.section.1 - other.section.1).abs() < TOLERANCE,
            "joints" => self.joints == other.joints,
            "assembly" => self.assembly.is_some() && self.assembly == other.assembly,
            "length" => (self.length - other.length).abs() < TOLERANCE,
            "number" => self.number.is_some() && self.number == other.number,
            "equal_part" => self.key.is_some() && self.key == other.key,
            "touching" => {
                self.low.cmple(other.high + DVec3::splat(0.01)).all()
                    && other.low.cmple(self.high + DVec3::splat(0.01)).all()
            }
            _ => false,
        })
    }
}

/// Resolve each alternative against the whole visible column before combining columns.
struct Test<'a> {
    column: &'a Column,
    accepted: Vec<bool>,
}

impl Column {
    fn absent(&self, term: &Term) -> Message {
        let (en, de) = if term.spelling.is_empty() {
            ("No value".into(), "Ohne Wert".into())
        } else {
            let word = shorten(&term.spelling);
            (word.clone(), word)
        };
        let mut message = Message::new(
            format!(
                "No visible part has the value “{en}” for “{}”.",
                shorten(&self.title.en)
            ),
            format!(
                "Kein sichtbares Teil hat für „{}“ den Wert „{de}“.",
                shorten(&self.title.de)
            ),
        );
        if let Some((bin, word)) = &term.hint
            && self.keys.contains_key(bin)
        {
            let word = shorten(word);
            message
                .en
                .push_str(&format!(" For {} write '{word}'.", word.replace(',', ".")));
            message
                .de
                .push_str(&format!(" Für {word} schreiben: '{word}'."));
        }
        message
    }

    fn test(&self, terms: &[Term]) -> Result<Test<'_>, Message> {
        let mut accepted = vec![false; self.rows.len()];
        for term in terms {
            if let Some((low, high)) = term.range {
                // Resolve the interval once to the same value codes as individual ticks.
                // A displayed size must always work as either inclusive bound.
                let bounds = tenth(low)..=tenth(high);
                let mut found = false;
                for (row, accept) in self.rows.iter().zip(&mut accepted) {
                    if row.key.as_f64().is_some_and(|n| bounds.contains(&n)) {
                        *accept = true;
                        found = true;
                    }
                }
                if !found {
                    return Err(self.absent(term));
                }
            } else {
                let codes = self.keys.get(&term.key).ok_or_else(|| self.absent(term))?;
                for code in codes {
                    if let Some(slot) = accepted.get_mut(*code) {
                        *slot = true
                    }
                }
            }
        }
        Ok(Test {
            column: self,
            accepted,
        })
    }

    fn list(&self, counts: &[usize]) -> Vec<SelectionValue> {
        self.order
            .iter()
            .filter_map(|&i| {
                let mut row = self.rows.get(i)?.clone();
                row.count = counts.get(i).copied().unwrap_or_default();
                Some(row)
            })
            .collect()
    }
}

impl Test<'_> {
    fn passes(&self, index: usize) -> bool {
        self.column
            .at(index)
            .any(|code| self.accepted.get(code) == Some(&true))
    }
}

#[derive(Default, Clone, Copy)]
struct Unit {
    chosen: bool,
    targeted: bool,
    matched: bool,
}

impl Columns {
    fn evaluate(
        &self,
        rounds: &[Round],
        direct: Option<(&str, &BTreeSet<ElementId>)>,
        active: &str,
    ) -> Result<SelectionPreview, Message> {
        let mut preview = SelectionPreview::default();
        let mut selected: Vec<bool> = self
            .all
            .iter()
            .map(|(id, _)| direct.is_some_and(|(_, s)| s.contains(id)))
            .collect();
        for (i, round) in rounds.iter().enumerate() {
            let how = direct.map_or(round.how.as_str(), |(mode, _)| mode);
            let restrict = matches!(how, "narrow" | "remove");
            let mut tests = Vec::new();
            for (key, clause) in &round.clauses {
                let col = self.by.get(key).ok_or_else(|| unknown(&clause.spelling))?;
                tests.push((key.as_str(), col.test(&clause.terms)?));
            }
            let mut units = vec![Unit::default(); self.all.len()];
            if restrict {
                for ((_, unit), &chosen) in self.all.iter().zip(&selected) {
                    if chosen && let Some(u) = units.get_mut(*unit) {
                        u.chosen = true
                    }
                }
            }
            let facet = self.by.get(active).filter(|_| i + 1 == rounds.len());
            let mut counts = vec![0; facet.map_or(0, |f| f.rows.len())];
            let scoped = round.clauses.contains_key("kind");
            for (index, &unit) in self.units.iter().enumerate() {
                let Some(u) = units.get_mut(unit) else {
                    continue;
                };
                if restrict && !u.chosen {
                    continue;
                }
                let mut matches = true;
                let mut counts_here = true;
                for (key, test) in &tests {
                    let pass = test.passes(index);
                    if *key == "kind" && pass {
                        u.targeted = true
                    }
                    matches &= pass;
                    counts_here &= pass || *key == active;
                }
                u.matched |= matches;
                if counts_here && let Some(f) = facet {
                    for code in f.at(index) {
                        if let Some(count) = counts.get_mut(code) {
                            *count += 1
                        }
                    }
                }
            }
            if let Some(f) = facet {
                preview.values = f.list(&counts)
            }
            if round.clauses.is_empty() {
                continue;
            }
            // Intersect and subtract at leaf level. Never complete a partial selection here.
            for ((_, unit), chosen) in self.all.iter().zip(&mut selected) {
                let Some(u) = units.get(*unit) else { continue };
                *chosen = match how {
                    "add" => *chosen || u.matched,
                    "remove" => *chosen && !u.matched,
                    "narrow" => *chosen && (u.matched || scoped && !u.targeted),
                    _ => u.matched,
                }
            }
        }
        preview.selected = self
            .all
            .iter()
            .zip(selected)
            .filter_map(|((id, _), yes)| yes.then_some(id.0))
            .collect();
        Ok(preview)
    }
}

impl Session {
    fn with_columns<T>(&self, query: impl FnOnce(&Columns) -> T) -> T {
        let Ok(mut cache) = self.selection_columns.try_borrow_mut() else {
            return query(&Columns::fill(self));
        };
        if cache.as_ref().is_some_and(|c| !c.current(self)) {
            *cache = None
        }
        query(cache.get_or_insert_with(|| Columns::fill(self)))
    }

    pub(crate) fn preview_rounds(&self, draft: &Value, active: &str) -> SelectionPreview {
        self.with_columns(|cols| {
            let answer = filter::structured(draft, true)
                .and_then(|rounds| cols.evaluate(&rounds, None, active));
            let mut preview = answer.unwrap_or_else(|message| SelectionPreview {
                refusal: Some(message),
                values: cols.by.get(active).map(|c| c.list(&[])).unwrap_or_default(),
                ..SelectionPreview::default()
            });
            preview.attributes = cols.attributes.clone();
            preview
        })
    }

    pub(crate) fn select_by_value(
        &self,
        args: &Args,
        mode: &str,
    ) -> Result<BTreeSet<ElementId>, CommandError> {
        let structured = args.given("rounds");
        let name = if structured { "rounds" } else { "filter" };
        let error = |message| CommandError::BadParameter {
            name: name.into(),
            message,
        };
        if mode == "narrow" && !args.given("filter") && !structured {
            return Err(error(Message::new(
                "Use “narrow” with a filter.",
                "Für „nur davon“ fehlt die Angabe „nach“.",
            )));
        }
        if ["elements", "storey", "name"]
            .iter()
            .any(|key| args.given(key))
            || structured && (args.given("filter") || args.given("mode"))
            || !matches!(mode, "replace" | "add" | "remove" | "narrow")
        {
            return Err(error(invalid()));
        }
        let rounds = args.rounds(name).ok_or_else(|| error(invalid()))?;
        let direct = (!structured).then_some((mode, &*self.selection));
        let result = self
            .with_columns(|cols| cols.evaluate(rounds, direct, ""))
            .map_err(error)?;
        Ok(result.selected.into_iter().map(ElementId).collect())
    }
}
