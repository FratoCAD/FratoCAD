//! Names that carry settings, own fields, and oversize ("Übermaß").
//!
//! In timber work the name of a part says how it is treated: a "Sparren" is a rafter in IFC, goes
//! into the production list and is bought 50 mm longer. The table of names holds that, one row per
//! name or pattern (`*` stands for any text). It is part of the document, undone and saved with it.
//!
//! Nothing is written into the parts: a row is looked up whenever a list, an IFC file or the
//! element list needs it, so setting a name on a part, or a row for a name, takes effect at once.
//!
//! **Which row counts.** The user's rows come before the built-in ones. Among the rows that fit a
//! name, an exact name beats a pattern, a pattern with more fixed letters beats one with fewer,
//! and the earlier row beats the later one. The best row decides everything it sets, oversize
//! included; only the IFC class falls back to the built-in table if the user's row leaves it open.
//!
//! The same file holds the titles of the drawing's own fields (`field.set`) and the oversize of
//! single parts (`name.oversize`), which beats every row.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use frato_command::{
    Choice, CommandError, CommandGroup, CommandSpec, Fallback, FieldView, Message, NameView,
    ObjectRef, Outcome, ParamKind, colour,
};
use frato_io_ifc::IfcClass;
use frato_lists::{
    ColumnField, ColumnSpec, Direction, OversizeRule, OversizeRules, RuleMatch, glob,
};
use frato_materials::Materials;
use frato_timber::{Attributes, ElementId, MAX_DIMENSION, ModelError, Role};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::commands::{colour_of, model_error, refused};
use crate::doc::{lenient, listed};
use crate::element_labels::Labels;
use crate::filled_fields;
use crate::modules::Module;
use crate::params::{Args, bad, need, shorten};
use crate::session::Session;
use crate::sheathing_view::ShowRows;
use crate::specs::{ELEMENTS, choice, p, spec, t};

/// Most rows in the table of names.
pub(crate) const MAX_ROWS: usize = 500;
/// Most own fields.
pub(crate) const MAX_FIELDS: usize = 999;
/// Most parts with an oversize of their own.
const MAX_PARTS: usize = 100_000;
/// Most allowed or offered values of a field.
const MAX_VALUES: usize = 200;
/// The name of this setting in the file.
const SHOW_ROWS: &str = "sheathing";
/// Longest pattern, key, title or value, in characters.
const MAX_TEXT: usize = 80;

pub(crate) static MODULE: Module = Module {
    specs: SPECS,
    run: |session, id, args| match id {
        "name.set" => session.name_set(args),
        "name.delete" => session.name_delete(args),
        "name.oversize" => session.name_oversize(args),
        "field.set" => session.field_set(args),
        "field.delete" => session.field_delete(args),
        "field.value" => session.field_value(args),
        _ => Err(CommandError::Unknown(id.to_owned())),
    },
    available: |session, id, _| match id {
        "name.oversize" => session.need_elements(),
        _ => Ok(()),
    },
};

static ROLES: [Choice; 2] = [
    choice(
        "production",
        "Production (in the lists)",
        "Produktion (in den Listen)",
    ),
    choice(
        "auxiliary",
        "Auxiliary, not made",
        "Hilfsholz, nicht zum Abbund",
    ),
];

static IFC: [Choice; 6] = [
    choice(
        "auto",
        "By direction (column, beam or member)",
        "Nach Richtung (Stütze, Balken oder Stab)",
    ),
    choice("beam", "Beam", "Balken"),
    choice("column", "Column", "Stütze"),
    choice("member", "Member (rafter, brace)", "Stab (Sparren, Strebe)"),
    choice("plate", "Plate", "Platte"),
    choice("covering", "Covering (boarding)", "Belag (Schalung)"),
];

/// The lists a name can be kept out of.
static LISTS: [Choice; 5] = [
    choice("production", "Production list", "Produktionsliste"),
    choice("order", "Order list", "Bestellliste"),
    choice("sheets", "Panel list", "Plattenliste"),
    choice("material", "Material summary", "Materialzusammenstellung"),
    choice("cutting", "Cutting plan", "Zuschnittplan"),
];

static KINDS: [Choice; 2] = [
    choice("text", "Text", "Text"),
    choice("number", "Number", "Zahl"),
];

const PATTERN: frato_command::ParamSpec = p(
    "pattern",
    "Name or pattern (* stands for any text)",
    "Name oder Muster (* steht für beliebigen Text)",
    ParamKind::Text,
    Fallback::Required,
);

const ADD_LENGTH: frato_command::ParamSpec = p(
    "add_length",
    "Oversize in length",
    "Übermaß in der Länge",
    ParamKind::Length,
    Fallback::Optional,
);
const ADD_WIDTH: frato_command::ParamSpec = p(
    "add_width",
    "Oversize in width",
    "Übermaß in der Breite",
    ParamKind::Length,
    Fallback::Optional,
);
const ADD_HEIGHT: frato_command::ParamSpec = p(
    "add_height",
    "Oversize in height",
    "Übermaß in der Höhe",
    ParamKind::Length,
    Fallback::Optional,
);
const ROUND_TO: frato_command::ParamSpec = p(
    "round_to",
    "Round the length up to a multiple of",
    "Länge aufrunden auf ein Vielfaches von",
    ParamKind::Length,
    Fallback::Optional,
);

