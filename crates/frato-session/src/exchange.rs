//! STEP, IFC and BTLx: the drawing for other programs.

use std::collections::hash_map::RandomState;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::hash::{BuildHasher, Hasher};
use std::path::PathBuf;
use std::sync::Arc;

use frato_command::coverage::{Coverage, Decision};
use frato_command::{
    CommandError, CommandGroup, CommandSpec, Fallback, Language, Message, Outcome, ParamKind,
    ParamSpec, plural,
};
use frato_geom::{Cut, DVec3, Frame, Mesh, Shape};
use frato_io_btlx::{BtlxProject, Equal, NailKind, NailRow, Positions, finished};
use frato_io_ifc::{
    Attribute, AttributeValue, Body, Bore, Drill, ElementClass, ExportElement, ExportHardware,
    ExportSettings, Fastening as IfcFastening, HardwareKind, Role as IfcRole,
    Section as IfcSection, Storey, export_ifc,
};
use frato_lists::{IdentitySettings, Twin, glob, identical_twins};
use frato_materials::Filling;
use frato_timber::{
    Element, ElementId, FastenerKind, JointParams, Kind, Model, Part, PartCut, Role, Section,
};
use frato_wall::FixingKind;
use serde_json::{Value, json};

use crate::building::Mark;
use crate::checks::{guarded, parallel};
use crate::commands::{busy, list_error, not_built, refused, write_file};
use crate::doc::PRODUCTION;
use crate::flat_sides;
use crate::geometry::{Evaluated, Geometry, GeometryError, Solid, StepHead, StepItem};
use crate::hardware::{FastenerItem, Hardware, Piece};
use crate::ifc_assemblies;
use crate::ifc_wholes;
use crate::lists::{MOST_NAMED, never_made};
use crate::modules::Module;
use crate::names::material_colour;
use crate::params::{Args, bad, need, shorten};
use crate::plans::{names_of, whole_names};
use crate::session::Session;
use crate::sheathing_rows::SheathingRow;
use crate::sheets::LANGUAGES;
use crate::specs::{ELEMENTS, p, spec, t};
use crate::storey_names::{IN_STOREY, Levels, storeys};
use crate::views::{IN_VIEW, PARTS, among};

pub(crate) static MODULE: Module = Module {
    specs: SPECS,
    run: |session, id, args| match id {
        "file.export_step" => session.export_step(args),
        "file.export_ifc" => session.export_ifc(args),
        "file.import_ifc" => session.import_ifc(args),
        "file.export_btlx" => session.export_btlx(args),
        _ => Err(CommandError::Unknown(id.to_owned())),
    },
    available: |session, id, _| match id {
        "file.import_ifc" => Ok(()),
        _ => session.need_elements(),
    },
};

#[derive(PartialEq)]
enum NotSawn {
    Existing,
    Demolished,
    Solid,
    Auxiliary,
    Shape,
    Unbuilt,
    Material(String),
}

pub(crate) const AUXILIARY: ParamSpec = p(
    "auxiliary",
    "Also envelopes, openings and auxiliary solids",
    "Auch Hüllen, Öffnungen und Hilfskörper",
    ParamKind::Flag,
    Fallback::Flag(false),
);

pub(crate) const HARDWARE: ParamSpec = p(
    "hardware",
    "Also bolts, screws, dowels and steel plates",
    "Auch Bolzen, Schrauben, Stabdübel und Stahlbleche",
    ParamKind::Flag,
    Fallback::Flag(true),
);

static SPECS: &[CommandSpec] = &[
    spec(
        "file.export_step",
        t("step", "step"),
        t("Export STEP", "STEP ausgeben"),
        t(
            "Writes all elements, cut as they are, as one STEP file, with their bolts, screws, dowels and steel plates. Envelopes of walls, openings and auxiliary solids stay out unless `auxiliary` is on. With `bores` off the timbers have no round or slotted holes.",
            "Schreibt alle Hölzer, so geschnitten wie sie sind, als eine STEP-Datei, dazu Bolzen, Schrauben, Stabdübel und Stahlbleche. Hüllen von Wänden, Öffnungen und Hilfskörper bleiben weg, wenn `auxiliary` nicht an ist. Ohne `bores` haben die Hölzer keine runden Löcher oder Langlöcher.",
        ),
        CommandGroup::File,
        None,
        &[
            p("path", "File", "Datei", ParamKind::Path, Fallback::Required),
            PARTS,
            IN_STOREY,
            IN_VIEW,
            HARDWARE,
            AUXILIARY,
            p(
                "bores",
                "Also the round and slotted holes in the timbers",
                "Auch die runden Löcher und Langlöcher in den Hölzern",
                ParamKind::Flag,
                Fallback::Flag(true),
            ),
        ],
    ),
    spec(
        "file.export_ifc",
        t("ifc", "ifc"),
        t("Export IFC", "IFC ausgeben"),
        t(
            "Writes all elements with names, materials, numbers and attributes as an IFC4 file for other building programs, with their bolts, screws, dowels and steel plates. Envelopes of walls, openings and auxiliary solids stay out unless `auxiliary` is on.",
            "Schreibt alle Hölzer mit Namen, Material, Nummern und Attributen als IFC4-Datei für andere Bauprogramme, dazu Bolzen, Schrauben, Stabdübel und Stahlbleche. Hüllen von Wänden, Öffnungen und Hilfskörper bleiben weg, wenn `auxiliary` nicht an ist.",
        ),
        CommandGroup::File,
        None,
        &[
            p("path", "File", "Datei", ParamKind::Path, Fallback::Required),
            PARTS,
            IN_STOREY,
            IN_VIEW,
            HARDWARE,
            AUXILIARY,
        ],
    ),
    spec(
        "file.export_btlx",
        t("btlx", "btlx"),
        t("Export BTLx", "BTLx ausgeben"),
        t(
            "Writes the timbers and the boards of wood with their joints as a BTLx file for machines and other timber programs. Parts of metal, gypsum, glass and the like stay out unless `all` is on. Demolished parts stay out too, and existing ones unless you select them. `material`, `name` and `element` pick the parts for one machine. Joints that cannot be written are named.",
            "Schreibt die Hölzer und Holzplatten mit ihren Verbindungen als BTLx-Datei für Abbundmaschinen und andere Holzbauprogramme. Teile aus Metall, Gips, Glas und dergleichen bleiben weg, wenn `all` nicht an ist. Abbruch bleibt auch weg, ebenso Bestand, den du nicht auswählst. Mit `material`, `name` und `element` wählst du die Teile für eine Maschine. Verbindungen, die sich nicht schreiben lassen, werden genannt.",
        ),
        CommandGroup::File,
        None,
        &[
            ELEMENTS,
            p("path", "File", "Datei", ParamKind::Path, Fallback::Required),
            p(
                "language",
                "Language of the file",
                "Sprache der Datei",
                ParamKind::Choice(&LANGUAGES),
                Fallback::Optional,
            ),
            p(
                "all",
                "Also parts of metal, gypsum and other materials that are no wood",
                "Auch Teile ohne Holz, etwa aus Metall oder Gips",
                ParamKind::Flag,
                Fallback::Flag(false),
            ),
            p(
                "material",
                "Only this material (OSB* is all that begins so; several with a semicolon)",
                "Nur dieses Material (OSB* ist jedes, das so anfängt; mehrere mit Strichpunkt)",
                ParamKind::Text,
                Fallback::Optional,
            ),
            p(
                "name",
                "Only parts with this name (* and semicolon as with the material)",
                "Nur Teile mit diesem Namen (* und Strichpunkt wie beim Material)",
                ParamKind::Text,
                Fallback::Optional,
            ),
            p(
                "element",
                "Only this element: its number or its name (* and semicolon as with the material)",
                "Nur dieses Element: seine Nummer oder sein Name (* und Strichpunkt wie beim Material)",
                ParamKind::Text,
                Fallback::Optional,
            ),
        ],
    ),
    spec(
        "file.import_ifc",
        t("import", "einlesen"),
        t("Read IFC", "IFC einlesen"),
        t(
            "Adds the parts of an IFC file to this drawing. What is no plain beam or panel keeps its shape as a body. Walls, slabs and windows of an architect come along as an assembly that is in no list.",
            "Fügt die Bauteile einer IFC-Datei in diese Zeichnung ein. Was kein einfacher Balken und keine Platte ist, behält seine Form als Körper. Wände, Decken und Fenster eines Architekten kommen als Baugruppe mit, die in keiner Liste steht.",
        ),
        CommandGroup::File,
        None,
        &[p(
            "path",
            "File",
            "Datei",
            ParamKind::Path,
            Fallback::Required,
        )],
    ),
];

