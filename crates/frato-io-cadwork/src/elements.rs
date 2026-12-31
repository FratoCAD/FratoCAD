//! From database rows to elements. Which table means what, and how that is known, is written down
//! in `docs/specs/cadwork-file.md`.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use crate::error::{CadworkError, Result};
use crate::firebird::{Database, DatabaseError, Row};
use crate::model::{
    Auxiliary, Axis, AxisEnd, Bore, Counterbore, Drilling, Element, ElementKind, EndMeasures,
    EndShape, EndType, EndTypeUse, Fastener, FastenerKind, Frame, Guid, Material, OtherAttribute,
    Parent, Relation, Section, SectionShape, UserAttribute, Vector, Visibility,
};
use crate::storey;

/// Flag of solids that are left out of all lists.
const AUXILIARY: i64 = 0x20;
/// The same with the flag of a box that says what goes on a drawing.
const EXPORT_SOLID: i64 = AUXILIARY | 0x01;
/// Type numbers of `CW_ATTRIBUTE_TYPES.ENUM_VALUE`: user attribute 1 has the number 10001.
const USER_ATTRIBUTES: std::ops::Range<i64> = 10_001..20_000;
/// Before that table existed: ten user attributes have the types 6 to 15.
const OLD_USER_ATTRIBUTES: std::ops::RangeInclusive<i64> = 6..=15;
/// Up to version 18 every type has a table of its own, in the order of the later types from 1 on. The
/// ten tables of the user attributes, `CW_USERTEXTS_1` and so on, follow.
const OLD_TABLES: [&str; 5] = [
    "CW_NAMES",
    "CW_GROUPS",
    "CW_SUBGROUPS",
    "CW_COMMENTS",
    "CW_EDVCODES",
];
/// The name the file gives to the attribute type that names a scene.
const SCENE_NAME: &str = "SceneName";

/// The rows of one database, with a count of those that could not be read.
pub struct Tables<'a> {
    pub db: Database<'a>,
    pub unreadable: usize,
    /// The column that holds texts in the language of the file, such as `NAME_AL`.
    name_column: String,
}

impl<'a> Tables<'a> {
    pub fn new(db: Database<'a>) -> Self {
        Self {
            unreadable: db.damage().len(),
            db,
            name_column: String::new(),
        }
    }

    /// `suffix` is the language as stored, such as `_al` for German.
    pub fn set_language(&mut self, suffix: Option<&str>) {
        let suffix = suffix.unwrap_or("_al").to_ascii_uppercase();
        self.name_column = format!("NAME{suffix}");
    }

    /// Calls `take` for every row. A table that is missing, as in another version, has no rows.
    pub fn each(
        &mut self,
        table: &str,
        mut take: impl FnMut(&Database<'a>, &Row<'_>),
    ) -> Result<()> {
        let Some(found) = self.db.table(table) else {
            return Ok(());
        };
        for row in self.db.rows(found) {
            match row {
                Ok(row) => take(&self.db, &row),
                Err(limit @ DatabaseError::Limit(_)) => return Err(limit.into()),
                Err(_) => self.unreadable += 1,
            }
        }
        Ok(())
    }

    pub fn count(&mut self, table: &str) -> Result<usize> {
        let mut rows = 0;
        self.each(table, |_, _| rows += 1)?;
        Ok(rows)
    }

    /// Rows by their `ID`.
    fn map<T>(
        &mut self,
        table: &str,
        mut take: impl FnMut(&Database<'a>, &Row<'_>) -> Option<T>,
    ) -> Result<HashMap<i64, T>> {
        let mut map = HashMap::new();
        self.each(table, |db, row| {
            if let (Some(id), Some(value)) = (row.int("ID"), take(db, row)) {
                map.insert(id, value);
            }
        })?;
        Ok(map)
    }
}

/// The name in the language of the file, or else in the first language that has one. Up to version
/// 18 only the column without a language is filled.
fn translated(row: &Row<'_>, column: &str) -> String {
    let filled = |column: &str| row.text(column).filter(|name| !name.trim().is_empty());
    filled(column)
        .or_else(|| {
            let columns = row.columns().iter();
            columns
                .filter(|other| other.starts_with("NAME_"))
                .find_map(|other| filled(other))
        })
        .or_else(|| filled("NAME"))
        .unwrap_or_default()
}

struct AttributeType {
    number: i64,
    name: Option<String>,
    title: String,
}

struct Attribute {
    kind: i64,
    value: String,
}

/// Everything the elements refer to, by id.
struct Lookup {
    types: HashMap<i64, AttributeType>,
    attributes: HashMap<i64, Attribute>,
}