static SPECS: &[CommandSpec] = &[
    spec(
        "name.set",
        t("namerow", "namenzeile"),
        t("Settings of a name", "Einstellungen eines Namens"),
        t(
            "Says how parts of this name are treated: in production or auxiliary, which IFC class, in which lists, colour, oversize and rounding. A row for the same name is replaced; parts are not touched.",
            "Legt fest, wie Hölzer dieses Namens behandelt werden: Produktion oder Hilfsholz, IFC-Klasse, in welchen Listen, Farbe, Übermaß und Aufrunden. Eine Zeile für denselben Namen wird ersetzt; die Hölzer selbst bleiben unberührt.",
        ),
        CommandGroup::List,
        None,
        &[
            PATTERN,
            p(
                "role",
                "Role",
                "Rolle",
                ParamKind::Choice(&ROLES),
                Fallback::Optional,
            ),
            p(
                "ifc",
                "IFC class",
                "IFC-Klasse",
                ParamKind::Choice(&IFC),
                Fallback::Optional,
            ),
            p(
                "lists",
                "Appears in these lists only",
                "Erscheint nur in diesen Listen",
                ParamKind::Choices(&LISTS),
                Fallback::Optional,
            ),
            p(
                "colour",
                "Colour, like red or #a0522d",
                "Farbe, zum Beispiel Rot oder #a0522d",
                ParamKind::Text,
                Fallback::Optional,
            ),
            ADD_LENGTH,
            ADD_WIDTH,
            ADD_HEIGHT,
            ROUND_TO,
        ],
    ),
    spec(
        "name.delete",
        t("namedrop", "namenzeilelöschen"),
        t(
            "Delete settings of a name",
            "Einstellungen eines Namens löschen",
        ),
        t(
            "Deletes the row of your own for this name. The built-in rows stay; the parts are not touched.",
            "Löscht die eigene Zeile für diesen Namen. Die eingebauten Zeilen bleiben; die Hölzer bleiben unberührt.",
        ),
        CommandGroup::List,
        None,
        &[PATTERN],
    ),
    spec(
        "name.oversize",
        t("oversize", "übermaß"),
        t("Oversize of parts", "Übermaß an Hölzern"),
        t(
            "Gives the chosen parts an oversize of their own for the order list and the cutting plan, which beats the one of their name. The parts themselves keep their size.",
            "Gibt den gewählten Hölzern ein eigenes Übermaß für Bestellliste und Zuschnittplan, das vor dem ihres Namens gilt. Die Hölzer behalten ihre Maße.",
        ),
        CommandGroup::List,
        None,
        &[
            ELEMENTS,
            ADD_LENGTH,
            ADD_WIDTH,
            ADD_HEIGHT,
            ROUND_TO,
            p(
                "clear",
                "Take the oversize of their own away",
                "Eigenes Übermaß wieder entfernen",
                ParamKind::Flag,
                Fallback::Flag(false),
            ),
        ],
    ),
    spec(
        "field.set",
        t("field", "feld"),
        t("Own field", "Eigenes Feld"),
        t(
            "Gives an own attribute a title in both languages, a kind and, if wanted, the values it may take. The values already used in the drawing are offered as choices; the field gets a column in the lists. With `fill` it fills itself from other data of each part, like `{material} {width}x{height}`, and nobody types a value. Words: name, group, subgroup, storey, material, comment, width, height, number, order_number and keys of own fields.",
            "Gibt einem eigenen Merkmal einen Titel in beiden Sprachen, eine Art und auf Wunsch die erlaubten Werte. Die in der Zeichnung schon benutzten Werte werden zur Auswahl angeboten; das Feld bekommt eine Spalte in den Listen. Mit `fill` füllt es sich aus anderen Angaben des Holzes, zum Beispiel `{material} {breite}x{höhe}`, und niemand tippt einen Wert. Wörter: name, gruppe, untergruppe, geschoss, material, bemerkung, breite, höhe, nummer, bestellnummer und Schlüssel eigener Felder.",
        ),
        CommandGroup::List,
        None,
        &[
            p(
                "key",
                "Key of the attribute",
                "Schlüssel des Merkmals",
                ParamKind::Text,
                Fallback::Required,
            ),
            p(
                "title_en",
                "Title in English",
                "Titel auf Englisch",
                ParamKind::Text,
                Fallback::Optional,
            ),
            p(
                "title_de",
                "Title in German",
                "Titel auf Deutsch",
                ParamKind::Text,
                Fallback::Optional,
            ),
            p(
                "kind",
                "Kind",
                "Art",
                ParamKind::Choice(&KINDS),
                Fallback::Text("text"),
            ),
            p(
                "values",
                "Allowed values, separated by ;",
                "Erlaubte Werte, getrennt durch ;",
                ParamKind::Text,
                Fallback::Optional,
            ),
            p(
                "fill",
                "Fills itself from, like {material} {width}x{height}",
                "Füllt sich aus, zum Beispiel {material} {breite}x{höhe}",
                ParamKind::Text,
                Fallback::Optional,
            ),
        ],
    ),
    spec(
        "field.value",
        t("fieldvalue", "feldwert"),
        t("Value of an own field", "Wert eines eigenen Feldes"),
        t(
            "Sets an own field on the chosen parts, or takes it away if no value is given. A field with a list of values takes only those; a number field only numbers.",
            "Setzt ein eigenes Feld an den gewählten Hölzern oder entfernt es, wenn kein Wert angegeben ist. Ein Feld mit Werteliste nimmt nur diese Werte an, ein Zahlenfeld nur Zahlen.",
        ),
        CommandGroup::List,
        None,
        &[
            ELEMENTS,
            p(
                "key",
                "Key of the attribute",
                "Schlüssel des Merkmals",
                ParamKind::Text,
                Fallback::Required,
            ),
            p(
                "value",
                "Value",
                "Wert",
                ParamKind::Text,
                Fallback::Optional,
            ),
        ],
    ),
    spec(
        "field.delete",
        t("fielddrop", "feldlöschen"),
        t("Delete own field", "Eigenes Feld löschen"),
        t(
            "Deletes the title and the choices of an own field. The values on the parts stay.",
            "Löscht Titel und Auswahl eines eigenen Feldes. Die Werte an den Hölzern bleiben.",
        ),
        CommandGroup::List,
        None,
        &[p(
            "key",
            "Key of the attribute",
            "Schlüssel des Merkmals",
            ParamKind::Text,
            Fallback::Required,
        )],
    ),
];

// ---- the data ----

/// The IFC class a name asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum IfcSetting {
    /// Leave it to the direction of the part, whatever the built-in table says.
    Auto,
    Beam,
    Column,
    Member,
    Plate,
    Covering,
}