/// The key in the file under which a drawing keeps its own name for other programs.
const DOCUMENT_ID: &str = "document_id";

/// One line for what stays out on purpose, among the messages only.
pub(crate) fn kept_out(count: usize) -> Option<Message> {
    (count > 0).then(|| {
        Message::new(
            format!("Not in the file, as in the lists: envelopes, openings and auxiliary solids ({count})."),
            format!("Wie in den Listen nicht in der Datei: Hüllen, Öffnungen und Hilfskörper ({count})."),
        )
    })
}

/// One line for the holes that somebody did not want.
fn no_bores(count: usize) -> Option<Message> {
    (count > 0).then(|| {
        Message::new(
            format!("Not in the file, as you asked: bores ({count})."),
            format!("Wie gewünscht nicht in der Datei: Bohrungen ({count})."),
        )
    })
}

/// The plate of a fastener takes a block, only its slotted holes and countersinks take prisms.
pub(crate) fn slotted_hole(model: &Model, cut: &PartCut) -> bool {
    matches!(cut.cut, Cut::Remove(Shape::Prism { .. }))
        && matches!(model.joint(cut.joint).map(|j| &j.params),
            Some(JointParams::Fastener(p)) if p.parts.slot.is_some())
}

/// The notch for a round timber is as round as a bore and is none.
fn is_bore(model: &Model, cut: &PartCut) -> bool {
    let joint = model.joint(cut.joint);
    slotted_hole(model, cut)
        || (matches!(cut.cut, Cut::Remove(Shape::Cylinder { .. }))
            && !joint.is_some_and(|joint| matches!(joint.params, JointParams::Notch(_))))
}

/// The part without these of its cuts.
fn before_boring(
    part: &Part,
    bores: &[usize],
    geometry: &dyn Geometry,
) -> Result<Arc<Evaluated>, Message> {
    let mut part = part.clone();
    let cuts = part.cuts.into_iter().enumerate();
    let kept = cuts.filter(|(at, _)| !bores.contains(at));
    part.cuts = kept.map(|(_, cut)| cut).collect();
    guarded(|| geometry.evaluate(&part)).map(Arc::new)
}

/// The parts that a file is about; `None` for all.
pub(crate) struct OnlyParts(Option<BTreeSet<ElementId>>);

impl OnlyParts {
    pub fn has(&self, id: ElementId) -> bool {
        self.0.as_ref().is_none_or(|only| only.contains(&id))
    }

    pub fn is_all(&self) -> bool {
        self.0.is_none()
    }
}

/// Nobody wants an empty file.
pub(crate) fn need_some(written: usize, kept_out: usize) -> Result<(), CommandError> {
    if written == 0 && kept_out > 0 {
        return Err(refused(
            "There are only envelopes, openings and auxiliary solids here. Switch on `auxiliary` to write them.",
            "Hier gibt es nur Hüllen, Öffnungen und Hilfskörper. Mit `auxiliary` werden sie mitgeschrieben.",
        ));
    }
    Ok(())
}

impl Session {
    /// The parts that somebody wants in a file, or `None` for all of them.
    pub(crate) fn parts_for_file(&self, args: &Args) -> Result<OnlyParts, CommandError> {
        let only = self.parts_meant(among(args), args.text("storey"), args.text("view"))?;
        if only.as_ref().is_some_and(BTreeSet::is_empty) {
            return Err(refused(
                "No part fits this choice, so there is nothing to write.",
                "Kein Teil passt zu dieser Auswahl, deshalb gibt es nichts zu schreiben.",
            ));
        }
        Ok(OnlyParts(only))
    }

    /// One timber must pass every filter. Use the actual written parts, not
    /// separate witnesses for selection, auxiliary status and a sound body.
    pub(crate) fn hardware_for<T>(
        &self,
        args: &Args,
        with_auxiliary: bool,
        written: impl IntoIterator<Item = u64>,
        row: impl Fn(FastenerItem, u64) -> T,
    ) -> Result<Vec<T>, CommandError> {
        let items = match (args.flag("hardware"), with_auxiliary) {
            (Some(false), _) => return Ok(Vec::new()),
            (_, true) => self.fasteners()?,
            (_, false) => self.built_fasteners()?,
        };
        let written: BTreeSet<_> = written.into_iter().collect();
        let mut hardware = Vec::new();
        let mut slots = HashMap::new();
        for item in items {
            // Keep the complete file's IFC order, including plates. A shaft's
            // line alone would collide with its plate.
            let slot = slots.entry(item.joint).or_insert(0_u64);
            if item.elements.iter().any(|id| written.contains(id)) {
                hardware.push(row(item, *slot));
            }
            *slot += 1;
        }
        Ok(hardware)
    }

    /// What the drawing is called in other programs.
    pub(crate) fn title(&self) -> String {
        let project = &self.history.state().project;
        if !project.name.is_empty() {
            return project.name.clone();
        }
        let stem = self.path.as_ref().and_then(|path| path.file_stem());
        stem.map_or_else(|| "FratoCAD".into(), |name| name.to_string_lossy().into())
    }

