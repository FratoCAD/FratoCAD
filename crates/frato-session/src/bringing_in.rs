//! Bringing the parts of one drawing into another, wherever they come from: the clipboard, a file or the catalogue.
//! `taking_out.rs` makes such drawings. Nothing that is in the drawing changes. Specification:
//! `docs/specs/catalogue.md`, section 2.

use std::collections::{BTreeMap, BTreeSet};
use std::f64::consts::TAU;
use std::path::Path;

use frato_command::{
    CommandError, CommandGroup, CommandSpec, Fallback, Message, Outcome, ParamKind, ParamSpec,
    plural,
};
use frato_geom::DVec3;
use frato_materials::{Material, Materials};
use frato_timber::{Copies, ElementId, Model};
use serde_json::json;

use crate::aids::Aids;
use crate::commands::{model_error, refused};
use crate::constructions::{named, take_in};
use crate::detail_groups::MAX_GROUPS;
use crate::doc::{Doc, FileDoc, Opened, PartData};
use crate::modules::Module;
use crate::params::{Args, need};
use crate::plan_data::Plans;
use crate::recipe::Motion;
use crate::room_names::{MOST_NAMES, RoomName};
use crate::session::Session;
use crate::specs::{p, spec, t};
use crate::storey_names::stays_in;
use crate::taking_out::{base_of, material_names};
use crate::views::Views;

/// Smaller turns and shorter ways are none.
const LEAST: f64 = 1e-9;

pub(crate) static MODULE: Module = Module {
    specs: SPECS,
    run: |session, id, args| match id {
        "file.insert" => session.file_insert(args),
        "file.part" => session.file_part(args),
        _ => Err(CommandError::Unknown(id.to_owned())),
    },
    available: |_, _, _| Ok(()),
};

pub(crate) const TO: ParamSpec = p(
    "to",
    "Where the base point goes",
    "Wohin der Basispunkt kommt",
    ParamKind::Point,
    Fallback::Required,
);
pub(crate) const TURN: ParamSpec = p(
    "turn",
    "Turned by (seen from above, anticlockwise)",
    "Gedreht um (von oben gesehen, gegen den Uhrzeiger)",
    ParamKind::Angle,
    Fallback::Number(0.0),
);
pub(crate) const BASE: ParamSpec = p(
    "base",
    "Base point (where it is held)",
    "Basispunkt (woran es gehalten wird)",
    ParamKind::Point,
    Fallback::Optional,
);

static SPECS: &[CommandSpec] = &[
    spec(
        "file.insert",
        t("insert", "einfügen"),
        t("Insert drawing", "Zeichnung einfügen"),
        t(
            "Brings all parts of another drawing into this one, with their joints, walls and roofs. The drawing hangs at the cursor by its base point until it is placed.",
            "Holt alle Teile einer anderen Zeichnung in diese, mit Verbindungen, Wänden und Dächern. Die Zeichnung hängt mit ihrem Basispunkt am Zeiger, bis sie abgesetzt ist.",
        ),
        CommandGroup::File,
        None,
        &[
            p("path", "File", "Datei", ParamKind::Path, Fallback::Required),
            TO,
            TURN,
            BASE,
        ],
    ),
    spec(
        "file.part",
        t("partdata", "teildaten"),
        t("Drawing as a part", "Zeichnung als Teil"),
        t(
            "Sets the base point by which this drawing is held when it is brought into another one, and the remark that the catalogue shows. Both are saved with the drawing.",
            "Legt den Basispunkt fest, an dem diese Zeichnung gehalten wird, wenn man sie in eine andere holt, und die Bemerkung, die der Katalog zeigt. Beides wird mit der Zeichnung gespeichert.",
        ),
        CommandGroup::File,
        None,
        &[
            BASE,
            p(
                "remark",
                "Remark",
                "Bemerkung",
                ParamKind::Text,
                Fallback::Optional,
            ),
        ],
    ),
];

/// Where a drawing goes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Placing {
    /// Where its base point goes.
    pub to: DVec3,
    /// By how much it is turned about the vertical through its base point.
    pub turn: f64,
    /// Another base point than its own, where it was drawn.
    pub base: Option<DVec3>,
}