impl IfcSetting {
    fn from_key(key: &str) -> Option<Self> {
        Some(match key {
            "auto" => Self::Auto,
            "beam" => Self::Beam,
            "column" => Self::Column,
            "member" => Self::Member,
            "plate" => Self::Plate,
            "covering" => Self::Covering,
            _ => return None,
        })
    }

    fn key(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Beam => "beam",
            Self::Column => "column",
            Self::Member => "member",
            Self::Plate => "plate",
            Self::Covering => "covering",
        }
    }

    /// What the exporter is told; `None` leaves it to the direction.
    pub fn class(self) -> Option<IfcClass> {
        match self {
            Self::Auto => None,
            Self::Beam => Some(IfcClass::Beam),
            Self::Column => Some(IfcClass::Column),
            Self::Member => Some(IfcClass::Member),
            Self::Plate => Some(IfcClass::Plate),
            Self::Covering => Some(IfcClass::Covering),
        }
    }
}

/// Extra size for ordering, in millimetres: added to the finished size, and the length rounded up
/// to a multiple of `round_to` (0 does not round).
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Oversize {
    pub length: f64,
    pub width: f64,
    pub height: f64,
    pub round_to: f64,
}

impl Oversize {
    fn fits(&self) -> bool {
        [self.length, self.width, self.height, self.round_to]
            .iter()
            .all(|v| v.is_finite() && (0.0..=MAX_DIMENSION).contains(v))
    }