    fn export_step(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let path = PathBuf::from(need(args.text("path"), "path")?);
        let (plan, geometry) = self
            .with_engine(|engine| {
                engine.wait_for_parts();
                (engine.plan().cloned(), Arc::clone(engine.geometry()))
            })
            .ok_or_else(busy)?;
        let doc = self.history.state();
        let plan = plan.ok_or_else(busy)?;
        let mut names = Vec::new();
        let mut solids = Vec::new();
        let with_auxiliary = args.flag("auxiliary") == Some(true);
        let only = self.parts_for_file(args)?;
        let (mut lacking, mut out) = (Vec::new(), 0);
        let bought = doc.bought();
        let twins = self.twins();
        // The first part of each number among its equals, and its frame in that of the first of them.
        let mut firsts = HashMap::new();
        // Those without their holes, one for all that are cut alike and have the same cuts for holes.
        let mut unbored = HashMap::new();
        let mut bores = 0;
        let mut included = Vec::new();
        let mut written = Vec::new();
        for planned in plan.parts.iter().filter(|part| only.has(part.id)) {
            let element = doc.model.element(planned.id);
            if !with_auxiliary && element.is_some() && !doc.is_built(planned.id, &bought) {
                out += 1;
                continue;
            }
            included.push(planned.id);
            let Some(mut done) = self
                .with_engine(|engine| engine.evaluated(&planned.key).cloned())
                .ok_or_else(busy)?
            else {
                lacking.push(planned.id);
                continue;
            };
            if args.flag("bores") == Some(false) {
                let cuts = planned.part.cuts.iter().enumerate();
                let own = cuts.filter(|(_, cut)| is_bore(&doc.model, cut));
                let own: Vec<usize> = own.map(|(at, _)| at).collect();
                if !own.is_empty() {
                    bores += own.len();
                    let whole = unbored
                        .entry((planned.key.clone(), own))
                        .or_insert_with_key(|(_, own)| {
                            before_boring(&planned.part, own, geometry.as_ref())
                        });
                    let whole = whole.as_ref();
                    done = Arc::clone(whole.map_err(|_| not_built(&doc.model, planned.id))?);
                }
            }
            if !done.is_solid() {
                lacking.push(planned.id);
                continue;
            }
            let Some(element) = element else { continue };
            let number = doc.number(PRODUCTION, planned.id);
            let like = twins.get(&planned.id).and_then(|(to, seen)| {
                let first = firsts.entry((number, *to)).or_insert((names.len(), *seen));
                let (at, first) = *first;
                (at < names.len()).then_some((at, first.relative(seen).ok()?))
            });
            let mut name = element.attributes.name.clone();
            if name.is_empty() {
                // One number is one part, so it has one name.
                let first = like.filter(|_| number.is_some());
                let first = first.and_then(|(at, _)| names.get(at));
                name = first.map_or_else(|| planned.id.code(), |(name, _)| String::clone(name));
            }
            names.push((name, number.map_or_else(String::new, |n| n.to_string())));
            written.push(planned.id.0);
            solids.push((done, element.frame, like));
        }
        let missing = self.missing_solids("STEP", &lacking);
        if names.is_empty()
            && let Some(reason) = missing
        {
            return Err(refused(
                format!("Nothing was written. {}", reason.en),
                format!("Es wurde nichts geschrieben. {}", reason.de),
            ));
        }
        need_some(names.len(), out)?;
        let parts = names.len();
        let hardware = self.hardware_for(args, with_auxiliary, written, |item, _| item)?;
        let steel = steel(&hardware, geometry.as_ref(), self.csv.language);
        let steel_items = steel.solids.iter().map(|(name, solid, frame)| StepItem {
            name,
            number: "",
            solid,
            frame,
            like: None,
        });
        let items: Vec<StepItem<'_>> = names
            .iter()
            .zip(&solids)
            .map(|((name, number), (done, frame, like))| StepItem {
                name,
                number,
                solid: &done.solid,
                frame,
                like: *like,
            })
            .chain(steel_items)
            .collect();
        let file_name = path.file_name().unwrap_or_default().to_string_lossy();
        let head = StepHead {
            assembly: &self.title(),
            file_name: &file_name,
            time: &crate::sheets::local_time("%Y-%m-%dT%H:%M:%S"),
        };
        let text = geometry.step(&head, &items).map_err(|error| {
            refused(
                format!("The STEP file could not be made: {}", error.message),
                format!("Die STEP-Datei ließ sich nicht erzeugen: {}", error.german),
            )
        })?;
        write_file(&path, text.as_bytes())?;
        let mut outcome = Outcome {
            value: json!({"parts": parts, "hardware": hardware.len()}),
            details: kept_out(out).into_iter().chain(no_bores(bores)).collect(),
            ..Outcome::default()
        };
        outcome.notes.extend(doc.output("all", included).1);
        if let Some(error) = &steel.error {
            let error = error.text();
            outcome.notes.push(Message::new(
                format!(
                    "Bolts, screws or plates are missing in the STEP file: {}. {}",
                    steel.missing, error.en
                ),
                format!(
                    "In der STEP-Datei fehlen Bolzen, Schrauben oder Bleche: {}. {}",
                    steel.missing, error.de
                ),
            ));
        }
        outcome.notes.extend(missing);
        Ok(outcome)
    }

    fn missing_solids(&self, format: &str, lacking: &[ElementId]) -> Option<Message> {
        (!lacking.is_empty()).then(|| {
            let model = &self.history.state().model;
            let named = lacking.iter().take(MOST_NAMED).map(|id| {
                let (name, why) = (model.called(*id), self.why_no_solid(*id));
                (
                    format!("{name} ({})", why.en),
                    format!("{name} ({})", why.de),
                )
            });
            let rest = lacking.len().saturating_sub(MOST_NAMED);
            let more =
                (rest > 0).then(|| (format!("and {rest} more"), format!("und {rest} weitere")));
            let (en, de): (Vec<String>, Vec<String>) = named.chain(more).unzip();
            Message::new(
                format!(
                    "Not in the {format} file, without a solid: {}.",
                    en.join(", ")
                ),
                format!(
                    "Nicht in der {format}-Datei, ohne Körper: {}.",
                    de.join(", ")
                ),
            )
        })
    }