impl Lookup {
    fn read(tables: &mut Tables<'_>, column: &str) -> Result<Self> {
        let mut attributes = tables.map("CW_ATTRIBUTES", |_, row| {
            let kind = row.int("ATTRIBUTE_TYPE_ID");
            Some(Attribute {
                kind: kind.or_else(|| row.int("ATTRIBUTE_TYPE"))?,
                value: translated(row, column),
            })
        })?;
        // Ids are unique across these tables.
        let users = (1..=OLD_USER_ATTRIBUTES.count()).map(|n| format!("CW_USERTEXTS_{n}"));
        let old_tables = OLD_TABLES.into_iter().map(str::to_owned).chain(users);
        for (kind, table) in (1..).zip(old_tables) {
            attributes.extend(tables.map(&table, |_, row| {
                let value = translated(row, column);
                Some(Attribute { kind, value })
            })?);
        }

        let title = |id: Option<i64>| {
            let title = id.and_then(|id| attributes.get(&id));
            title.map(|title| title.value.clone())
        };
        let mut types = tables.map("CW_ATTRIBUTE_TYPES", |_, row| {
            Some(AttributeType {
                number: row.int("ENUM_VALUE")?,
                name: row.text("ENUM_NAME"),
                title: title(row.int("USER_TITLE_ID")).unwrap_or_default(),
            })
        })?;
        if types.is_empty() {
            let mut titles = Vec::new();
            tables.each("CW3D_GENERAL_SETTINGS", |_, row| {
                titles = (1..=OLD_USER_ATTRIBUTES.count())
                    .map(|number| {
                        title(row.int(&format!("TEXTUSER_TITLE_ID_{number}")))
                            .or_else(|| row.text(&format!("TEXTUSER_TITLE_{number}")))
                            .unwrap_or_default()
                    })
                    .collect();
            })?;
            for (at, kind) in OLD_USER_ATTRIBUTES.enumerate() {
                let user = AttributeType {
                    number: USER_ATTRIBUTES.start + kind - OLD_USER_ATTRIBUTES.start(),
                    name: None,
                    title: titles.get(at).cloned().unwrap_or_default(),
                };
                types.insert(kind, user);
            }
        }
        Ok(Self { types, attributes })
    }

    fn text(&self, id: Option<i64>) -> Option<String> {
        let value = &self.attributes.get(&id?)?.value;
        (!value.is_empty()).then(|| value.clone())
    }

    /// Adds an attribute where its type belongs.
    fn assign(&self, id: Option<i64>, element: &mut Element) {
        let Some(attribute) = id.and_then(|id| self.attributes.get(&id)) else {
            return;
        };
        let Some(kind) = self.types.get(&attribute.kind) else {
            return;
        };
        if attribute.value.is_empty() {
            return;
        }
        if USER_ATTRIBUTES.contains(&kind.number) {
            element.user_attributes.push(UserAttribute {
                number: u32::try_from(kind.number - USER_ATTRIBUTES.start + 1).unwrap_or(0),
                title: kind.title.clone(),
                value: attribute.value.clone(),
            });
        } else if element.kind == ElementKind::Scene && kind.name.as_deref() == Some(SCENE_NAME) {
            element.name = Some(attribute.value.clone());
        } else {
            element.other_attributes.push(OtherAttribute {
                raw_type: kind.number,
                type_name: kind.name.clone(),
                value: attribute.value.clone(),
            });
        }
    }
}

/// The numbers of the elements that a table points to, which tells what these elements are.
#[derive(Default)]
struct Roles {
    scenes: BTreeSet<i64>,
    end_profiles: BTreeSet<i64>,
    /// What an entry of the building tree is (1 the building, 2 a storey), and its IFC id.
    building: HashMap<i64, (i64, Option<Guid>)>,
    /// Which elements are not a part but the envelope of something, and of what.
    envelopes: HashMap<i64, i64>,
}

/// Whether the flags of a solid say nothing. The framing of walls in version 22 leaves the
/// floating-point numbers 1, 2 or 3 behind on ordinary studs and sheets.
fn is_plain(flags: i64) -> bool {
    [0.0_f32, 1.0, 2.0, 3.0]
        .iter()
        .any(|number| i64::from(number.to_bits()) == flags)
}

impl Roles {
    fn envelope(&self, id: i64) -> i64 {
        self.envelopes.get(&id).copied().unwrap_or(0)
    }