    fn rule(&self) -> OversizeRule {
        OversizeRule {
            matches: RuleMatch::default(),
            length: Direction::new(self.length, self.round_to),
            width: Direction::new(self.width, 0.0),
            height: Direction::new(self.height, 0.0),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct NameRow {
    pub pattern: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<Role>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ifc: Option<IfcSetting>,
    /// The lists it appears in; `None` is all of them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lists: Option<Vec<String>>,
    /// `#rrggbb`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub colour: Option<String>,
    #[serde(default)]
    pub oversize: Oversize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum FieldKind {
    Text,
    Number,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct FieldDef {
    pub key: String,
    pub title_en: String,
    pub title_de: String,
    pub kind: FieldKind,
    /// The values it may take; empty offers the ones in use.
    #[serde(default)]
    pub values: Vec<String>,
    /// The text that fills it, see `filled_fields.rs`. Nobody types a value then.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fill: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct Names {
    rows: Vec<NameRow>,
    fields: Vec<FieldDef>,
    parts: BTreeMap<ElementId, Oversize>,
    /// What the parts are labelled with in the view.
    pub labels: Option<Labels>,
    /// Where the view shows the fasteners of sheets.
    pub show_rows: ShowRows,
}

/// What the table says about one name.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Settings {
    pub ifc: Option<IfcSetting>,
    pub lists: Option<Vec<String>>,
    pub colour: Option<[u8; 3]>,
}

impl Settings {
    /// Whether a part of this name appears in the list with this id.
    pub fn in_list(&self, list: &str) -> bool {
        self.lists
            .as_ref()
            .is_none_or(|lists| lists.iter().any(|l| l == list))
    }
}

/// The usual trade words, German and English, and the IFC class they stand for. Only the class
/// comes from here: oversize, role and lists are the user's to decide.
const BUILT_IN: &[(&str, IfcSetting)] = &[
    ("*sparren*", IfcSetting::Member),
    ("*schifter*", IfcSetting::Member),
    ("*rafter*", IfcSetting::Member),
    ("*pfette*", IfcSetting::Beam),
    ("*purlin*", IfcSetting::Beam),
    ("balken", IfcSetting::Beam),
    ("beam", IfcSetting::Beam),
    ("*balken", IfcSetting::Beam),
    ("*joist", IfcSetting::Beam),
    ("trimmer", IfcSetting::Beam),
    ("header", IfcSetting::Beam),
    ("unterzug", IfcSetting::Beam),
    ("girder", IfcSetting::Beam),
    ("träger", IfcSetting::Beam),
    ("schwelle*", IfcSetting::Beam),
    ("rähm*", IfcSetting::Beam),
    ("sturz*", IfcSetting::Beam),
    ("wechsel*", IfcSetting::Beam),
    ("wall plate", IfcSetting::Beam),
    ("bottom plate", IfcSetting::Beam),
    ("top plate", IfcSetting::Beam),
    ("lintel", IfcSetting::Beam),
    ("ridge beam", IfcSetting::Beam),
    ("stütze*", IfcSetting::Column),
    ("pfosten*", IfcSetting::Column),
    ("ständer*", IfcSetting::Column),
    ("stiel*", IfcSetting::Column),
    ("säule*", IfcSetting::Column),
    ("stud*", IfcSetting::Column),
    ("post*", IfcSetting::Column),
    ("column*", IfcSetting::Column),
    ("riegel*", IfcSetting::Member),
    ("nogging*", IfcSetting::Member),
    ("brüstung*", IfcSetting::Member),
    ("sill*", IfcSetting::Member),
    ("strebe*", IfcSetting::Member),
    ("brace*", IfcSetting::Member),
    ("strut*", IfcSetting::Member),
    ("kopfband*", IfcSetting::Member),
    ("fußband*", IfcSetting::Member),
    ("zange*", IfcSetting::Member),
    ("*wange*", IfcSetting::Member),
    ("*string", IfcSetting::Member),
    ("*stufe", IfcSetting::Member),
    ("*tread", IfcSetting::Member),
    ("riser", IfcSetting::Member),
    ("handlauf*", IfcSetting::Member),
    ("handrail*", IfcSetting::Member),
    ("geländerstab*", IfcSetting::Member),
    ("baluster*", IfcSetting::Member),
    ("untergurt*", IfcSetting::Member),
    ("lower rail*", IfcSetting::Member),
    ("geländerbrett*", IfcSetting::Member),
    ("geländerriegel*", IfcSetting::Member),
    ("railing board*", IfcSetting::Member),
    ("railing rail*", IfcSetting::Member),
    ("*lattung*", IfcSetting::Member),
    ("*latte*", IfcSetting::Member),
    ("*batten*", IfcSetting::Member),
    ("anschlagholz*", IfcSetting::Member),
    ("platte*", IfcSetting::Plate),
    ("plate*", IfcSetting::Plate),
    ("osb*", IfcSetting::Plate),
    ("brettsperrholz*", IfcSetting::Plate),
    ("*schalung*", IfcSetting::Covering),
    ("*sheathing*", IfcSetting::Covering),
    ("*boarding*", IfcSetting::Covering),
];

fn same(a: &str, b: &str) -> bool {
    a.trim().to_lowercase() == b.trim().to_lowercase()
}

/// How well a pattern fits as a rule: an exact name first, then more fixed letters.
fn rank(pattern: &str) -> (bool, usize) {
    let fixed = pattern.trim().chars().filter(|c| *c != '*').count();
    (!pattern.contains('*'), fixed)
}

/// The indices of the rows, best first; the earlier one among equals.
fn by_rank<'a>(patterns: impl Iterator<Item = &'a str>) -> Vec<usize> {
    let ranks: Vec<(bool, usize)> = patterns.map(rank).collect();
    let mut order: Vec<usize> = (0..ranks.len()).collect();
    order.sort_by_key(|at| std::cmp::Reverse(ranks.get(*at).copied().unwrap_or_default()));
    order
}

fn valid_pattern(text: &str) -> bool {
    let n = text.chars().count();
    (1..=MAX_TEXT).contains(&n) && !text.chars().any(char::is_control) && text == text.trim()
}

impl Names {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// An oversize in length of this part's own. False if there are too many of them.
    pub fn lengthen(&mut self, id: ElementId, by: f64) -> bool {
        let own = Oversize {
            length: by,
            ..Oversize::default()
        };
        let fits = own.fits() && self.parts.len() < MAX_PARTS;
        if fits {
            self.parts.insert(id, own);
        }
        fits
    }

    /// Gives parts the oversize of their own that another one has, or takes theirs away if it has none.
    pub fn hand_on_oversize(
        &mut self,
        from: ElementId,
        to: &[ElementId],
    ) -> Result<(), CommandError> {
        match self.parts.get(&from).copied() {
            Some(own) => self.parts.extend(to.iter().map(|id| (*id, own))),
            None => self.parts.retain(|id, _| !to.contains(id)),
        }
        self.check_parts()
    }

    fn check_parts(&self) -> Result<(), CommandError> {
        if self.parts.len() > MAX_PARTS {
            return Err(too_many(
                "parts with oversize",
                "Hölzer mit Übermaß",
                MAX_PARTS,
            ));
        }
        Ok(())
    }

    /// Lets the user's rows go on counting for parts that have a new name each, `(old, new)`: a row that spoke
    /// of the old one gets a sister for the new one, unless a row speaks of that already. Returns the new
    /// names that got one.
    pub fn follow(&mut self, renamed: &BTreeSet<(String, String)>) -> Vec<String> {
        let mut added = Vec::new();
        for (old, new) in renamed {
            let row_of = |name: &str| {
                let mut rows = self.ranked_rows().into_iter();
                rows.find(|row| glob(&row.pattern, name))
            };
            let Some(row) = row_of(old).filter(|_| row_of(new).is_none()) else {
                continue;
            };
            if valid_pattern(new) && !new.contains('*') && self.rows.len() < MAX_ROWS {
                let row = NameRow {
                    pattern: new.clone(),
                    ..row.clone()
                };
                self.rows.push(row);
                added.push(new.clone());
            }
        }
        added
    }

    pub fn fields(&self) -> &[FieldDef] {
        &self.fields
    }

    pub fn field(&self, key: &str) -> Option<&FieldDef> {
        self.fields.iter().find(|field| field.key == key)
    }

    /// Forgets parts that are gone.
    pub fn prune(&mut self, exists: impl Fn(ElementId) -> bool) {
        self.parts.retain(|id, _| exists(*id));
    }

    /// Only what these parts need: the rows that fit their names, the fields that they have a value for, and their
    /// oversize.
    pub fn keep_for<'a>(&mut self, parts: impl Iterator<Item = (ElementId, &'a Attributes)>) {
        let (mut ids, mut names, mut keys) = (BTreeSet::new(), BTreeSet::new(), BTreeSet::new());
        for (id, own) in parts {
            ids.insert(id);
            names.insert(own.name.as_str());
            keys.extend(own.user.keys().map(String::as_str));
        }
        let fits = |row: &NameRow| names.iter().any(|name| glob(&row.pattern, name));
        self.rows.retain(fits);
        self.labels = None;
        self.show_rows = ShowRows::default();
        self.fields
            .retain(|field| keys.contains(field.key.as_str()));
        self.prune(|id| ids.contains(&id));
    }

    /// Takes in what another drawing says of parts that came from it, and changes nothing for the names that are
    /// `present`. Answers the names that are treated in another way here than there, and the fields that are not the same.
    pub fn take_in(
        &mut self,
        other: &Self,
        parts: &BTreeMap<ElementId, ElementId>,
        present: &BTreeSet<String>,
        new: &BTreeSet<String>,
    ) -> (Vec<String>, Vec<String>) {
        for row in &other.rows {
            let is_there = self.rows.iter().any(|own| same(&own.pattern, &row.pattern));
            let touches = || present.iter().any(|name| glob(&row.pattern, name));
            if !is_there && self.rows.len() < MAX_ROWS && !touches() {
                self.rows.push(row.clone());
            }
        }
        let differs = |name: &&String| self.said_of(name) != other.said_of(name);
        let names = new.iter().filter(differs).cloned().collect();
        let mut fields = Vec::new();
        for field in &other.fields {
            match self.fields.iter().find(|own| own.key == field.key) {
                Some(own) if own != field => fields.push(own.title_de.clone()),
                Some(_) => {}
                // Which of its fields fill themselves is for each drawing to say.
                None if field.fill.is_some() => {}
                None if self.fields.len() < MAX_FIELDS => self.fields.push(field.clone()),
                None => fields.push(field.title_de.clone()),
            }
        }
        for (id, oversize) in &other.parts {
            if let Some(new) = parts.get(id)
                && self.parts.len() < MAX_PARTS
            {
                self.parts.insert(*new, *oversize);
            }
        }
        (names, fields)
    }

    /// How many rows and own fields there are.
    pub fn counts(&self) -> [usize; 2] {
        [self.rows.len(), self.fields.len()]
    }

    /// Takes in the rows and fields of a file. Those here for the same name or key give way; answers the ones that were
    /// different.
    pub fn take_over(&mut self, other: Self) -> Result<Vec<String>, CommandError> {
        let mut replaced = Vec::new();
        for row in other.rows {
            let is_full = self.rows.len() >= MAX_ROWS;
            let mut here = self.rows.iter_mut();
            match here.find(|own| same(&own.pattern, &row.pattern)) {
                Some(own) if *own == row => {}
                Some(own) => replaced.push(std::mem::replace(own, row).pattern),
                None if is_full => {
                    return Err(too_many("rows for names", "Zeilen für Namen", MAX_ROWS));
                }
                None => self.rows.push(row),
            }
        }
        let mut fills = Vec::new();
        for field in other.fields {
            if field.fill.is_some() {
                fills.push(field.key.clone());
            }
            let is_full = self.fields.len() >= MAX_FIELDS;
            match self.fields.iter_mut().find(|own| own.key == field.key) {
                Some(own) if *own == field => {}
                Some(own) => replaced.push(std::mem::replace(own, field).key),
                None if is_full => {
                    return Err(too_many("own fields", "eigene Felder", MAX_FIELDS));
                }
                None => self.fields.push(field),
            }
        }
        // A fill can refer to a field already in the drawing or to one later in the file.
        for key in fills {
            if let Some(at) = self.fields.iter().position(|field| field.key == key)
                && let Some(field) = self.fields.get(at)
            {
                let fill =
                    filled_fields::for_field(field.fill.as_deref(), &field.values, &key, self)
                        .map_err(|error| match error {
                            CommandError::BadParameter { message, .. } => refused(
                                format!("Own field {key:?}: {}", message.en),
                                format!("Eigenes Feld „{key}“: {}", message.de),
                            ),
                            other => other,
                        })?;
                if let Some(field) = self.fields.get_mut(at) {
                    field.fill = fill;
                }
            }
        }
        Ok(replaced)
    }

    /// What the row for this name says, whatever its pattern; none if it says nothing.
    fn said_of(&self, name: &str) -> Option<NameRow> {
        let mut rows = self.ranked_rows().into_iter();
        let row = rows.find(|row| glob(&row.pattern, name))?;
        let said = NameRow {
            pattern: String::new(),
            ..row.clone()
        };
        let nothing = NameRow {
            pattern: String::new(),
            role: None,
            ifc: None,
            lists: None,
            colour: None,
            oversize: Oversize::default(),
        };
        (said != nothing).then_some(said)
    }

    /// The user's rows, best fit first.
    fn ranked_rows(&self) -> Vec<&NameRow> {
        let order = by_rank(self.rows.iter().map(|row| row.pattern.as_str()));
        order.iter().filter_map(|at| self.rows.get(*at)).collect()
    }

    /// The role a part of this name has: the one of its row, else the part's own. With no row
    /// that sets a role, nothing is looked up.
    pub fn role_of(&self, name: &str, own: Role) -> Role {
        if self.rows.iter().all(|row| row.role.is_none()) {
            return own;
        }
        let best = self
            .ranked_rows()
            .into_iter()
            .find(|row| glob(&row.pattern, name));
        best.and_then(|row| row.role).unwrap_or(own)
    }

    /// Looks names up, one after the other, remembering the answers.
    pub fn resolver(&self) -> Resolver<'_> {
        let built_in = by_rank(BUILT_IN.iter().map(|(pattern, _)| *pattern));
        Resolver {
            rows: self.ranked_rows(),
            built_in: built_in
                .iter()
                .filter_map(|at| BUILT_IN.get(*at).copied())
                .collect(),
            known: HashMap::new(),
            none: Settings::default(),
        }
    }