impl Placing {
    pub fn of(args: &Args) -> Result<Self, CommandError> {
        Ok(Self {
            to: need(args.vector("to"), "to")?,
            turn: args.number("turn").unwrap_or_default(),
            base: args.vector("base"),
        })
    }

    fn motions(&self, doc: &Doc) -> Vec<Motion> {
        let centre = self.base.unwrap_or_else(|| base_of(doc));
        let turned = self.turn.rem_euclid(TAU);
        let turn = (turned.min(TAU - turned) > LEAST).then_some(Motion::Turn {
            centre,
            axis: DVec3::Z,
            angle: self.turn,
        });
        let by = self.to - centre;
        let way = (by.length() > LEAST).then_some(Motion::Move(by));
        turn.into_iter().chain(way).collect()
    }
}

/// Puts all that `from` holds into the drawing. `profile` are the materials that the user keeps for all drawings.
pub(crate) fn bring_in(
    doc: &mut Doc,
    from: &Doc,
    placing: &Placing,
    profile: &Materials,
    outcome: &mut Outcome,
) -> Result<(), CommandError> {
    let notes = &mut outcome.notes;
    let motions = placing.motions(from);
    let mut model = from.model.clone();
    let ids: Vec<ElementId> = model.elements().map(|(id, _)| id).collect();
    if !ids.is_empty() {
        for motion in &motions {
            motion.apply(&mut model, &ids).map_err(model_error)?;
        }
        model.place_bores().map_err(model_error)?;
    }
    // What the drawing has is looked at before anything new is in it.
    let materials = settle_materials(doc, from, profile);
    let present: BTreeSet<String> = part_names(&doc.model);
    let new = part_names(&from.model);
    let old: BTreeSet<ElementId> = doc.model.elements().map(|(id, _)| id).collect();
    let old_units: BTreeSet<(u64, u32)> = doc.constructions.owners().into_values().collect();
    let copies = doc.model.take_in(&model).map_err(model_error)?;
    let numbers: BTreeMap<ElementId, ElementId> = copies.elements.iter().copied().collect();
    let (names, fields) = doc.names.take_in(&from.names, &numbers, &present, &new);
    say_different(&materials, &names, &fields, notes);
    settle_groups(doc, from, notes);
    doc.assemblies.take_in(&from.assemblies, &numbers)?;
    take_in_rooms(doc, from, &motions, notes);
    if !stays_in(motions.iter().map(Motion::up).sum()) {
        leave_storeys(&mut doc.model, &copies)?;
    }
    take_in(doc, from, &copies, motions, notes)?;
    doc.copy_fixings(Some(from), copies.elements.iter().copied())?;
    doc.copy_marks(Some(from), copies.elements.iter().copied());
    // Working out the walls and roofs anew may have made parts that did not come along. Those of a wall that was
    // here before belong to that one.
    let owners = doc.constructions.owners();
    let made = |id: &ElementId| owners.get(id).is_some_and(|unit| !old_units.contains(unit));
    let new: BTreeSet<ElementId> = copies.elements.iter().map(|(_, new)| *new).collect();
    let elements = doc.model.elements().map(|(id, _)| id);
    let elements = elements.filter(|id| new.contains(id) || !old.contains(id) && made(id));
    let elements: BTreeSet<ElementId> = elements.collect();
    let joints = doc.model.joints().filter(|joint| {
        let mut own = joint.elements().into_iter();
        own.all(|id| elements.contains(&id))
    });
    outcome.value = json!({
        "elements": elements.iter().map(|id| id.0).collect::<Vec<_>>(),
        "joints": joints.map(|joint| joint.id.0).collect::<Vec<_>>(),
    });
    Ok(())
}