    fn kind(&self, id: i64, number: i64, flags: i64) -> ElementKind {
        match number {
            1 if self.scenes.contains(&id) => ElementKind::Scene,
            1 if self.end_profiles.contains(&id) => ElementKind::EndProfile,
            // Other flags and envelopes must mean something, containers and floors perhaps.
            // Walls have the number 1 in files of version 19 and 22, and 32 in 30 and 33.
            1 => match (flags, self.envelope(id)) {
                (AUXILIARY, 0) => ElementKind::AuxiliarySolid,
                (flags, 0) if is_plain(flags) => ElementKind::Solid,
                (EXPORT_SOLID, 0) => ElementKind::ExportSolid,
                (0, 1 | 32) => ElementKind::Wall,
                (0, 2) => ElementKind::Opening,
                (0, 8) => ElementKind::Roof,
                _ => ElementKind::Other,
            },
            7 => ElementKind::Line,
            8 => ElementKind::Surface,
            100 => ElementKind::Node,
            101 => ElementKind::ConnectorAxis,
            300 => ElementKind::AuxiliaryPoint,
            301 => ElementKind::AuxiliaryLine,
            302 => ElementKind::AuxiliaryCircle,
            600 => ElementKind::Dimension,
            800 => match self.building.get(&id) {
                Some((1, _)) => ElementKind::Building,
                Some((2, _)) => ElementKind::Storey,
                _ => ElementKind::Other,
            },
            900 => ElementKind::Text,
            _ => ElementKind::Other,
        }
    }
}

pub struct Read {
    pub elements: Vec<Element>,
    pub materials: Vec<Material>,
}

pub fn read(tables: &mut Tables<'_>) -> Result<Read> {
    if tables.db.table("CW_MODELS").is_none() {
        return Err(CadworkError::MissingTable("CW_MODELS"));
    }
    let column = tables.name_column.clone();
    let lookup = Lookup::read(tables, &column)?;
    let (roles, storeys) = roles(tables)?;
    let end_types = end_types(tables)?;
    let solids = solids(tables, &end_types)?;
    let profiles = tables.map("CW3D_TEMPLATES", |db, row| {
        profile_name(&db.blob_text(row, "DATA").ok().flatten()?)
    })?;

    let mut elements: BTreeMap<i64, Element> = BTreeMap::new();
    let mut without_points = 0;
    tables.each("CW_MODELS", |db, row| {
        let points = match db.blob(row, "POINTS") {
            Ok(stored) => points(&stored.unwrap_or_default()),
            Err(_) => {
                without_points += 1;
                Vec::new()
            }
        };
        if let Some(mut element) = element(row, points, &roles, &solids, &lookup) {
            if let Some((_, Some(guid))) = roles.building.get(&element.id) {
                element.text = storeys.get(&guid.to_ifc()).cloned();
            }
            if element
                .section
                .is_some_and(|section| section.shape == SectionShape::Profile)
            {
                let template = row.int("TEMPLATE_ID");
                element.profile = template.and_then(|id| profiles.get(&id).cloned());
            }
            elements.insert(element.id, element);
        }
    })?;
    tables.unreadable += without_points;
    tables.each("CW_MODEL_ATTRIBUTES", |_, row| {
        if let Some(element) = owner(row, &mut elements) {
            lookup.assign(row.int("ATTRIBUTE_ID"), element);
        }
    })?;
    tables.each("CW3D_COMMON_DATA", |_, row| {
        if let Some(element) = owner(row, &mut elements) {
            // Text objects have -1, elements without a number 0.
            let number = |column| {
                row.int(column)
                    .and_then(|n| u32::try_from(n).ok())
                    .filter(|&n| n != 0)
            };
            element.production_number = number("PRODUCTION_NUMBER");
            element.part_number = number("TIMBER_NUMBER");
            element.assembly_number = row
                .text("ASSEMBLY_NUMBER")
                .filter(|number| !matches!(number.as_str(), "" | "0"));
        }
    })?;
    parents(tables, &mut elements)?;
    connectors(tables, &mut elements, &column)?;
    joints(tables, &mut elements, &end_types)?;
    parts(tables, &mut elements)?;

    let used: BTreeSet<i64> = elements.values().filter_map(|e| e.material).collect();
    let mut materials: Vec<Material> = Vec::new();
    tables.each("CW_MATERIALS", |_, row| {
        if let Some(id) = row.int("ID").filter(|id| used.contains(id)) {
            // Stored in kN; type 1 is per m³. 1000 / 9.80665 kg weigh one kN.
            let density = row
                .real("WEIGHT_VALUE")
                .filter(|&weight| row.int("WEIGHT_TYPE") == Some(1) && weight > 0.0)
                .map(|weight| weight * 1000.0 / 9.80665);
            materials.push(Material {
                id,
                name: translated(row, &column),
                density,
            });
        }
    })?;
    materials.sort_by_key(|material| material.id);
    Ok(Read {
        elements: elements.into_values().collect(),
        materials,
    })
}

fn owner<'e>(row: &Row<'_>, elements: &'e mut BTreeMap<i64, Element>) -> Option<&'e mut Element> {
    elements.get_mut(&row.int("MODEL_ID")?)
}