    /// The rules for the order list and the cutting plan: one per row, best fit first, so that the
    /// first that fits is the row that counts; then the parts with an oversize of their own.
    pub fn oversize_rules(&self) -> OversizeRules {
        let rules = self.ranked_rows().into_iter().map(|row| OversizeRule {
            matches: RuleMatch {
                name: Some(row.pattern.clone()),
                ..RuleMatch::default()
            },
            ..row.oversize.rule()
        });
        let mut all = OversizeRules::new(rules.collect());
        for (id, oversize) in &self.parts {
            all.parts.insert(id.0, oversize.rule());
        }
        all
    }

    /// The columns for the own fields, to append to a list.
    pub fn field_columns(&self) -> Vec<ColumnSpec> {
        self.fields
            .iter()
            .map(|field| ColumnSpec {
                label_de: Some(field.title_de.clone()),
                label_en: Some(field.title_en.clone()),
                ..ColumnSpec::new(ColumnField::Attribute(field.key.clone()))
            })
            .collect()
    }

    /// What an own field is called; its key if nobody gave it a title.
    pub fn field_title(&self, key: &str) -> Message {
        let field = self.fields.iter().find(|field| field.key == key);
        field.map_or_else(
            || Message::new(key, key),
            |field| Message::new(field.title_en.clone(), field.title_de.clone()),
        )
    }

    /// Whether somebody made an own field with this key.
    pub fn has_field(&self, key: &str) -> bool {
        self.fields.iter().any(|field| field.key == key)
    }