/// The names of rooms go where their rooms go.
fn take_in_rooms(doc: &mut Doc, from: &Doc, motions: &[Motion], notes: &mut Vec<Message>) {
    let placed = |own: &RoomName| {
        let mut at = own.place();
        for motion in motions {
            at = motion.in_plan(at.truncate())?.extend(at.z + motion.up());
        }
        Some(RoomName {
            at: at.to_array(),
            ..own.clone()
        })
    };
    let free = MOST_NAMES.saturating_sub(doc.rooms.len());
    let names = from.rooms.iter().filter_map(placed).take(free);
    let before = doc.rooms.len();
    doc.rooms.extend(names);
    if doc.rooms.len() - before < from.rooms.len() {
        notes.push(Message::new(
            "Not all names of rooms came along.",
            "Nicht alle Raumnamen sind mitgekommen.",
        ));
    }
}

fn part_names(model: &Model) -> BTreeSet<String> {
    let all = model.elements();
    all.map(|(_, element)| element.attributes.name.clone())
        .collect()
}

/// Parts that stand in another storey than where they were drawn do not have the name of that one.
fn leave_storeys(model: &mut Model, copies: &Copies) -> Result<(), CommandError> {
    for (_, id) in &copies.elements {
        let own = model.element(*id);
        let Some(own) = own.filter(|own| !own.attributes.storey.is_empty()) else {
            continue;
        };
        let mut next = own.clone();
        next.attributes.storey.clear();
        model.replace_element(*id, next).map_err(model_error)?;
    }
    Ok(())
}

/// Takes in the rows of materials that change nothing for what is in the drawing, and answers the materials that
/// are something else here than where the parts come from.
fn settle_materials(doc: &mut Doc, from: &Doc, profile: &Materials) -> Vec<String> {
    // A price is what a workshop pays, and where a value comes from does not change it.
    let plain = |table: &Materials, name: &str| {
        table.find(name).map(|(row, _)| Material {
            price: None,
            source: String::new(),
            ..row.clone()
        })
    };
    let there = Materials::new(&from.materials, &[]);
    let (present, new) = (material_names(doc), material_names(from));
    let mut table = Materials::with_folder(&doc.materials, profile.profile(), profile.folder());
    for row in &from.materials {
        let is_there = doc
            .materials
            .iter()
            .any(|own| own.name.to_lowercase() == row.name.to_lowercase());
        let is_known = || {
            let finds = |name: &&String| {
                let found = there.find(name);
                found.is_some_and(|(found, _)| found.name == row.name)
            };
            let mut own = new.iter().filter(finds);
            own.all(|name| plain(&table, name) == plain(&there, name))
        };
        if is_there || doc.materials.len() >= frato_materials::MAX_ROWS || is_known() {
            continue;
        }
        let mut rows = doc.materials.clone();
        rows.push(row.clone());
        let next = Materials::with_folder(&rows, profile.profile(), profile.folder());
        if present
            .iter()
            .all(|name| plain(&table, name) == plain(&next, name))
        {
            doc.materials = rows;
            table = next;
        }
    }
    let differs = |name: &String| plain(&table, name) != plain(&there, name);
    new.into_iter().filter(differs).collect()
}

/// Takes in the groups of details that the drawing does not have.
fn settle_groups(doc: &mut Doc, from: &Doc, notes: &mut Vec<Message>) {
    let mut different = Vec::new();
    for group in &from.details.groups {
        match doc.details.by_id(&group.id) {
            Some(own) if !own.is_alike(group) => different.push(own.name.clone()),
            Some(_) => {}
            None if doc.details.groups.len() < MAX_GROUPS => {
                let group = doc.details.named(group.clone());
                doc.details.put(group);
            }
            None => different.push(group.name.clone()),
        }
    }
    say_own(
        &different,
        ("detail group", "detail groups"),
        ("Detailgruppe", "Detailgruppen"),
        notes,
    );
}

fn say_different(
    materials: &[String],
    names: &[String],
    fields: &[String],
    notes: &mut Vec<Message>,
) {
    say_own(
        materials,
        ("material", "materials"),
        ("Material", "Materialien"),
        notes,
    );
    say_own(names, ("name", "names"), ("Name", "Namen"), notes);
    say_own(
        fields,
        ("own field", "own fields"),
        ("eigenes Feld", "eigene Felder"),
        notes,
    );
}

