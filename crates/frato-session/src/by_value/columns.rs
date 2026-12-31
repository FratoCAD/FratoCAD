//! One value number per visible leaf. A field in an old drawing can have just
//! one entry among thousands of leaves; do not make a dense rectangle of those.
use std::collections::{BTreeMap, HashMap};

use frato_command::{
    ElementKind, Language, Message, SelectionAttribute, SelectionValue, Text, colour,
};
use frato_timber::{ElementId, Role};
use serde_json::Value;

use super::{ATTRIBUTES, KINDS, Session, folded, kind_of, measure, stock, tenth, text_value};
use crate::doc::PRODUCTION;
use crate::storey_names::storeys;

// Primary rank, folded text, numeric tie-breakers. For non-negative measures
// the order of the bit patterns is the numerical order.
type Order = (u64, String, u64, u32);

#[derive(Default)]
pub(super) struct Column {
    pub title: MessageTitle,
    pub keys: HashMap<String, Vec<usize>>,
    pub rows: Vec<SelectionValue>,
    pub order: Vec<usize>,
    sorting: Vec<Order>,
    codes: Vec<usize>,
    // Extra enclosing assemblies, or the sparse entries of an own field.
    others: HashMap<usize, Vec<usize>>,
}

// Keep both names for the refusal, whatever the language of the list.
#[derive(Default)]
pub(super) struct MessageTitle {
    pub en: String,
    pub de: String,
}

impl Column {
    fn new(title: Message) -> Self {
        Self {
            title: MessageTitle {
                en: title.en,
                de: title.de,
            },
            ..Self::default()
        }
    }

    pub fn at(&self, index: usize) -> impl Iterator<Item = usize> + '_ {
        let other = if self.others.is_empty() {
            None
        } else {
            self.others.get(&index)
        };
        let first = self.codes.get(index).copied().or_else(|| {
            if other.is_none() {
                self.keys.get("")?.first().copied()
            } else {
                None
            }
        });
        first
            .into_iter()
            .chain(other.into_iter().flatten().copied())
    }

    fn intern(
        &mut self,
        key: String,
        value: Value,
        label: String,
        order: Order,
        rgb: Option<[u8; 3]>,
    ) -> usize {
        if let Some(code) = self.keys.get(&key).and_then(|v| v.first()) {
            return *code;
        }
        let code = self.rows.len();
        self.keys.insert(key, vec![code]);
        self.rows.push(SelectionValue {
            key: value,
            label,
            colour: rgb,
            count: 0,
        });
        self.sorting.push(order);
        code
    }

    fn missing(&mut self, language: Language) -> usize {
        let label = Text::new("No value", "Ohne Wert").get(language);
        self.intern(
            String::new(),
            Value::Null,
            label.into(),
            (u64::MAX, String::new(), 0, 0),
            None,
        )
    }

    fn text(&mut self, word: &str, rank: u64, language: Language) -> usize {
        let word = word.trim();
        if word.is_empty() {
            return self.missing(language);
        }
        let key = folded(word);
        self.intern(
            key.clone(),
            word.into(),
            word.into(),
            (rank, key, 0, 0),
            None,
        )
    }

    fn named(&mut self, token: String, caption: &str, order: Order, aliases: &[&str]) -> usize {
        if let Some(code) = self.keys.get(&token).and_then(|v| v.first()) {
            return *code;
        }
        let label = format!("{} {token}", caption.trim());
        let code = self.intern(
            token.clone(),
            token.into(),
            label.trim().into(),
            order,
            None,
        );
        for alias in aliases {
            let alias = folded(alias);
            if !alias.is_empty() && !alias.starts_with('#') {
                self.keys.entry(alias).or_default().push(code);
            }
        }
        code
    }

    fn finish(&mut self, visible: usize, language: Language) {
        if self.codes.is_empty() && self.others.len() < visible {
            self.missing(language);
        }
        self.order = (0..self.rows.len()).collect();
        let sorting = &self.sorting;
        self.order.sort_by_key(|i| sorting.get(*i));
        self.sorting = Vec::new();
    }

    fn attribute(&self, key: &str, lang: Language) -> Option<SelectionAttribute> {
        if self.rows.iter().all(|v| v.key.is_null()) {
            return None;
        }
        let label = match lang {
            Language::English => &self.title.en,
            Language::German => &self.title.de,
        };
        Some(SelectionAttribute {
            key: key.into(),
            label: label.clone(),
            measure: measure(key),
        })
    }
}