    /// The keys of the fields that hold numbers.
    pub fn number_fields(&self) -> BTreeSet<String> {
        let numbers = self.fields.iter().filter(|f| f.kind == FieldKind::Number);
        numbers.map(|field| field.key.clone()).collect()
    }

    /// Reads the names of a file; what cannot be read or is beyond the limits is dropped.
    pub fn from_file(value: &Value, exists: impl Fn(ElementId) -> bool) -> Self {
        Self::read_file(value, exists, false)
    }

    /// Keep incoming fills so they can be checked against the receiving drawing.
    pub fn from_exchange(value: &Value) -> Self {
        Self::read_file(value, |_| false, true)
    }

    fn read_file(value: &Value, exists: impl Fn(ElementId) -> bool, keep_fills: bool) -> Self {
        let mut names = Self::default();
        let Some(object) = value.as_object() else {
            return names;
        };
        for mut row in lenient::<NameRow>(object.get("rows").unwrap_or(&Value::Null)) {
            row.pattern = row.pattern.trim().to_owned();
            row.colour = row.colour.filter(|c| colour::from_hex(c).is_some());
            if let Some(lists) = &mut row.lists {
                lists.retain(|l| LISTS.iter().any(|known| known.key == l));
                lists.dedup();
            }
            let unique = !names
                .rows
                .iter()
                .any(|old| same(&old.pattern, &row.pattern));
            if valid_pattern(&row.pattern)
                && row.oversize.fits()
                && unique
                && names.rows.len() < MAX_ROWS
            {
                names.rows.push(row);
            }
        }
        for mut field in lenient::<FieldDef>(object.get("fields").unwrap_or(&Value::Null)) {
            field.key = field.key.trim().to_owned();
            field.values.truncate(MAX_VALUES);
            field.fill = field.fill.and_then(|fill| {
                if keep_fills {
                    let fill = fill.trim();
                    (!fill.is_empty()).then(|| fill.to_owned())
                } else {
                    filled_fields::is_fine(&fill).then_some(fill)
                }
            });
            let unique = !names.fields.iter().any(|old| old.key == field.key);
            let long = |text: &String| text.chars().count() > MAX_TEXT;
            let fine = valid_pattern(&field.key)
                && !long(&field.title_en)
                && !long(&field.title_de)
                && !field.values.iter().any(long);
            if fine && unique && names.fields.len() < MAX_FIELDS {
                names.fields.push(field);
            }
        }
        let labels = object.get("labels");
        let labels = labels.and_then(|value| Labels::deserialize(value).ok());
        names.labels = labels.filter(Labels::is_fine);
        let show = object.get(SHOW_ROWS).and_then(Value::as_str);
        names.show_rows = show.map(ShowRows::from_key).unwrap_or_default();
        let parts = object.get("parts").and_then(Value::as_array);
        for item in parts.into_iter().flatten().take(MAX_PARTS) {
            let id = item.get("element").and_then(Value::as_u64);
            let oversize = item
                .get("oversize")
                .and_then(|value| Oversize::deserialize(value).ok());
            if let (Some(id), Some(oversize)) = (id, oversize)
                && oversize.fits()
                && exists(ElementId(id))
            {
                names.parts.insert(ElementId(id), oversize);
            }
        }
        names
    }

    pub fn to_file(&self) -> Value {
        if self.is_empty() {
            return Value::Null;
        }
        let parts: Vec<Value> = self
            .parts
            .iter()
            .filter_map(|(id, oversize)| {
                let oversize = serde_json::to_value(oversize).ok()?;
                Some(serde_json::json!({"element": id.0, "oversize": oversize}))
            })
            .collect();
        let mut all = serde_json::json!({
            "rows": listed(self.rows.iter()),
            "fields": listed(self.fields.iter()),
            "labels": self.labels,
            "parts": if parts.is_empty() { Value::Null } else { Value::Array(parts) },
        });
        if let Some(all) = all.as_object_mut()
            && self.show_rows != ShowRows::default()
        {
            all.insert(SHOW_ROWS.to_owned(), self.show_rows.key().into());
        }
        all
    }
}

/// The colour of the material of an element.
pub(crate) fn material_colour(attributes: &Attributes, materials: &Materials) -> [u8; 3] {
    let [r, g, b] = materials.look(&attributes.material).colour;
    [r, g, b].map(|part| (part.clamp(0.0, 1.0) * 255.0).round() as u8)
}

/// Answers "what does the table say about this name" and remembers it.
pub(crate) struct Resolver<'a> {
    /// The user's rows, best first.
    rows: Vec<&'a NameRow>,
    built_in: Vec<(&'static str, IfcSetting)>,
    known: HashMap<String, Settings>,
    none: Settings,
}

impl Resolver<'_> {
    pub fn settings(&mut self, name: &str) -> &Settings {
        if !self.known.contains_key(name) {
            let found = self.look_up(name);
            self.known.insert(name.to_owned(), found);
        }
        self.known.get(name).unwrap_or(&self.none)
    }

    /// The colour given to an element: its own, else that of its name. `None` leaves it to the material.
    pub fn colour_of(&mut self, attributes: &Attributes) -> Option<[u8; 3]> {
        let of_name = |names: &mut Self| names.settings(&attributes.name).colour;
        attributes.colour.or_else(|| of_name(self))
    }

    /// The colour an element has in "Körper in Farbe": the one given to it or its name, else that of its material.
    pub fn seen_colour(&mut self, attributes: &Attributes, materials: &Materials) -> [u8; 3] {
        let own = self.colour_of(attributes);
        own.unwrap_or_else(|| material_colour(attributes, materials))
    }

    fn look_up(&self, name: &str) -> Settings {
        let row = self.rows.iter().find(|row| glob(&row.pattern, name));
        let built_in = || {
            let found = self
                .built_in
                .iter()
                .find(|(pattern, _)| glob(pattern, name));
            found.map(|(_, ifc)| *ifc)
        };
        match row {
            Some(row) => Settings {
                ifc: row.ifc.or_else(built_in),
                lists: row.lists.clone(),
                colour: row.colour.as_deref().and_then(colour::from_hex),
            },
            None => Settings {
                ifc: built_in(),
                ..Settings::default()
            },
        }
    }
}