/// Also returns the names of buildings and storeys by their IFC id.
fn roles(tables: &mut Tables<'_>) -> Result<(Roles, HashMap<String, String>)> {
    let mut roles = Roles::default();
    tables.each("CW3D_SCENE", |_, row| {
        roles.scenes.extend(row.int("EXPORT_SOLID_ID"));
    })?;
    tables.each("CW3D_BEAM_END_PROFILES", |_, row| {
        roles.end_profiles.extend(row.int("CHILD_ID"));
    })?;
    tables.each("CW3D_COMMON_DATA", |_, row| {
        if let (Some(id), Some(what @ 1..)) = (row.int("MODEL_ID"), row.int("ELE_COVER_TYPE")) {
            roles.envelopes.insert(id, what);
        }
    })?;
    let entries = tables.map("CW_IFC_MODEL_ATTRIBUTES", |_, row| {
        let guid = row.bytes("IFC_GUID");
        Some((
            row.int("ENUM_VALUE")?,
            guid.and_then(|guid| Guid::from_windows(&guid)),
        ))
    })?;
    tables.each("CW_IFC_MODEL_ASSIGNMENT", |_, row| {
        let entry = row
            .int("IFC_MODEL_ATTRIBUTE_ID")
            .and_then(|id| entries.get(&id));
        if let (Some(element), Some(entry)) = (row.int("MODEL_ID"), entry) {
            roles.building.insert(element, *entry);
        }
    })?;
    let mut names = HashMap::new();
    tables.each("CW_IFC_MODEL", |db, row| {
        let text = db.blob_text(row, "IFC_MODEL_FILE").ok().flatten();
        names.extend(storey::names(&text.unwrap_or_default()));
    })?;
    Ok((roles, names))
}

/// What the table of solid parts says about an element.
struct Solid {
    shape: SectionShape,
    start_end_type: Option<EndType>,
    end_end_type: Option<EndType>,
}

/// The definitions of end types, whether they are used or not.
fn end_types(tables: &mut Tables<'_>) -> Result<HashMap<i64, EndType>> {
    tables.map("CW3D_ENDTYPES", |_, row| {
        Some(EndType {
            shape: match row.int("ENDTYPE_TYPE") {
                Some(2) => EndShape::Tenon,
                Some(3) => EndShape::Lengthening,
                Some(5) => EndShape::Dovetail,
                _ => EndShape::Other,
            },
            // The last is the only one up to version 22, where the shape is not known either: the
            // measures are 25 numbers without a name.
            name: ["ENDTYPE_NAME", "OLD_NAME", "NAME"]
                .iter()
                .find_map(|column| row.text(column).filter(|name| !name.trim().is_empty()))
                .map(|name| name.trim_end().to_owned())
                .unwrap_or_default(),
        })
    })
}

fn solids(
    tables: &mut Tables<'_>,
    end_types: &HashMap<i64, EndType>,
) -> Result<HashMap<i64, Solid>> {
    let mut solids = HashMap::new();
    tables.each("CW3D_ELE_SC", |_, row| {
        let end_type = |column| end_types.get(&row.int(column)?).cloned();
        if let Some(id) = row.int("MODEL_ID") {
            let solid = Solid {
                shape: match row.int("X_SECTION_TYPE") {
                    Some(2) => SectionShape::Rectangle,
                    Some(3) => SectionShape::Round,
                    Some(17) => SectionShape::Free,
                    Some(1000) => SectionShape::Profile,
                    other => SectionShape::Other(other.unwrap_or(0)),
                },
                start_end_type: end_type("ENDTYPE_INITIAL_ID"),
                end_end_type: end_type("ENDTYPE_END_ID"),
            };
            solids.insert(id, solid);
        }
    })?;
    Ok(solids)
}