    pub(crate) fn export_ifc(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let path = PathBuf::from(need(args.text("path"), "path")?);
        let named = storeys(self.history.state());
        let levels = named.is_empty().then(|| Levels::of(self.history.state()));
        let storeys = match &levels {
            Some(levels) => levels.named(self.csv.language),
            None => named,
        };
        let storey = |(name, elevation): &(String, f64)| Storey {
            name: name.clone(),
            elevation: Some(*elevation),
        };
        let settings = ExportSettings {
            document_id: self.document_id(),
            project_name: self.title(),
            address: self.history.state().project.site.clone(),
            timestamp: crate::sheets::local_time("%Y-%m-%dT%H:%M:%S"),
            storeys: storeys.iter().map(storey).collect(),
            is_unnamed: levels.is_some(),
            ..ExportSettings::default()
        };
        let (plan, geometry) = self
            .with_engine(|engine| {
                engine.wait_for_parts();
                (engine.plan().cloned(), Arc::clone(engine.geometry()))
            })
            .ok_or_else(busy)?;
        let plan = plan.ok_or_else(busy)?;
        let doc = self.history.state();
        let mut names = doc.names.resolver();
        let with_auxiliary = args.flag("auxiliary") == Some(true);
        let only = self.parts_for_file(args)?;
        let mut out = 0;
        let bought = doc.bought();
        let mut lacking = Vec::new();
        let mut chosen = Vec::new();
        let fastening = self.fastening();
        let sawn = self.finished_lengths();
        for planned in plan.parts.iter().filter(|part| only.has(part.id)) {
            let Some(element) = doc.model.element(planned.id) else {
                continue;
            };
            if !with_auxiliary && !doc.is_built(planned.id, &bought) {
                out += 1;
                continue;
            }
            let Some(done) = self
                .with_engine(|engine| engine.evaluated(&planned.key).cloned())
                .ok_or_else(busy)?
            else {
                lacking.push(planned.id);
                continue;
            };
            let seats = flat_sides::seats(&doc.model, &planned.part);
            chosen.push((planned, element, done, seats));
        }
        // Equal parts share their shape, and the kernel makes several at a time.
        let mut shapes = HashMap::new();
        let mut firsts = Vec::new();
        for (planned, _, done, seats) in &chosen {
            shapes.entry((&planned.key, seats)).or_insert_with(|| {
                firsts.push((&planned.part, done, seats));
                firsts.len() - 1
            });
        }
        let meshes = parallel(firsts.len(), |at| {
            let (part, done, seats) = firsts.get(at)?;
            let is_written = done.is_solid() && !part.cuts.is_empty();
            Some(match is_written {
                true => flat_sides::mesh_of(geometry.as_ref(), part, seats, done),
                false => Arc::clone(&done.mesh),
            })
        });
        let mut rows = Vec::with_capacity(chosen.len());
        let mut boxes = Vec::new();
        let mut unweighed = Vec::new();
        let mut blanks = HashMap::new();
        for (planned, element, done, seats) in &chosen {
            let mesh = shapes.get(&(&planned.key, seats));
            let mesh = mesh.and_then(|at| meshes.get(*at)?.as_ref());
            let mesh = mesh.ok_or_else(|| not_built(&doc.model, planned.id))?;
            let number = doc.number(PRODUCTION, planned.id);
            let row = export_row(planned.id, element, &planned.part, mesh, number)
                .map_err(crate::commands::geometry_error)?;
            let text = |(name, value)| Attribute {
                name,
                value: AttributeValue::Text(value),
            };
            let values = doc.own_values(planned.id, element).into_iter();
            let entity = names.settings(&element.attributes.name).ifc;
            let colour = names.colour_of(&element.attributes);
            let mut names = storeys.iter().map(|(name, _)| name);
            let sawn_length = sawn.get(&planned.id).copied();
            let net_volume = done.known_volume();
            let mut cross_section = element.profile().map(|profile| profile.area());
            let material = self
                .materials
                .find(&element.attributes.material)
                .map(|(m, _)| m);
            let density = material.map(|m| m.density).filter(|kg| *kg > 0.0);
            if cross_section.is_none()
                && matches!(element.kind, Kind::Body(_))
                && material.is_none_or(|m| m.kind == frato_materials::Kind::Steel)
            {
                let name = |parts: &mut Vec<String>| match parts.len().cmp(&MOST_NAMED) {
                    std::cmp::Ordering::Less => parts.push(doc.model.called(planned.id)),
                    std::cmp::Ordering::Equal => parts.push("…".to_owned()),
                    std::cmp::Ordering::Greater => {}
                };
                if density.is_none() {
                    name(&mut unweighed);
                }
                // The imported body is the blank, even when the grade is
                // unknown. A later bore reduces only its net weight.
                let gross = if planned.part.cuts.is_empty() {
                    net_volume
                } else {
                    *blanks.entry(&planned.key).or_insert_with(|| {
                        let mut blank = planned.part.as_ref().clone();
                        blank.cuts.clear();
                        guarded(|| geometry.evaluate(&blank)).ok()?.known_volume()
                    })
                };
                let length = sawn_length.unwrap_or(row.length);
                if let Some(volume) = gross.filter(|_| length > 0.0) {
                    cross_section = Some(volume / length);
                } else {
                    name(&mut boxes);
                }
            }
            rows.push(ExportElement {
                attributes: values.map(text).collect(),
                storey: match &levels {
                    Some(levels) => Some(levels.place(planned.id, element)),
                    None => names.position(|name| *name == element.attributes.storey),
                },
                net_volume,
                sawn_length,
                cross_section,
                fastening: fastening.sheets.get(&planned.id).map(|own| IfcFastening {
                    text: own.text(self.csv.language),
                    count: own.count(),
                }),
                density,
                entity: entity.and_then(|setting| setting.class()),
                colour,
                bores: bores_of(&doc.model, element, &planned.part, &row.frame),
                role: match doc.role(element) {
                    _ if bought.contains(&planned.id) => IfcRole::Bought,
                    Role::Auxiliary => IfcRole::Auxiliary,
                    Role::Production => IfcRole::Made,
                },
                material_colour: Some(material_colour(&element.attributes, &self.materials)),
                ..row
            });
        }
        let missing = self.missing_solids("IFC", &lacking);
        if rows.is_empty()
            && let Some(reason) = missing
        {
            return Err(refused(
                format!("Nothing was written. {}", reason.en),
                format!("Es wurde nichts geschrieben. {}", reason.de),
            ));
        }
        need_some(rows.len(), out)?;
        let mut wholes = ifc_wholes::gather(doc, &mut rows);
        let assemblies = ifc_assemblies::add(
            &doc.assemblies,
            only.is_all() && lacking.is_empty(),
            &mut rows,
            &mut wholes,
        );
        let written = rows.iter().map(|row| row.id);
        let hardware = self.hardware_for(args, with_auxiliary, written, |item, slot| {
            hardware_row(&item, slot, self.csv.language)
        })?;
        let mut bytes = Vec::new();
        export_ifc(&settings, &wholes, &rows, &hardware, &mut bytes).map_err(|error| {
            refused(
                format!("The IFC file could not be made: {error}"),
                format!("Die IFC-Datei ließ sich nicht erzeugen: {}", error.german()),
            )
        })?;
        write_file(&path, &bytes)?;
        Ok(Outcome {
            value: json!({
                "parts": rows.len(),
                "hardware": hardware.len(),
                "assemblies": assemblies.written,
            }),
            notes: assemblies.left_out().into_iter().chain(missing).chain(doc.output("all",chosen.iter().map(|(p, ..)|p.id)).1).chain((!boxes.is_empty()).then(|| {
                let parts = boxes.join(", ");
                Message::new(
                    format!("{parts}: no volume for the imported body. Gross quantities use its box."),
                    format!("{parts}: Kein Volumen für den eingelesenen Körper. Die Bruttowerte gelten für den umschließenden Quader."),
                )
            })).chain((!unweighed.is_empty()).then(|| {
                let parts = unweighed.join(", ");
                Message::new(
                    format!("{parts}: no density for the material. No weight was written."),
                    format!("{parts}: Die Rohdichte des Materials fehlt. Es wurde kein Gewicht geschrieben."),
                )
            })).collect(),
            details: kept_out(out)
                .into_iter()
                .chain(assemblies.placed_otherwise())
                .collect(),
            ..Outcome::default()
        })
    }