pub(crate) struct Columns {
    stamp: (u64, bool, Language),
    pub(super) by: BTreeMap<String, Column>,
    pub(super) attributes: Vec<SelectionAttribute>,
    /// All leaves in drawing order and their unit numbers, then the units of visible leaves only.
    pub(super) all: Vec<(ElementId, usize)>,
    pub(super) units: Vec<usize>,
}

fn stamp(session: &Session) -> (u64, bool, Language) {
    (
        session.selection_content(),
        session.join_mode(),
        session.spoken.unwrap_or_default(),
    )
}

impl Columns {
    pub(super) fn current(&self, session: &Session) -> bool {
        self.stamp == stamp(session)
    }

    pub(super) fn fill(session: &Session) -> Self {
        let stamp = stamp(session);
        let (_, joined, lang) = stamp;
        let doc = session.history.state();
        let mut by: BTreeMap<String, Column> = ATTRIBUTES
            .iter()
            .map(|a| {
                (
                    a.key.into(),
                    Column::new(Message::new(a.label.en, a.label.de)),
                )
            })
            .collect();
        let mut fields = BTreeMap::new();
        let mut field = |key: &str| {
            fields
                .entry(format!("field.{key}"))
                .or_insert_with(|| Column::new(doc.names.field_title(key)));
        };
        for def in doc.names.fields() {
            field(&def.key)
        }
        for (_, element) in doc.model.elements() {
            for key in element.attributes.user.keys() {
                field(key)
            }
        }

        let (owner, parent) = doc.assemblies.owners();
        let constructions = doc.constructions.owners();
        let recipes: HashMap<_, _> = doc
            .constructions
            .iter()
            .map(|c| (c.id, &c.recipe))
            .collect();
        let bought = doc.bought();
        let mut resolver = doc.names.resolver();
        let mut levels = HashMap::new();
        let mut rank = 0;
        let mut previous = None;
        for (i, (name, z)) in storeys(doc).into_iter().enumerate() {
            if previous != Some(z) {
                rank = i as u64;
                previous = Some(z);
            }
            levels.entry(folded(&name)).or_insert(rank);
        }
        let mut all = Vec::new();
        let mut units = Vec::new();
        let mut groups = HashMap::new();
        for (id, element) in doc.model.elements() {
            let mut unit = all.len();
            if joined && let Some(top) = doc.assemblies.top_joined(id, &owner, &parent) {
                unit = *groups.entry(top).or_insert(unit);
            }
            all.push((id, unit));
            if session.visibility.is_hidden(id) {
                continue;
            }
            let index = units.len();
            units.push(unit);
            let a = &element.attributes;
            let colour = resolver.seen_colour(a, &session.materials);
            let kind = kind_of(element);
            let size = stock(element);
            for (key, col) in &mut by {
                let key = key.as_str();
                let code = match key {
                    "kind" => {
                        let rank = match kind {
                            ElementKind::Beam => 0,
                            ElementKind::RoundBeam => 1,
                            ElementKind::Panel => 2,
                            ElementKind::SteelBeam => 3,
                            ElementKind::Body => 4,
                        };
                        let Some(kind) = KINDS.get(rank) else {
                            continue;
                        };
                        col.intern(
                            kind.key.into(),
                            kind.key.into(),
                            kind.label.get(lang).into(),
                            (rank as u64, String::new(), 0, 0),
                            None,
                        )
                    }
                    "colour" => {
                        let hex = colour::to_hex(colour);
                        let label = colour::name_of(colour)
                            .map_or_else(|| hex.clone(), |t| t.get(lang).into());
                        col.intern(
                            hex.clone(),
                            hex.clone().into(),
                            label,
                            (0, hex, 0, 0),
                            Some(colour),
                        )
                    }
                    "width" | "height" | "length" => {
                        let raw = match key {
                            "width" => size.y,
                            "height" => size.z,
                            _ => size.x,
                        };
                        let n = tenth(raw);
                        let label = format!("{n} mm");
                        let label = if lang == Language::German {
                            label.replace('.', ",")
                        } else {
                            label
                        };
                        col.intern(
                            n.to_string(),
                            n.into(),
                            label,
                            (n.to_bits(), String::new(), 0, 0),
                            None,
                        )
                    }
                    "section" => {
                        if let Some(steel) = element.profile() {
                            col.text(&steel.to_string(), u64::MAX - 1, lang)
                        } else {
                            let (w, h) = (tenth(size.y), tenth(size.z));
                            let (key, order) = if kind == ElementKind::RoundBeam {
                                (
                                    format!("d{w}"),
                                    (u64::MAX - 2, String::new(), w.to_bits(), 0),
                                )
                            } else {
                                (
                                    format!("{w}x{h}"),
                                    (w.to_bits(), String::new(), h.to_bits(), 0),
                                )
                            };
                            col.intern(key.clone(), key.clone().into(), key, order, None)
                        }
                    }
                    "number" => match doc.number(PRODUCTION, id) {
                        Some(n) => col.intern(
                            n.to_string(),
                            n.into(),
                            n.to_string(),
                            (u64::from(n), String::new(), 0, 0),
                            None,
                        ),
                        None => col.missing(lang),
                    },
                    "bought" | "auxiliary" => {
                        let yes = if key == "bought" {
                            bought.contains(&id)
                        } else {
                            !bought.contains(&id) && doc.role(element) == Role::Auxiliary
                        };
                        let label = if yes {
                            Text::new("Yes", "Ja")
                        } else {
                            Text::new("No", "Nein")
                        };
                        col.intern(
                            yes.to_string(),
                            yes.into(),
                            label.get(lang).into(),
                            (u64::from(yes), String::new(), 0, 0),
                            None,
                        )
                    }
                    "construction" => {
                        if let Some(&(c, u)) = constructions.get(&id)
                            && let Some(recipe) = recipes.get(&c)
                        {
                            let name = recipe.unit_name(u);
                            let label = name.get(lang);
                            col.named(
                                format!("#{c}/{u}"),
                                label,
                                (0, folded(label), c, u),
                                &[&name.en, &name.de],
                            )
                        } else {
                            col.missing(lang)
                        }
                    }
                    "assembly" => {
                        let mut first = None;
                        for up in doc.assemblies.ancestors(id, &owner, &parent) {
                            let Some(assembly) = doc.assemblies.get(up) else {
                                continue;
                            };
                            let number = assembly.label().unwrap_or_default();
                            let name = assembly.name.trim();
                            let code = col.named(
                                format!("#{up}"),
                                &format!("{name} {number}"),
                                (0, folded(name), up, 0),
                                &[name, &number],
                            );
                            if first.is_none() {
                                first = Some(code)
                            } else {
                                col.others.entry(index).or_default().push(code)
                            }
                        }
                        first.unwrap_or_else(|| col.missing(lang))
                    }
                    _ => {
                        let word = text_value(key, a).unwrap_or_default();
                        let level = if key == "storey" {
                            levels.get(&folded(word)).copied().unwrap_or_default()
                        } else {
                            0
                        };
                        col.text(word, level, lang)
                    }
                };
                col.codes.push(code);
            }
            if !fields.is_empty() {
                for (key, value) in doc.own_values(id, element) {
                    if !value.trim().is_empty()
                        && let Some(col) = fields.get_mut(&format!("field.{key}"))
                    {
                        let code = col.text(&value, 0, lang);
                        col.others.insert(index, vec![code]);
                    }
                }
            }
        }
        for col in by.values_mut().chain(fields.values_mut()) {
            col.finish(units.len(), lang)
        }
        let mut own: Vec<_> = fields
            .iter()
            .filter_map(|(key, c)| c.attribute(key, lang))
            .collect();
        own.sort_by_cached_key(|a| (folded(&a.label), a.key.clone()));
        let mut attributes = Vec::new();
        for attr in &ATTRIBUTES {
            if attr.key == "bought" {
                attributes.append(&mut own)
            }
            if let Some(a) = by.get(attr.key).and_then(|c| c.attribute(attr.key, lang)) {
                attributes.push(a)
            }
        }
        by.append(&mut fields);
        Self {
            stamp,
            by,
            attributes,
            all,
            units,
        }
    }
}

#[cfg(all(test, feature = "kernel"))]
#[test]
fn arriving_solids_keep_the_selection_columns() {
    use frato_command::CommandHost;
    use serde_json::json;
    use std::sync::Arc;
    let mut session = Session::new(Arc::new(crate::KernelGeometry));
    assert!(
        session
            .execute(
                "beam.create",
                &json!({"start":[0,0,0],"end":[3000,0,0],"width":60,"height":160})
            )
            .is_ok()
    );
    let draft = json!({"items":[{"how":"add","where":{"width":[60]}}]});
    let preview = session.selection_preview(&draft, "width");
    assert_eq!(preview.selected, [1]);
    let before = session.scene_revision();
    session.wait_idle();
    assert!(session.scene_revision() > before);
    assert!(
        session
            .selection_columns
            .borrow()
            .as_ref()
            .is_some_and(|cols| cols.current(&session))
    );
}