fn element(
    row: &Row<'_>,
    points: Vec<Vector>,
    roles: &Roles,
    solids: &HashMap<i64, Solid>,
    lookup: &Lookup,
) -> Option<Element> {
    let id = row.int("ID")?;
    let raw_type = row.int("ELEMENT_TYPE")?;
    let raw_flags = row.int("INTERNAL_TYPE").unwrap_or(0);
    let kind = roles.kind(id, raw_type, raw_flags);
    let size = |column| row.real(column).filter(|&size| size > 0.0);
    // The body of a scene is a cube of ten metres that stands for nothing.
    let is_part = kind != ElementKind::Scene;
    let solid = solids.get(&id).filter(|_| is_part);

    // For a node this is its distance from the origin.
    let has_length = is_part && !matches!(kind, ElementKind::Surface | ElementKind::Node);
    let length = size("REAL_LENGTH").filter(|_| has_length);
    let point = |column| {
        let number = usize::try_from(row.int(column)?).ok()?;
        points.get(number.checked_sub(1)?).copied()
    };
    let [start, end, up] = ["AXIS_POINT1", "AXIS_POINT2", "AXIS_POINT3"].map(point);
    // For lines the points are left over from an earlier state, so only the body says where they
    // are. For surfaces the second point is just a direction.
    let axis = start
        .zip(end)
        .zip(length)
        .and_then(|((start, end), length)| {
            let fits = (norm(minus(end, start)) - length).abs() < 0.01;
            (fits && kind != ElementKind::Line).then_some(Axis { start, end })
        });
    let frame = start
        .filter(|_| is_part && kind != ElementKind::Line)
        .and_then(|origin| {
            stored_frame(origin, row).or_else(|| frame_from_points(origin, end?, up?))
        });

    let mut element = Element {
        id,
        kind,
        raw_type,
        raw_flags,
        raw_envelope: roles.envelope(id),
        name: lookup.text(row.int("NAME_ID")),
        group: lookup.text(row.int("GROUP_ID")),
        subgroup: lookup.text(row.int("SUBGROUP_ID")),
        comment: lookup.text(row.int("COMMENT_ID")),
        article: lookup.text(row.int("EDVCODE_ID")),
        material: row.int("MATERIAL_ID"),
        user_attributes: Vec::new(),
        other_attributes: Vec::new(),
        production_number: None,
        part_number: None,
        assembly_number: None,
        quantity: row.int("QUANTITY"),
        section: solid.and_then(|solid| {
            Some(Section {
                shape: solid.shape,
                width: row.real("REAL_WIDTH")?,
                height: row.real("REAL_HEIGHT")?,
            })
        }),
        profile: None,
        length,
        frame,
        axis,
        volume: size("VOLUME"),
        centre_of_gravity: vector(row, "CENTER_OF_GRAVITY_"),
        start_end_type: solid.and_then(|solid| solid.start_end_type.clone()),
        end_end_type: solid.and_then(|solid| solid.end_end_type.clone()),
        end_types: Vec::new(),
        bore: None,
        drillings: Vec::new(),
        fasteners: Vec::new(),
        auxiliary: None,
        text: None,
        colour: row
            .int("COLOR")
            .and_then(|n| u32::try_from(n).ok())
            // White as a full RGB value: the entries of the building tree have no colour.
            .filter(|&colour| colour != 0x00FF_FFFF),
        visibility: match row.int("VISIBILITY") {
            Some(1) => Visibility::Visible,
            // Everything in a catalogue of version 24 has this number, scenes included.
            Some(3) if is_part => Visibility::Visible,
            Some(3) => Visibility::Internal,
            Some(-1) => Visibility::Hidden,
            Some(-20) => Visibility::Internal,
            other => Visibility::Other(other.unwrap_or(0)),
        },
        parents: Vec::new(),
        joined: row.int("JOIN_ID"),
        ifc_guid: row
            .bytes("IFC_GUID")
            .and_then(|guid| Guid::from_windows(&guid)),
        body: i32::try_from(id).ok().filter(|_| !points.is_empty()),
        points,
    };
    for number in 1..=10 {
        lookup.assign(row.int(&format!("USERTEXT_{number}_ID")), &mut element);
    }
    Some(element)
}

fn parents(tables: &mut Tables<'_>, elements: &mut BTreeMap<i64, Element>) -> Result<()> {
    let mut link = |row: &Row<'_>, relation: &dyn Fn(Option<ElementKind>) -> Relation| {
        let Some(id) = row.int("PARENT_ID") else {
            return;
        };
        let relation = relation(elements.get(&id).map(|parent| parent.kind));
        let child = row.int("CHILD_ID").and_then(|id| elements.get_mut(&id));
        if let Some(child) = child {
            child.parents.push(Parent { id, relation });
        }
    };
    tables.each("CW3D_CONTAINER_CHILDS", |_, row| {
        let number = row.int("RELATION_TYPE").unwrap_or(0);
        // The numbers are known for these parents only.
        link(row, &|parent| match (number, parent) {
            (6, Some(ElementKind::Scene)) => Relation::Scene,
            (11, Some(ElementKind::Text)) => Relation::Text,
            (21, Some(ElementKind::Building | ElementKind::Storey)) => Relation::Storey,
            // 4 is given by the framing of the wall, 2 by hand.
            (2 | 4, Some(ElementKind::Wall | ElementKind::Roof)) => Relation::Member,
            _ => Relation::Other(number),
        });
    })?;
    tables.each("CW3D_BEAM_END_PROFILES", |_, row| {
        link(row, &|_| Relation::EndProfile);
    })
}

/// What belongs to a connector axis.
#[derive(Default)]
struct Connector {
    bolt_length: Option<f64>,
    /// By the number of the part along the axis.
    drillings: BTreeMap<i64, Drilling>,
    bolt: Option<Fastener>,
    /// Nuts and washers, by the number of the part they sit in front of and their position there.
    others: BTreeMap<(i64, i64), Fastener>,
}