// ---- the commands ----

fn name_of(args: &Args, key: &str) -> Result<String, CommandError> {
    let text = need(args.text(key), key)?.trim();
    if !valid_pattern(text) {
        return Err(bad(
            key,
            format!("must be 1 to {MAX_TEXT} characters"),
            format!("muss 1 bis {MAX_TEXT} Zeichen lang sein"),
        ));
    }
    Ok(text.to_owned())
}

fn oversize_of(args: &Args) -> Result<Oversize, CommandError> {
    let get = |name| args.number(name).unwrap_or(0.0);
    let oversize = Oversize {
        length: get("add_length"),
        width: get("add_width"),
        height: get("add_height"),
        round_to: get("round_to"),
    };
    if oversize.fits() {
        Ok(oversize)
    } else {
        Err(bad(
            "add_length",
            "the oversize must not be negative or huge",
            "Das Übermaß darf nicht negativ oder riesig sein",
        ))
    }
}

fn too_many(what: &str, de: &str, most: usize) -> CommandError {
    refused(
        format!("A drawing may hold {most} {what} at most."),
        format!("Eine Zeichnung kann höchstens {most} {de} enthalten."),
    )
}

impl Session {
    fn name_set(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let pattern = name_of(args, "pattern")?;
        let colour = colour_of(args)?.map(colour::to_hex);
        let row = NameRow {
            pattern: pattern.clone(),
            role: match args.choice("role") {
                Some("auxiliary") => Some(Role::Auxiliary),
                Some(_) => Some(Role::Production),
                None => None,
            },
            ifc: args.choice("ifc").and_then(IfcSetting::from_key),
            lists: args
                .choices("lists")
                .map(|keys| keys.iter().map(|key| (*key).to_owned()).collect()),
            colour,
            oversize: oversize_of(args)?,
        };
        let touched = self.parts_named(&pattern);
        let mut outcome = self.edit(
            Message::new("Settings of a name", "Einstellungen eines Namens"),
            None,
            move |doc, _| {
                let rows = &mut doc.names.rows;
                let at = rows.iter().position(|old| same(&old.pattern, &row.pattern));
                if let Some(at) = at {
                    rows.splice(at..=at, [row]);
                } else if rows.len() >= MAX_ROWS {
                    return Err(too_many("rows of names", "Namenszeilen", MAX_ROWS));
                } else {
                    rows.push(row);
                }
                Ok(())
            },
        )?;
        outcome.changed = touched;
        Ok(outcome)
    }

    fn name_delete(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let pattern = name_of(args, "pattern")?;
        if !self
            .history
            .state()
            .names
            .rows
            .iter()
            .any(|row| same(&row.pattern, &pattern))
        {
            let built_in = BUILT_IN.iter().any(|(known, _)| same(known, &pattern));
            return Err(if built_in {
                refused(
                    "That row is built in. Set a row of your own for the name to change it.",
                    "Diese Zeile ist eingebaut. Für eine Änderung eine eigene Zeile für den Namen anlegen.",
                )
            } else {
                refused(
                    format!("There is no row for {pattern}."),
                    format!("Es gibt keine Zeile für {pattern}."),
                )
            });
        }
        let touched = self.parts_named(&pattern);
        let mut outcome = self.edit(
            Message::new(
                "Delete settings of a name",
                "Einstellungen eines Namens löschen",
            ),
            None,
            move |doc, _| {
                doc.names.rows.retain(|row| !same(&row.pattern, &pattern));
                Ok(())
            },
        )?;
        outcome.changed = touched;
        Ok(outcome)
    }

    fn name_oversize(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let ids = need(args.elements("elements"), "elements")?.to_vec();
        let clear = args.flag("clear") == Some(true);
        let oversize = oversize_of(args)?;
        let changed = ids.iter().map(|id| ObjectRef::Element(id.0)).collect();
        let mut outcome = self.edit(
            Message::new("Oversize of parts", "Übermaß an Hölzern"),
            None,
            move |doc, _| {
                for id in ids {
                    if clear {
                        doc.names.parts.remove(&id);
                    } else {
                        doc.names.parts.insert(id, oversize);
                    }
                }
                doc.names.check_parts()
            },
        )?;
        outcome.changed = changed;
        Ok(outcome)
    }

    fn field_set(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let key = name_of(args, "key")?;
        let title = |name: &str| -> Result<String, CommandError> {
            match args.text(name).map(str::trim).filter(|t| !t.is_empty()) {
                None => Ok(key.clone()),
                Some(text) if text.chars().count() <= MAX_TEXT => Ok(text.to_owned()),
                Some(_) => Err(bad(
                    name,
                    format!("must be at most {MAX_TEXT} characters"),
                    format!("darf höchstens {MAX_TEXT} Zeichen lang sein"),
                )),
            }
        };
        let kind = match args.choice("kind") {
            Some("number") => FieldKind::Number,
            _ => FieldKind::Text,
        };
        let mut values: Vec<String> = Vec::new();
        for word in args.text("values").unwrap_or("").split(';') {
            let word = word.trim();
            let known = values.iter().any(|v| v == word);
            if word.is_empty() || known {
                continue;
            }
            let number = word.replace(',', ".").parse::<f64>();
            if word.chars().count() > MAX_TEXT
                || (kind == FieldKind::Number && !number.is_ok_and(f64::is_finite))
            {
                return Err(bad(
                    "values",
                    format!("{:?} is not a value this field can take", shorten(word)),
                    format!(
                        "„{}“ ist kein Wert, den dieses Feld annehmen kann",
                        shorten(word)
                    ),
                ));
            }
            values.push(word.to_owned());
        }
        if values.len() > MAX_VALUES {
            return Err(bad(
                "values",
                format!("takes at most {MAX_VALUES} values"),
                format!("Höchstens {MAX_VALUES} Werte sind möglich"),
            ));
        }
        let field = FieldDef {
            title_en: title("title_en")?,
            title_de: title("title_de")?,
            fill: filled_fields::for_field(
                args.text("fill"),
                &values,
                &key,
                &self.history.state().names,
            )?,
            key,
            kind,
            values,
        };
        self.edit(
            Message::new("Own field", "Eigenes Feld"),
            None,
            move |doc, _| {
                let fields = &mut doc.names.fields;
                let at = fields.iter().position(|old| old.key == field.key);
                if let Some(at) = at {
                    fields.splice(at..=at, [field]);
                } else if fields.len() >= MAX_FIELDS {
                    return Err(too_many("own fields", "eigene Felder", MAX_FIELDS));
                } else {
                    fields.push(field);
                }
                Ok(())
            },
        )
    }