    /// The timbers as BTLx. The notes name what the export leaves out, each kind once with its
    /// count, after one line that says so.
    pub(crate) fn export_btlx(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let path = PathBuf::from(need(args.text("path"), "path")?);
        let selected = args.elements("elements").unwrap_or_default();
        let scope: BTreeSet<_> = selected.iter().copied().collect();
        let german = args.language().unwrap_or(self.csv.language) == Language::German;
        // Use the finished spans of the lists. Panels have no span, even with a sound solid.
        let spans = self.finished_spans();
        let plan = self.with_engine(|engine| engine.plan().cloned());
        let plan = plan.flatten().ok_or_else(busy)?;
        let all: Vec<Part> = plan
            .parts
            .iter()
            .map(|planned| match spans.get(&planned.id) {
                Some(span) => finished(&planned.part, *span),
                None => (*planned.part).clone(),
            })
            .collect();
        let project = BtlxProject {
            document_id: self.exchange_id(),
            name: self.title(),
            program_version: env!("CARGO_PKG_VERSION").to_owned(),
            language: if german { "de" } else { "en" }.to_owned(),
            timestamp: crate::sheets::local_time("%Y-%m-%dT%H:%M:%S"),
            ..BtlxProject::default()
        };
        let in_scope = |part: &&Part| scope.is_empty() || scope.contains(&part.element);
        let parts: Vec<Part> = all.iter().filter(in_scope).cloned().collect();
        let (mut parts, passed) = self.picked(parts, args)?;
        let coverage = Coverage::new(parts.iter().map(|part| part.element), []);
        let doc = self.history.state();
        // The saw would cut them a second time. Whoever picks existing timbers wants them all the same.
        let policy = if scope.is_empty() {
            "btlx"
        } else {
            "btlx_chosen"
        };
        let mut model = doc.model_with_roles();
        doc.fill_in(&mut model);
        // As in the production list: an old window is not counted among the parts.
        let is_made = |part: &&Part| {
            let element = model.element(part.element);
            element.is_none_or(|own| own.role != Role::Auxiliary)
        };
        let made: Vec<_> = parts.iter().filter(is_made).map(|p| p.element).collect();
        let (omitted, _) = doc.output(policy, made.iter().copied());
        parts.retain(|p| !omitted.contains(&p.element));
        let marks = doc.part_marks();
        let mut left: Vec<_> = omitted
            .iter()
            .map(|&id| match marks.get(&id) {
                Some(Mark::Existing) => (id, NotSawn::Existing),
                _ => (id, NotSawn::Demolished),
            })
            .collect();
        let has_existing = left.iter().any(|(_, why)| *why == NotSawn::Existing);
        if !omitted.is_empty() && !parts.iter().any(|part| is_made(&part)) {
            let (en, de) = if has_existing {
                (
                    "Nothing new to cut here, only existing or demolished parts. No BTLx file written. Select existing timbers to write them.",
                    "Hier gibt es nichts Neues zu schneiden, nur Bestand oder Abbruch. Keine BTLx-Datei geschrieben. Wähle Hölzer aus dem Bestand, dann kommen sie hinein.",
                )
            } else {
                (
                    "Of the parts for the saw there are only demolished ones here. No BTLx file written.",
                    "Von den Teilen für die Säge gibt es hier nur Abbruch. Keine BTLx-Datei geschrieben.",
                )
            };
            // The same counts as in the note of a file that is written.
            let counts = doc.output("btlx", made).1;
            let counts = counts.unwrap_or_else(|| Message::new("", ""));
            let mut why =
                Message::new(format!("{en} {}", counts.en), format!("{de} {}", counts.de));
            // Only what the lists leave out too is left here.
            let rest: Vec<_> = parts.iter().map(|part| part.element).collect();
            if let Some(kept) = never_made(doc, &rest) {
                why.en.push_str(&format!(" {}", kept.en));
                why.de.push_str(&format!(" {}", kept.de));
            }
            return Err(CommandError::Refused(why));
        }
        let with_all = args.flag("all") == Some(true);
        let mut wanted = self.sawn(&model, &mut parts, with_all, &mut left);
        let mut lacking = Vec::new();
        self.with_engine(|engine| {
            parts.retain(|part| {
                let id = part.element;
                // Unsupported shapes already get a reason from the writer.
                if !wanted.contains(&id.0) {
                    return true;
                }
                let done = plan.part(id).and_then(|p| engine.evaluated(&p.key));
                if done.is_some_and(|body| body.is_solid()) {
                    return true;
                }
                wanted.remove(&id.0);
                left.push((id, NotSawn::Unbuilt));
                lacking.push(id);
                false
            });
        })
        .ok_or_else(busy)?;
        let (positions, mixed) = self.positions(&wanted, &all)?;
        let written = project
            .write_members(&model, &parts, &positions)
            .map_err(|error| {
                refused(
                    format!("The BTLx file could not be made: {error}"),
                    format!(
                        "Die BTLx-Datei ließ sich nicht erzeugen: {}",
                        error.german()
                    ),
                )
            })?;
        left.extend(written.skipped.into_iter().map(|id| (id, NotSawn::Shape)));
        let mut sheets = Vec::new();
        let mut unsawn = BTreeMap::<String, usize>::new();
        let mut auxiliary = Vec::new();
        let mut courses = 0;
        let mut details = written.details;
        for (id, decision) in coverage.finish(&written.counts, written.placed, left)? {
            match decision {
                Decision::Written { .. } => sheets.push(id),
                Decision::Left(NotSawn::Auxiliary) => auxiliary.push(id),
                Decision::Left(NotSawn::Solid) => {
                    let part = model.called(id);
                    details.push(Message::new(
                        format!("{part}: solid course left out of BTLx."),
                        format!("{part}: Massivschicht nicht in BTLx."),
                    ));
                    courses += 1;
                }
                Decision::Left(NotSawn::Demolished) => {
                    let part = model.called(id);
                    details.push(Message::new(
                        format!("{part}: demolished, left out of BTLx."),
                        format!("{part}: Abbruch, nicht in BTLx."),
                    ));
                }
                Decision::Left(NotSawn::Existing) => {
                    let part = model.called(id);
                    details.push(Message::new(
                        format!("{part}: existing, left out of BTLx."),
                        format!("{part}: Bestand, nicht in BTLx."),
                    ));
                }
                Decision::Left(NotSawn::Shape | NotSawn::Unbuilt) => (),
                Decision::Left(NotSawn::Material(name)) => {
                    let part = model.called(id);
                    let short = shorten(&name);
                    details.push(Message::new(
                        format!("{part}: material left out ({short})."),
                        format!("{part}: Material ausgelassen ({short})."),
                    ));
                    *unsawn.entry(name).or_default() += 1;
                }
            }
        }
        let mut left_out = written.notes;
        left_out.extend(self.missing_solids("BTLx", &lacking));
        let kept = never_made(doc, &auxiliary);
        details.extend(kept.clone());
        let mut outcome = Outcome {
            value: json!({
                "parts": sheets.len(),
                "left_out": left_out.iter().map(|note| &note.en).collect::<Vec<_>>(),
                "left_out_de": left_out.iter().map(|note| &note.de).collect::<Vec<_>>(),
            }),
            details,
            ..Outcome::default()
        };
        let counted = sheets.iter().chain(&omitted).copied();
        outcome.notes.extend(doc.output(policy, counted).1);
        outcome.notes.extend(has_existing.then(|| {
            Message::new(
                "Existing timbers go into the file if you select them.",
                "Bestand kommt in die Datei, wenn du die Hölzer auswählst.",
            )
        }));
        if !left_out.is_empty() && !sheets.is_empty() {
            let count = left_out.len();
            outcome.notes.push(Message::new(
                format!(
                    "The BTLx file does not hold everything: {count} {}, see the messages.",
                    plural(count, "note", "notes")
                ),
                format!(
                    "In der BTLx-Datei fehlt etwas: {count} {}, siehe Meldungen.",
                    plural(count, "Hinweis", "Hinweise")
                ),
            ));
        }
        outcome.notes.extend(left_out);
        if courses > 0 {
            outcome.notes.push(Message::new(
                format!("Solid courses left out of BTLx, even with all=yes: {courses}."),
                format!("Massivschichten nicht in BTLx, auch mit alle=ja: {courses}."),
            ));
        }
        if !unsawn.is_empty() {
            let count: usize = unsawn.values().sum();
            let list = unsawn
                .iter()
                .map(|(name, count)| format!("{count} × {}", shorten(name)));
            let list = list.take(MOST_NAMED).collect::<Vec<_>>().join(", ");
            let more = unsawn.len().saturating_sub(MOST_NAMED);
            let (en, de) = if more > 0 {
                let parts: usize = unsawn.values().skip(MOST_NAMED).sum();
                (
                    format!(
                        " and {parts} {} of {more} more {}",
                        plural(parts, "part", "parts"),
                        plural(more, "material", "materials")
                    ),
                    format!(
                        " und {parts} {} aus {more} {}",
                        plural(parts, "Teil", "Teile"),
                        plural(more, "weiteren Material", "weiteren Materialien")
                    ),
                )
            } else {
                Default::default()
            };
            outcome.notes.push(Message::new(
                format!(
                    "Not in the file, because {} not of wood: {list}{en}. With `all=yes` they go into it too.",
                    plural(count, "it is", "they are")
                ),
                format!(
                    "Nicht in der Datei, weil nicht aus Holz: {list}{de}. Mit „alle=ja“ kommen sie auch hinein.",
                ),
            ));
        }
        if sheets.is_empty() {
            let mut reason = Message::new(
                "No parts for BTLx. Nothing was written.",
                "Keine Teile für BTLx. Es wurde nichts geschrieben.",
            );
            for note in outcome.notes.iter().chain(&kept) {
                reason.en.push(' ');
                reason.en.push_str(&note.en);
                reason.de.push(' ');
                reason.de.push_str(&note.de);
            }
            return Err(CommandError::Refused(reason));
        }
        write_file(&path, &written.bytes)?;
        self.rest
            .insert(DOCUMENT_ID.to_owned(), json!(project.document_id));
        if passed > 0 {
            outcome.notes.push(Message::new(
                format!(
                    "The file holds only what was picked: {passed} {} stayed out.",
                    plural(passed, "part", "parts")
                ),
                format!(
                    "In der Datei steht nur, was du ausgesucht hast: {passed} {} draußen.",
                    plural(passed, "Teil blieb", "Teile blieben")
                ),
            ));
        }
        outcome.notes.extend(self.driven_on_site(&sheets));
        outcome.notes.extend(mixed);
        if sheets.iter().any(|id| !positions.numbers.contains_key(id)) {
            let (en, de) = if positions.numbers.is_empty() {
                (
                    "The parts have no numbers yet. The file has the numbers of the elements instead.",
                    "Die Teile haben noch keine Nummern. In der Datei stehen dafür die Nummern der Hölzer.",
                )
            } else {
                (
                    "Some parts have no number, and none in the file either.",
                    "Einige Teile haben keine Nummer, auch nicht in der Datei.",
                )
            };
            outcome.notes.push(Message::new(
                format!(
                    "{en} Number them first (number), then it has those of the lists and the sheets."
                ),
                format!(
                    "{de} Erst nummerieren (nummern), dann hat sie die der Listen und der Blätter."
                ),
            ));
        }
        Ok(outcome)
    }