/// `column` holds the names in the language of the file.
fn connectors(
    tables: &mut Tables<'_>,
    elements: &mut BTreeMap<i64, Element>,
    column: &str,
) -> Result<()> {
    let texts = tables.map("CW3D_VBM_ITEM_ATTRIBUTES", |_, row| {
        Some(translated(row, column))
    })?;
    let catalogue = tables.map("CW3D_VBM_ITEM_CATALOG", |_, row| {
        // Up to version 19 the text itself is in the catalogue.
        let text = |reference, own| {
            let id = row.int(reference);
            id.and_then(|id| texts.get(&id).cloned())
                .or_else(|| row.text(own))
                .unwrap_or_default()
        };
        Some(Fastener {
            kind: match row.int("ELEMENT_TYPE")? {
                1 => FastenerKind::Nut,
                2 => FastenerKind::Washer,
                10_002 => FastenerKind::Rod,
                10_005 | 10_011 => FastenerKind::Screw,
                10_000..20_000 => FastenerKind::Bolt,
                other => FastenerKind::Other(other),
            },
            name: text("ATTRIBUTE_NAME_ID", "NAME"),
            norm: text("ATTRIBUTE_NORM_ID", "NORM"),
            strength: text("ATTRIBUTE_STRENGTH_ID", "STRENGTHCATEGORY"),
            part: None,
        })
    })?;
    let mut groups = tables.map("CW3D_VBM_GROUPS", |_, row| {
        let bolt = row.int("BOLT_ID");
        let length = row.real("USED_BOLT_LENGTH");
        Some(Connector {
            bolt_length: length.filter(|&length| length > 0.0),
            bolt: bolt.and_then(|id| catalogue.get(&id).cloned()),
            ..Connector::default()
        })
    })?;
    tables.each("CW3D_VBM_DRILLINGS", |_, row| {
        let group = row.int("GROUP_ID").and_then(|id| groups.get_mut(&id));
        let (Some(group), Some(part)) = (group, row.int("SECTION")) else {
            return;
        };
        let size = |column: &str| row.real(column).filter(|&size| size > 0.0);
        let counterbore = |number| {
            let column = |what| format!("COUNTERBORE_{number}_{what}");
            Some(Counterbore {
                diameter: size(&column("DIAMETER"))?,
                depth: size(&column("DEPTH"))?,
                is_conical: row.int(&column("IS_CONICAL")) == Some(1),
            })
        };
        let drilling = Drilling {
            diameter: size("DIAMETER"),
            counterbore_start: counterbore(1),
            counterbore_end: counterbore(2),
        };
        group.drillings.insert(part, drilling);
    })?;
    tables.each("CW3D_VBM_ITEMS", |_, row| {
        let group = row.int("VBM_GROUP_ID").and_then(|id| groups.get_mut(&id));
        let item = row.int("VBM_ITEM_CATALOG_ID");
        let item = item.and_then(|id| catalogue.get(&id).cloned());
        if let (Some(group), Some(item)) = (group, item) {
            let part = row.int("INTERSECTION_NUMBER").unwrap_or(0);
            let position = row.int("ITEM_POSITION").unwrap_or(0);
            let index = usize::try_from(part - 1).ok();
            let item = Fastener {
                part: index,
                ..item
            };
            group.others.insert((part, position), item);
        }
    })?;
    tables.each("CW3D_ELE_SEG", |_, row| {
        let Some(element) = owner(row, elements) else {
            return;
        };
        let group = row.int("VBM_GROUP_ID").and_then(|id| groups.get(&id));
        element.bore = row.real("BOLT_DIAMETER").map(|diameter| Bore {
            diameter,
            fastener_length: group.and_then(|group| group.bolt_length),
        });
        if let Some(group) = group {
            element.drillings = group.drillings.values().copied().collect();
            let others = group.others.values();
            element.fasteners = group.bolt.iter().chain(others).cloned().collect();
        }
    })
}