    fn field_value(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let ids = need(args.elements("elements"), "elements")?.to_vec();
        let key = name_of(args, "key")?;
        let value = args.text("value").map(str::trim).unwrap_or("").to_owned();
        let doc = self.history.state();
        let Some(field) = doc.names.fields.iter().find(|field| field.key == key) else {
            return Err(refused(
                format!("There is no own field {key}. Make it first (field)."),
                format!("Es gibt kein eigenes Feld {key}. Leg es erst an (feld)."),
            ));
        };
        if field.fill.is_some() {
            return Err(CommandError::Refused(filled_fields::read_only(field)));
        }
        if !value.is_empty() {
            let numeric = frato_lists::typed_number(&value).is_some();
            let listed = field.values.is_empty() || field.values.contains(&value);
            if (field.kind == FieldKind::Number && !numeric) || !listed {
                let allowed = field.values.join("; ");
                return Err(bad(
                    "value",
                    format!(
                        "{:?} is not a value of {key}; allowed: {allowed}",
                        shorten(&value)
                    ),
                    format!(
                        "„{}“ ist kein Wert für {key}; erlaubt: {allowed}",
                        shorten(&value)
                    ),
                ));
            }
        }
        let changed = ids.iter().map(|id| ObjectRef::Element(id.0)).collect();
        let mut outcome = self.edit(
            Message::new("Value of an own field", "Wert eines eigenen Feldes"),
            None,
            move |doc, _| {
                for id in ids {
                    let mut element = (doc.model.element(id).cloned())
                        .ok_or_else(|| model_error(ModelError::UnknownElement(id)))?;
                    if value.is_empty() {
                        element.attributes.user.remove(&key);
                    } else {
                        element.attributes.user.insert(key.clone(), value.clone());
                    }
                    doc.model
                        .replace_element(id, element)
                        .map_err(model_error)?;
                }
                Ok(())
            },
        )?;
        outcome.changed = changed;
        Ok(outcome)
    }

    fn field_delete(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let key = name_of(args, "key")?;
        if !self
            .history
            .state()
            .names
            .fields
            .iter()
            .any(|f| f.key == key)
        {
            return Err(refused(
                format!("There is no own field {key}."),
                format!("Es gibt kein eigenes Feld {key}."),
            ));
        }
        self.edit(
            Message::new("Delete own field", "Eigenes Feld löschen"),
            None,
            move |doc, _| {
                doc.names.fields.retain(|field| field.key != key);
                Ok(())
            },
        )
    }

    /// The elements whose name a pattern fits.
    fn parts_named(&self, pattern: &str) -> Vec<ObjectRef> {
        let model = &self.history.state().model;
        (model.elements())
            .filter(|(_, element)| glob(pattern, &element.attributes.name))
            .map(|(id, _)| ObjectRef::Element(id.0))
            .collect()
    }

    /// The table for the window and the AI interface: the user's rows, then the built-in ones.
    pub(crate) fn name_views(&self) -> Vec<NameView> {
        let doc = self.history.state();
        let view = |row: &NameRow, built_in: bool| NameView {
            pattern: row.pattern.clone(),
            built_in,
            role: row.role.map(|role| match role {
                Role::Production => "production",
                Role::Auxiliary => "auxiliary",
            }),
            ifc: row.ifc.map(IfcSetting::key),
            lists: row.lists.clone(),
            colour: row.colour.clone(),
            add: [row.oversize.length, row.oversize.width, row.oversize.height],
            round_to: row.oversize.round_to,
        };
        let own = doc.names.rows.iter().map(|row| view(row, false));
        let built_in = BUILT_IN.iter().map(|(pattern, ifc)| {
            let row = NameRow {
                pattern: (*pattern).to_owned(),
                role: None,
                ifc: Some(*ifc),
                lists: None,
                colour: None,
                oversize: Oversize::default(),
            };
            view(&row, true)
        });
        own.chain(built_in).collect()
    }

    /// The own fields with the values in use.
    pub(crate) fn field_views(&self) -> Vec<FieldView> {
        let doc = self.history.state();
        let mut used: BTreeMap<&str, BTreeSet<String>> = doc
            .names
            .fields
            .iter()
            .map(|field| (field.key.as_str(), BTreeSet::new()))
            .collect();
        for (id, element) in doc.model.elements() {
            for (key, value) in doc.own_values(id, element) {
                if let Some(set) = used.get_mut(key.as_str())
                    && !value.trim().is_empty()
                    && set.len() < MAX_VALUES
                {
                    set.insert(value);
                }
            }
        }
        let fields = doc.names.fields.iter();
        fields
            .map(|field| FieldView {
                key: field.key.clone(),
                title: Message::new(field.title_en.clone(), field.title_de.clone()),
                kind: match field.kind {
                    FieldKind::Text => "text",
                    FieldKind::Number => "number",
                },
                allowed: field.values.clone(),
                used: (used.get(field.key.as_str()).into_iter().flatten())
                    .cloned()
                    .collect(),
                fill: field.fill.clone(),
            })
            .collect()
    }

    /// The oversize rules the lists use.
    pub(crate) fn oversize_rules(&self) -> OversizeRules {
        self.history.state().names.oversize_rules()
    }
}