    /// The parts of the wanted materials, names and elements, and how many others there are. A part has to fit each choice
    /// that was made.
    fn picked(&self, parts: Vec<Part>, args: &Args) -> Result<(Vec<Part>, usize), CommandError> {
        let choices = ["material", "name", "element"];
        let choices = choices.map(|key| (key, names_of(args.text(key).unwrap_or_default())));
        if choices.iter().all(|(_, words)| words.is_empty()) {
            return Ok((parts, 0));
        }
        let homes = self.elements_of_parts();
        let doc = self.history.state();
        // What a part has to say to each choice.
        let own = |part: &Part, key: &str| -> Vec<String> {
            let attributes = doc.model.element(part.element).map(|own| &own.attributes);
            match (key, attributes) {
                ("material", Some(own)) => vec![own.material.clone()],
                ("name", Some(own)) => vec![own.name.clone()],
                ("element", _) => homes
                    .get(&part.element)
                    .map(|(number, name)| vec![name.clone(), number.to_string()])
                    .unwrap_or_default(),
                _ => Vec::new(),
            }
        };
        // A name may hold a semicolon itself.
        let choices = choices.map(|(key, words)| {
            let there: BTreeSet<String> = parts.iter().flat_map(|part| own(part, key)).collect();
            (key, whole_names(&words, there.iter().map(String::as_str)))
        });
        let fits = |part: &Part, key: &str, words: &[String]| {
            let own = own(part, key);
            words.is_empty() || (words.iter()).any(|word| own.iter().any(|text| glob(word, text)))
        };
        // A word that fits nothing is a slip, also where another word beside it fits something.
        for (key, words) in &choices {
            for word in words {
                let word = std::slice::from_ref(word);
                if !parts.iter().any(|part| fits(part, key, word)) {
                    let there: BTreeSet<String> = (parts.iter())
                        .filter_map(|part| own(part, key).into_iter().next())
                        .filter(|text| !text.trim().is_empty())
                        .collect();
                    return Err(fits_nothing(key, &word.concat(), &there));
                }
            }
        }
        let before = parts.len();
        let mut parts = parts;
        parts.retain(|part| choices.iter().all(|(key, words)| fits(part, key, words)));
        if parts.is_empty() {
            return Err(refused(
                "No part fits all the choices at once.",
                "Kein Teil passt zu allen Angaben zugleich.",
            ));
        }
        let passed = before - parts.len();
        Ok((parts, passed))
    }

    /// Keep unsupported shapes for the writer to name, but never number them
    /// or suggest that a different material choice would let them through.
    fn sawn(
        &self,
        model: &Model,
        parts: &mut Vec<Part>,
        with_all: bool,
        left: &mut Vec<(ElementId, NotSawn)>,
    ) -> BTreeSet<u64> {
        let mut wanted = BTreeSet::new();
        parts.retain(|part| {
            let id = part.element;
            let Some(element) = model.element(id) else {
                return true; // Let the writer report the missing element.
            };
            if element.is_solid {
                left.push((id, NotSawn::Solid));
                return false;
            }
            if element.role == Role::Auxiliary {
                left.push((id, NotSawn::Auxiliary));
                return false;
            }
            if !BtlxProject::supports(element, part) {
                return true;
            }
            let material = element.attributes.material.trim();
            let is_sawn = match self.materials.look(material).filling {
                Filling::Timber
                | Filling::Glued
                | Filling::Sheet
                | Filling::Insulation
                | Filling::Other => true,
                Filling::Gypsum
                | Filling::Mineral
                | Filling::Covering
                | Filling::Membrane
                | Filling::Metal
                | Filling::Glass => false,
            };
            if with_all || is_sawn {
                wanted.insert(id.0);
                true
            } else {
                left.push((id, NotSawn::Material(material.to_owned())));
                false
            }
        });
        wanted
    }

    /// The numbers of these parts and which of them are equal, both as in the production list, and what there
    /// is to say about the numbers.
    fn positions(
        &self,
        wanted: &BTreeSet<u64>,
        all: &[Part],
    ) -> Result<(Positions, Option<Message>), CommandError> {
        // Of all parts: the one that has the number need not be among these, and which parts are equal is told by the
        // first one of each kind in the drawing.
        let inputs = self.part_inputs(false, PRODUCTION)?;
        let numbering = self.numbering_now(&inputs)?;
        let classes = numbering.classes.iter();
        let known = classes.filter(|class| self.is_numbered(&class.elements));
        let numbers = known.flat_map(|class| class.elements.iter().map(|id| (*id, class.number)));
        let mut positions = Positions {
            numbers: numbers
                .filter(|(id, _)| wanted.contains(id))
                .map(|(id, number)| (ElementId(id), number))
                .collect(),
            ..Positions::default()
        };
        // The file has the finished timbers, so those that differ only in what is cut off are equal in it.
        let all: HashMap<u64, &Part> = all.iter().map(|part| (part.element.0, part)).collect();
        let mut inputs = inputs;
        for input in &mut inputs {
            if let Some(part) = all.get(&input.id) {
                input.length = part.gross_length();
                input.blank = part.blank.clone();
                input.cuts = part.cuts.iter().map(|cut| cut.cut.clone()).collect();
            }
        }
        for twins in identical_twins(&inputs, &IdentitySettings::default()).map_err(list_error)? {
            let Some(to) = twins.first().map(|first| ElementId(first.id)) else {
                continue;
            };
            let twins = twins.into_iter().filter(|twin| wanted.contains(&twin.id));
            let equal = twins.map(|twin| {
                let (frame, cuts) = (twin.frame, twin.cuts);
                (ElementId(twin.id), Equal { to, frame, cuts })
            });
            positions.equal.extend(equal);
        }
        let sheets: Vec<ElementId> = wanted.iter().copied().map(ElementId).collect();
        if !sheets.is_empty() && self.history.state().has_fixings() {
            // The file is for the machine in the workshop, where the next element is not there yet.
            for row in self
                .sheathing_rows(&sheets)
                .iter()
                .filter(|row| !row.is_on_site)
            {
                if let Some(element) = self.history.state().model.element(row.sheet) {
                    let own = nail_row(row, &element.frame);
                    positions.nails.entry(row.sheet).or_default().push(own);
                }
            }
        }
        let mixed = self.mixed_numbers(&numbering, |id| wanted.contains(&id));
        Ok((positions, mixed))
    }