/// The end types that are used, with their measures.
fn joints(
    tables: &mut Tables<'_>,
    elements: &mut BTreeMap<i64, Element>,
    end_types: &HashMap<i64, EndType>,
) -> Result<()> {
    let mut measures = HashMap::new();
    let mut read = |tables: &mut Tables<'_>, table, take: &dyn Fn(&Row<'_>) -> Option<_>| {
        tables.each(table, |_, row| {
            if let (Some(id), Some(found)) = (row.int("ENDTYPE_ID"), take(row)) {
                measures.insert(id, found);
            }
        })
    };
    read(tables, "CW3D_ENDTYPES_LENGTHENING", &|row| {
        Some(EndMeasures::Lengthening(
            if row.int("IS_LENGTHENING") == Some(1) {
                row.real("LENGTHENING")?
            } else {
                -row.real("SHORTENING")?
            },
        ))
    })?;
    read(tables, "CW3D_ENDTYPES_TENON", &|row| {
        // In other modes the size depends on the beam.
        let is_given = |mode| row.int(mode).unwrap_or(0) == 0;
        (is_given("LENGTH_MODE") && is_given("WIDTH_MODE")).then_some(EndMeasures::Tenon {
            length: row.real("LENGTH_VALUE")?,
            width: row.real("WIDTH_VALUE")?,
            top: row.real("BACK_CUT_TOP").unwrap_or(0.0),
            bottom: row.real("BACK_CUT_BOTTOM").unwrap_or(0.0),
        })
    })?;
    read(tables, "CW3D_ENDTYPES_DOVETAIL", &|row| {
        let has_top = row.int("WIDTH_MODE") == Some(1);
        let angle = |column| row.real(column).map(f64::to_radians);
        Some(EndMeasures::Dovetail {
            length: row.real("DOVETAIL_LENGTH")?,
            width_bottom: row.real("WIDTH_BOTTOM")?,
            width_top: row.real("WIDTH_TOP").filter(|_| has_top),
            cone_angle: angle("CONE_ANGLE").filter(|_| !has_top),
            flank_angle: angle("FLANK_ANGLE")?,
            bottom: row.real("BACKCUT_BOTTOM").unwrap_or(0.0),
        })
    })?;

    let mut counterparts: HashMap<Vec<u8>, Vec<i64>> = HashMap::new();
    tables.each("CW3D_ENDTYPES_CONTACT_MODELS", |_, row| {
        if let (Some(used), Some(id)) = (row.bytes("ENDTYPE_USED_ID"), row.int("MODEL_ID")) {
            counterparts.entry(used).or_default().push(id);
        }
    })?;
    tables.each("CW3D_ENDTYPES_USED", |_, row| {
        let id = row.int("ENDTYPE_ID");
        let (Some(element), Some(end_type), Some(origin), Some(direction)) = (
            owner(row, elements),
            id.and_then(|id| end_types.get(&id)),
            vector(row, "ORIGIN_"),
            vector(row, "DIRECTION_"),
        ) else {
            return;
        };
        let end = match row.int("MAGIC_VALUE").filter(|_| element.axis.is_some()) {
            Some(1) => Some(AxisEnd::Start),
            Some(2) => Some(AxisEnd::End),
            _ => None,
        };
        match end {
            Some(AxisEnd::Start) => element.start_end_type = Some(end_type.clone()),
            Some(AxisEnd::End) => element.end_end_type = Some(end_type.clone()),
            None => {}
        }
        let measures = id.and_then(|id| measures.get(&id).copied());
        let used = row.bytes("GUID");
        element.end_types.push(EndTypeUse {
            end_type: end_type.clone(),
            measures: measures.unwrap_or(EndMeasures::Unknown),
            end,
            origin,
            direction,
            counterparts: used
                .and_then(|used| counterparts.get(&used).cloned())
                .unwrap_or_default(),
        });
    })
}

/// The data that depends on the kind of the element, from a table of its own per kind.
fn parts(tables: &mut Tables<'_>, elements: &mut BTreeMap<i64, Element>) -> Result<()> {
    tables.each("CW3D_ELE_LETTER", |db, row| {
        if let Some(element) = owner(row, elements) {
            element.text = db.blob_text(row, "TEXT").ok().flatten();
        }
    })?;
    tables.each("CW3D_ELE_AUX_POINTS", |_, row| {
        if let (Some(element), Some(point)) = (owner(row, elements), vector(row, "POSITION_")) {
            element.auxiliary = Some(Auxiliary::Point(point));
        }
    })?;
    tables.each("CW3D_ELE_AUX_LINES", |_, row| {
        if let (Some(element), Some(point), Some(direction)) = (
            owner(row, elements),
            vector(row, "POSITION_"),
            vector(row, "DIRECTION_"),
        ) {
            element.auxiliary = Some(Auxiliary::Line { point, direction });
        }
    })?;
    tables.each("CW3D_ELE_AUX_CIRCLES", |_, row| {
        if let (Some(element), Some(centre), Some(normal), Some(radius)) = (
            owner(row, elements),
            vector(row, "MIDPOINT_"),
            vector(row, "NORMAL_"),
            row.real("RADIUS"),
        ) {
            element.auxiliary = Some(Auxiliary::Circle {
                centre,
                normal,
                radius,
            });
        }
    })
}

/// The name of a section from the library: the first name in its description.
fn profile_name(xml: &str) -> Option<String> {
    let (_, rest) = xml.split_once("<name>")?;
    let (name, _) = rest.split_once("</name>")?;
    let name = quick_xml::escape::unescape(name).ok()?;
    Some(name.trim().to_owned()).filter(|name| !name.is_empty())
}