/// Says that the values of this drawing count for something and not those that came along.
fn say_own(what: &[String], en: (&str, &str), de: (&str, &str), notes: &mut Vec<Message>) {
    let count = what.len();
    if count == 0 {
        return;
    }
    let (list, liste) = named(what.iter().map(|own| (own.clone(), own.clone())));
    let en = frato_command::plural(count, en.0, en.1);
    let de = frato_command::plural(count, de.0, de.1);
    notes.push(Message::new(
        format!("Different where the parts come from; the values of this drawing count ({count} {en}): {list}"),
        format!("Dort, wo die Teile herkommen, anders; es gelten die Werte dieser Zeichnung ({count} {de}): {liste}"),
    ));
}

impl Session {
    /// Reads a drawing that is to be brought in, with all the checks of a file that is opened.
    pub(crate) fn read_part(&self, path: &Path) -> Result<(Opened, Vec<Message>), CommandError> {
        if let Some(ending) = path.extension().and_then(|ending| ending.to_str())
            && !ending.eq_ignore_ascii_case("frato")
        {
            return Err(refused(
                "Only drawings of this program (.frato) can be inserted. Files of other programs are read with `import`, `cadwork` or `dxf`.",
                "Einfügen lassen sich nur Zeichnungen dieses Programms (.frato). Dateien anderer Programme liest man mit „einlesen“, „cadwork“ oder „dxf“ ein.",
            ));
        }
        let loaded = self.format.load::<FileDoc>(path);
        let loaded = loaded.map_err(|error| CommandError::Refused(error.message().clone()))?;
        Ok(Opened::with_remarks(loaded.package))
    }

    /// Places a drawing as one step.
    pub(crate) fn place(
        &mut self,
        step: Message,
        from: &Doc,
        placing: &Placing,
        remarks: Vec<Message>,
    ) -> Result<Outcome, CommandError> {
        if from.model.elements().next().is_none() && from.constructions.is_empty() {
            return Err(refused(
                "There are no parts in it.",
                "Darin sind keine Teile.",
            ));
        }
        let profile = self.materials.clone();
        let mut outcome = self.bring(step, None, |doc, outcome| {
            bring_in(doc, from, placing, &profile, outcome)
        })?;
        outcome.notes.splice(0..0, remarks);
        Ok(outcome)
    }

    fn file_insert(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let path = need(args.text("path"), "path")?;
        let placing = Placing::of(args)?;
        let (from, mut remarks) = self.read_part(Path::new(path))?;
        let doc = &from.doc;
        if doc.plans != Plans::default()
            || doc.aids != Aids::default()
            || doc.views != Views::default()
        {
            remarks.push(Message::new(
                "Plans laid under, construction aids and saved views of the file stay behind.",
                "Unterlegte Pläne, Hilfslinien und gemerkte Ansichten der Datei bleiben zurück.",
            ));
        }
        if !doc.drawings.is_empty() {
            let count = doc.drawings.len();
            remarks.push(Message::new(
                format!(
                    "The file has {count} {} of its own, which {} not brought along.",
                    plural(count, "plan", "plans"),
                    plural(count, "is", "are"),
                ),
                format!(
                    "Die Datei hat {count} {}, {} nicht {}.",
                    plural(count, "eigenen Plan", "eigene Pläne"),
                    plural(count, "der", "die"),
                    plural(count, "mitkommt", "mitkommen"),
                ),
            ));
        }
        let step = Message::new("Insert drawing", "Zeichnung einfügen");
        self.place(step, doc, &placing, remarks)
    }

    fn file_part(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let base = args.vector("base");
        let remark = args.text("remark").map(PartData::remark);
        let step = Message::new("Drawing as a part", "Zeichnung als Teil");
        let mut outcome = self.edit(step, None, move |doc, _| {
            doc.part.base = base.or(doc.part.base);
            doc.part.remark = remark.unwrap_or(std::mem::take(&mut doc.part.remark));
            Ok(())
        })?;
        let doc = self.history.state();
        let (at, remark) = (base_of(doc), &doc.part.remark);
        outcome.value = json!({ "base": at, "remark": remark });
        Ok(outcome)
    }
}