    /// What the file leaves out, as it is driven when the elements stand.
    fn driven_on_site(&self, parts: &[ElementId]) -> Option<Message> {
        if parts.is_empty() || !self.history.state().has_fixings() {
            return None;
        }
        let rows = self.sheathing_rows(parts);
        let rows = || rows.iter().filter(|row| row.is_on_site);
        let count: u32 = rows().map(|row| row.count).sum();
        let sheets: BTreeSet<ElementId> = rows().map(|row| row.sheet).collect();
        let sheets = sheets.len();
        (count > 0).then(|| {
            Message::new(
                format!(
                    "{count} {} on {sheets} {} are driven on the site, so they are not in the file.",
                    plural(count as usize, "fastener", "fasteners"),
                    plural(sheets, "sheet", "sheets")
                ),
                format!(
                    "{count} {} an {sheets} {} kommen erst auf der Baustelle und stehen deshalb nicht in der Datei.",
                    plural(count as usize, "Befestigungsmittel", "Befestigungsmittel"),
                    plural(sheets, "Platte", "Platten")
                ),
            )
        })
    }

    /// The first of the equals of each part in the production list, and the frame of the part in the frame of that.
    fn twins(&self) -> HashMap<ElementId, (ElementId, Frame)> {
        let inputs = self.part_inputs(false, PRODUCTION).unwrap_or_default();
        // Without an answer every part is written as it is.
        let groups = identical_twins(&inputs, &IdentitySettings::default()).unwrap_or_default();
        let of_group = |twins: Vec<Twin>| {
            let to = twins.first().map(|first| ElementId(first.id));
            let twin = move |twin: Twin| Some((ElementId(twin.id), (to?, twin.frame)));
            twins.into_iter().filter_map(twin)
        };
        groups.into_iter().flat_map(of_group).collect()
    }

    /// Other programs know the elements again by this name together with their numbers, so it
    /// stays the same for as long as the drawing lives.
    fn document_id(&mut self) -> String {
        let id = self.exchange_id();
        self.rest.insert(DOCUMENT_ID.to_owned(), json!(id));
        id
    }

    fn exchange_id(&self) -> String {
        if let Some(Value::String(id)) = self.rest.get(DOCUMENT_ID) {
            return id.clone();
        }
        // The standard library seeds its hash maps at random, which is random enough for a name.
        let random = || RandomState::new().build_hasher().finish();
        format!("{:016x}{:016x}", random(), random())
    }
}

/// The same row in the frame of its sheet.
fn nail_row(row: &SheathingRow, sheet: &Frame) -> NailRow {
    NailRow {
        kind: match row.kind {
            FixingKind::Staple => NailKind::Staple {
                crown: row.crown.unwrap_or_default(),
            },
            FixingKind::Nail => NailKind::Nail,
            FixingKind::Screw => NailKind::Screw,
        },
        diameter: row.diameter,
        length: row.length,
        from: sheet.point_to_local(row.from),
        to: sheet.point_to_local(row.to),
        count: row.count,
    }
}

/// The hardware as solids, one for each nut and washer too.
struct Steel {
    solids: Vec<(String, Solid, Frame)>,
    /// How many could not be built, and why the first of them could not.
    missing: usize,
    error: Option<GeometryError>,
}

fn steel(hardware: &[FastenerItem], geometry: &dyn Geometry, language: Language) -> Steel {
    let mut built: HashMap<*const Piece, Vec<(String, Solid)>> = HashMap::new();
    let mut steel = Steel {
        solids: Vec::new(),
        missing: 0,
        error: None,
    };
    for item in hardware {
        // Equal items share their pieces.
        let solids = built.entry(item.pieces.as_ptr()).or_insert_with(|| {
            let named = |piece: &Piece| Ok((piece.article.name(language), piece.solid(geometry)?));
            let solids: Result<Vec<_>, _> = item.pieces.iter().map(named).collect();
            solids.unwrap_or_else(|error| {
                steel.error.get_or_insert(error);
                Vec::new()
            })
        });
        steel.missing += usize::from(solids.is_empty());
        let solids = solids.iter().cloned();
        let placed = solids.map(|(name, solid)| (name, solid, item.frame));
        steel.solids.extend(placed);
    }
    steel
}

fn hardware_row(item: &FastenerItem, slot: u64, language: Language) -> ExportHardware {
    let kind = match item.hardware {
        Hardware::Plate { .. } => HardwareKind::Plate,
        Hardware::Hanger { .. } => HardwareKind::Hanger,
        Hardware::Bracket { .. } => HardwareKind::Bracket,
        Hardware::Fastener {
            kind,
            diameter,
            length,
            ..
        } => match kind {
            FastenerKind::Screw => HardwareKind::Screw { diameter, length },
            FastenerKind::Dowel | FastenerKind::Peg => HardwareKind::Dowel { diameter, length },
            FastenerKind::Bolt | FastenerKind::Rod | FastenerKind::Bore => {
                HardwareKind::Bolt { diameter, length }
            }
        },
    };
    let name = item
        .pieces
        .first()
        .map(|piece| piece.article.name(language));
    let bodies = item.pieces.iter().flat_map(|piece| &piece.bodies);
    ExportHardware {
        joint: item.joint,
        slot,
        name: name.unwrap_or_default(),
        kind,
        frame: item.frame,
        bodies: bodies.cloned().collect(),
        elements: item.elements.clone(),
    }
}

/// The round holes of a part for its IFC row with this frame. A drilling is as it was given, of what a bolt or a peg
/// needs only the line and the diameter are.
fn bores_of(model: &Model, element: &Element, part: &Part, row: &Frame) -> Vec<Bore> {
    let bore = |cut: &PartCut| {
        let Cut::Remove(Shape::Cylinder { frame, radius, .. }) = &cut.cut else {
            return None;
        };
        let given = match model.joint(cut.joint).map(|joint| &joint.params) {
            Some(JointParams::Drilling(own)) => Some(own),
            _ => None,
        };
        let (origin, direction) = match given {
            Some(own) => (own.origin, own.direction.try_normalize()?),
            None => (
                element.frame.point_to_world(frame.origin()),
                element.frame.vector_to_world(frame.z()),
            ),
        };
        Some(Bore {
            hole: Drill {
                origin: row.point_to_local(origin),
                direction: row.vector_to_local(direction),
                diameter: 2.0 * radius,
                depth: given.and_then(|own| own.depth),
            },
            is_given: given.is_some(),
        })
    };
    part.cuts.iter().filter_map(bore).collect()
}