/// Three columns that end in `X`, `Y` and `Z`.
fn vector(row: &Row<'_>, prefix: &str) -> Option<Vector> {
    let part = |axis| row.real(&format!("{prefix}{axis}"));
    Some([part("X")?, part("Y")?, part("Z")?])
}

/// The point list: all x values, all y values, all z values, then one number per point that is not
/// understood. Anything else gives an empty list.
fn points(stored: &[u8]) -> Vec<Vector> {
    let count = stored.len() / 28;
    if !stored.len().is_multiple_of(28) {
        return Vec::new();
    }
    let value = |at: usize| {
        let bytes = stored.get(at * 8..at * 8 + 8)?;
        Some(f64::from_le_bytes(bytes.try_into().ok()?)).filter(|value| value.is_finite())
    };
    (0..count)
        .map(|at| Some([value(at)?, value(at + count)?, value(at + 2 * count)?]))
        .collect::<Option<_>>()
        .unwrap_or_default()
}

fn minus([ax, ay, az]: Vector, [bx, by, bz]: Vector) -> Vector {
    [ax - bx, ay - by, az - bz]
}

fn dot([ax, ay, az]: Vector, [bx, by, bz]: Vector) -> f64 {
    ax * bx + ay * by + az * bz
}

fn cross([ax, ay, az]: Vector, [bx, by, bz]: Vector) -> Vector {
    [ay * bz - az * by, az * bx - ax * bz, ax * by - ay * bx]
}

fn norm(v: Vector) -> f64 {
    dot(v, v).sqrt()
}

fn unit(v: Vector) -> Option<Vector> {
    let length = norm(v);
    (length > 1e-6).then(|| v.map(|part| part / length))
}

fn is_right_handed(frame: &Frame) -> bool {
    let near = |a: Vector, b: Vector| norm(minus(a, b)) < 1e-6;
    (norm(frame.x) - 1.0).abs() < 1e-6
        && (norm(frame.y) - 1.0).abs() < 1e-6
        && near(cross(frame.x, frame.y), frame.z)
}

fn stored_frame(origin: Vector, row: &Row<'_>) -> Option<Frame> {
    Some(Frame {
        origin,
        x: vector(row, "LOCAL_X_AXIS_")?,
        y: vector(row, "LOCAL_Y_AXIS_")?,
        z: vector(row, "LOCAL_Z_AXIS_")?,
    })
    .filter(is_right_handed)
}

/// The third point lies in height direction from the first.
fn frame_from_points(origin: Vector, end: Vector, up: Vector) -> Option<Frame> {
    let x = unit(minus(end, origin))?;
    let y = unit(cross(minus(up, origin), x))?;
    Some(Frame {
        origin,
        x,
        y,
        z: cross(x, y),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_frame_from_points_is_right_handed_or_absent() {
        // A beam along +Y with its height upwards: the width then points to -X, because
        // Z cross X = Y in a right-handed frame and (0,0,1) x (0,1,0) = (-1,0,0). The third point
        // is off the perpendicular on purpose; only its part across the axis counts.
        let origin = [10.0, 20.0, 30.0];
        let frame = frame_from_points(origin, [10.0, 3020.0, 30.0], [10.0, 25.0, 31.0]).unwrap();
        assert!(is_right_handed(&frame));
        for (found, expected) in [
            (frame.x, [0.0, 1.0, 0.0]),
            (frame.y, [-1.0, 0.0, 0.0]),
            (frame.z, [0.0, 0.0, 1.0]),
        ] {
            assert!(norm(minus(found, expected)) < 1e-12, "{found:?}");
        }
        // No length, or the third point on the axis: no frame.
        assert!(frame_from_points(origin, origin, [0.0; 3]).is_none());
        assert!(frame_from_points(origin, [10.0, 21.0, 30.0], [10.0, 29.0, 30.0]).is_none());
        // A mirrored frame is refused.
        assert!(!is_right_handed(&Frame {
            y: [1.0, 0.0, 0.0],
            ..frame
        }));
    }

    #[test]
    fn points_are_stored_by_coordinate() {
        // Two points (1, 3, 5) and (2, 4, 6): x values first, then y, then z, then two numbers.
        let mut stored: Vec<u8> = (1..=6).flat_map(|n| f64::from(n).to_le_bytes()).collect();
        stored.extend([0; 8]);
        assert_eq!(points(&stored), [[1.0, 3.0, 5.0], [2.0, 4.0, 6.0]]);
        assert!(points(&stored[1..]).is_empty());
        stored[..8].copy_from_slice(&f64::NAN.to_le_bytes());
        assert!(points(&stored).is_empty());
    }
}