/// The blank lies along X in an IFC row, a panel therefore with its thickness along X.
fn export_row(
    id: ElementId,
    element: &Element,
    part: &Part,
    mesh: &Mesh,
    number: Option<u32>,
) -> frato_geom::Result<ExportElement> {
    let frame = &element.frame;
    let start = DVec3::X * part.extension.0;
    let (class, frame, section, length) = match &part.kind {
        Kind::Beam { section, .. } => (
            ElementClass::Bar,
            frame.moved(frame.vector_to_world(-start))?,
            match *section {
                Section::Rect { width, height } => IfcSection::Rect { width, height },
                Section::Round { diameter } => IfcSection::Round { diameter },
            },
            part.gross_length(),
        ),
        Kind::Panel { outline, thickness } => (
            ElementClass::Plate,
            Frame::new(frame.origin(), frame.z(), frame.x())?,
            IfcSection::Outline(outline.clone()),
            *thickness,
        ),
        Kind::Body(body) => (
            ElementClass::Bar,
            *frame,
            match body.section {
                Section::Rect { width, height } => IfcSection::Rect { width, height },
                Section::Round { diameter } => IfcSection::Round { diameter },
            },
            body.length,
        ),
    };
    let turn = |v: DVec3| match class {
        ElementClass::Bar => v,
        ElementClass::Plate => DVec3::new(v.z, v.x, v.y),
    };
    let source = match &part.kind {
        Kind::Body(body) if body.source.is_empty() => "?".to_owned(),
        Kind::Body(body) => body.source.clone(),
        _ => String::new(),
    };
    let body = if !element.is_solid && part.cuts.is_empty() && source.is_empty() {
        Body::Blank
    } else {
        Body::Mesh(Mesh {
            positions: mesh.positions.iter().map(|p| turn(*p + start)).collect(),
            normals: mesh.normals.iter().map(|n| turn(*n)).collect(),
            triangles: mesh.triangles.clone(),
            triangle_faces: mesh.triangle_faces.clone(),
            edges: Vec::new(),
        })
    };
    let a = &element.attributes;
    Ok(ExportElement {
        id: id.0,
        name: a.name.clone(),
        group: a.group.clone(),
        subgroup: a.subgroup.clone(),
        material: a.material.clone(),
        colour: None,
        material_colour: None,
        comment: a.comment.clone(),
        part_number: number.map_or_else(String::new, |number| number.to_string()),
        class,
        entity: None,
        role: IfcRole::Made,
        bores: Vec::new(),
        frame,
        section,
        length,
        sawn_length: None,
        cross_section: None,
        whole: None,
        body,
        source,
        net_volume: None,
        fastening: None,
        density: None,
        attributes: Vec::new(),
        storey: None,
    })
}

/// The refusal for a word that no part answers to, with what there is instead.
fn fits_nothing(key: &'static str, word: &str, there: &BTreeSet<String>) -> CommandError {
    let mut names: Vec<String> = there.iter().take(MOST_NAMED).map(|n| shorten(n)).collect();
    if there.len() > MOST_NAMED {
        names.push("…".to_owned());
    }
    let names = names.join("; ");
    let word = shorten(word);
    let (mut en, mut de) = if names.is_empty() {
        ("There is none.".to_owned(), "Es gibt keins.".to_owned())
    } else {
        (format!("There is: {names}"), format!("Es gibt: {names}"))
    };
    if let Some(name) = there.iter().find(|name| name.contains(';')) {
        let name = shorten(name);
        en += &format!(". A name with a semicolon is typed whole: {key}=\"{name}\"");
        de += &format!(". Einen Namen mit Strichpunkt ganz schreiben: {key}=\"{name}\"");
    }
    bad(
        key,
        format!("no part fits {word:?}. {en}"),
        format!("Zu „{word}“ passt kein Teil. {de}"),
    )
}

#[cfg(all(test, feature = "kernel"))]
#[test]
#[allow(clippy::unwrap_used, clippy::indexing_slicing, clippy::panic)]
fn exchange_leaves_out_an_empty_timber_until_undo() {
    use frato_command::CommandHost;
    let mut session = Session::new(Arc::new(crate::KernelGeometry));
    let dir = tempfile::tempdir().unwrap();
    for (y, length) in [(0, 1000), (500, 700)] {
        let beam = json!({"start":[0,y,0], "end":[length,y,0], "width":100, "height":100, "material":"C24"});
        session.execute("beam.create", &beam).unwrap();
    }
    // [0,400] and [600,1000] share no wood. Undo leaves the first 400 mm.
    for (x, keep) in [(400, 0), (600, 1000)] {
        let cut = json!({"elements":[1], "point":[x,0,0], "normal":[1,0,0], "keep":[keep,0,0]});
        session.execute("joint.plane_cut", &cut).unwrap();
    }
    for ext in ["btlx", "step", "ifc"] {
        let path = dir.path().join(format!("parts.{ext}"));
        let export = format!("file.export_{ext}");
        let result = session.execute(&export, &json!({"path":path})).unwrap();
        assert_eq!(result.value["parts"], 1, "{ext}");
        assert!(
            result
                .notes
                .iter()
                .any(|n| n.en.contains("#1") && n.de.contains("#1")),
            "{ext}"
        );
        if ext == "btlx" {
            let xml = std::fs::read_to_string(path).unwrap();
            assert_eq!(xml.matches("<Part ").count(), 1);
            assert!(xml.contains(" Length=\"700\""));
            assert!(!xml.contains("JackRafterCut"));
        }
    }
    session
        .execute("edit.select", &json!({"elements":[1]}))
        .unwrap();
    for ext in ["step", "ifc"] {
        let path = dir.path().join(format!("only.{ext}"));
        std::fs::write(&path, "previous").unwrap();
        let args = json!({"path":path,"parts":"selected"});
        let Err(CommandError::Refused(reason)) =
            session.execute(&format!("file.export_{ext}"), &args)
        else {
            panic!("no part to write");
        };
        assert!(
            reason.en.contains("Nothing was written.")
                && reason.de.contains("Es wurde nichts geschrieben.")
        );
        assert!(reason.en.contains("#1") && reason.de.contains("#1"));
        assert_eq!(std::fs::read_to_string(path).unwrap(), "previous");
    }
    session
        .execute("edit.select", &json!({"mode":"none"}))
        .unwrap();
    session.execute("edit.undo", &json!({})).unwrap();
    let path = dir.path().join("undone.btlx");
    session
        .execute("file.export_btlx", &json!({"path":path}))
        .unwrap();
    let xml = std::fs::read_to_string(path).unwrap();
    assert_eq!(xml.matches("<Part ").count(), 2);
    assert!(xml.contains(" Length=\"400\"") && xml.contains(" Length=\"700\""));

    // Without #1 the remaining members of Kit are exactly the roof, not a reason to rename it.
    session.execute("edit.redo", &json!({})).unwrap();
    let roof =
        json!({"outline":[[0,0,2500],[9000,0,2500],[9000,7000,2500],[0,7000,2500]],"pitch":0.7});
    session.execute("roof.create", &roof).unwrap();
    session
        .execute("roof.frame", &json!({"spacing":625}))
        .unwrap();
    let kit: Vec<_> = session
        .elements()
        .iter()
        .map(|e| e.id)
        .filter(|id| *id != 2)
        .collect();
    session
        .execute("assembly.create", &json!({"elements":kit,"name":"Kit"}))
        .unwrap();
    let path = dir.path().join("kit.ifc");
    session
        .execute("file.export_ifc", &json!({"path":path}))
        .unwrap();
    let file = std::fs::read_to_string(path).unwrap();
    assert!(
        file.lines()
            .any(|line| line.contains("IFCELEMENTASSEMBLY(") && line.contains("'Kit'"))
    );
    assert!(
        file.lines()
            .any(|line| line.contains("IFCROOF(") && !line.contains("'Kit'"))
    );
}
