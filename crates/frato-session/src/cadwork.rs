//! cadwork files: their parts for the drawing.
//!
//! The readers do the reading; here every part gets its place among our elements. A part that is
//! nothing but a timber with straight cuts and notches becomes a beam and can be worked on like one. Panels
//! without slanted or round edges become panels. Everything else keeps the shape that cadwork gave it, as a body.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};

use frato_command::{
    CommandError, CommandGroup, CommandSpec, Fallback, Language, Message, Outcome, ParamKind,
};
use frato_geom::brep::{Curve, Loop, Surface};
use frato_geom::{Aabb, Brep, Carving, DVec2, DVec3, Frame, Plane, Region, SharedBrep};
use frato_io_acis::{AcisBody, AcisModel};
use frato_io_cadwork::{
    CadworkFile, Element as Given, ElementKind, EndMeasures, FileKind, Relation, SectionShape,
    Visibility,
};
use frato_materials::Material;
use frato_timber::{
    Body, Element, ElementId, JointParams, ModelError, PlaneCut, Recess, RecessSide, Section,
};
use serde_json::json;

use crate::commands::{model_error, refused};
use crate::doc::{Doc, ORDER, Opened, PRODUCTION};
use crate::modules::Module;
use crate::params::{Args, need};
use crate::session::Session;
use crate::specs::{p, spec, t};
use axes::Axis;

mod axes;
#[cfg(test)]
mod tests;

pub(crate) static MODULE: Module = Module {
    specs: SPECS,
    run: |session, id, args| match id {
        "file.import_cadwork" => session.import_cadwork(args),
        _ => Err(CommandError::Unknown(id.to_owned())),
    },
    available: |_, _, _| Ok(()),
};

static SPECS: &[CommandSpec] = &[spec(
    "file.import_cadwork",
    t("cadwork", "cadwork"),
    t("Read cadwork file", "cadwork-Datei einlesen"),
    t(
        "Adds the parts of a cadwork file to this drawing. Timber with straight cuts and notches becomes beams and panels, everything else keeps its shape. A 2D plan is laid under the model.",
        "Fügt die Bauteile einer cadwork-Datei in diese Zeichnung ein. Holz mit geraden Schnitten und Aussparungen wird zu Balken und Platten, alles andere behält seine Form. Ein 2D-Plan wird unter das Modell gelegt.",
    ),
    CommandGroup::File,
    None,
    &[
        p("path", "File", "Datei", ParamKind::Path, Fallback::Required),
        p(
            "at",
            "Place for the origin of the file",
            "Ort für den Ursprung der Datei",
            ParamKind::Point,
            Fallback::Optional,
        ),
    ],
)];

/// Files beyond this size are not read, in bytes.
const MOST_BYTES: u64 = 1 << 30;
/// Uncut parts agree with their stated size to this distance, in mm.
const NEAR: f64 = 0.02;
/// A solid that stays inside its stated timber to this distance is cut from it, in mm.
const INSIDE: f64 = 0.1;
/// Copies of one body differ by the rounding of their places, in mm.
const ALIKE: f64 = 1e-3;
/// A beam with more straight cuts and notches than this stays a body.
const MOST_CUTS: usize = 12;

/// What the name of a cadwork file says about it: a drawing, or a catalogue with parts to put into
/// one.
pub(crate) fn kind_of(path: &Path) -> Option<FileKind> {
    FileKind::from_extension(path.extension()?.to_str()?)
}

/// What a part of the file became.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Became {
    Beam,
    Panel,
    Body,
    /// A body that encloses nothing.
    Surface,
}

#[derive(Debug, Clone)]
struct Part {
    /// Its number in the file.
    id: i64,
    element: Element,
    /// What was cut off and out of it, in its own frame.
    carving: Carving,
    production: Option<u32>,
    order: Option<u32>,
    /// By how much it is cut longer than it is.
    lengthening: f64,
    hidden: bool,
    became: Became,
    /// The number of the group in which cadwork joined it with others.
    joined: Option<i64>,
}

/// A wall or a roof element with its parts.
#[derive(Debug, Clone, Default)]
struct Group {
    name: String,
    number: Option<u32>,
    /// Numbers in the file. The first is that of its envelope.
    parts: Vec<i64>,
}

/// The content of a file as it goes into a drawing.
#[derive(Debug, Clone, Default)]
struct Import {
    source: String,
    parts: Vec<Part>,
    groups: Vec<Group>,
    axes: Vec<Axis>,
    counts: BTreeMap<Became, usize>,
    densities: BTreeMap<String, f64>,
    /// What came in and what is hidden.
    notes: Vec<Message>,
    details: Vec<Message>,
    /// What is missing or not sure: what weighs more than bolts, and what weighs less.
    lacking: [Vec<Message>; 2],
    /// Whether the details name more of that.
    is_more: bool,
}

impl Session {
    fn import_cadwork(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let path = PathBuf::from(need(args.text("path"), "path")?);
        if crate::plans::is_cadwork_plan(&path) {
            return self.import_cadwork_plan(&path);
        }
        let mut import = read(&path, self.csv.language)?;
        if let Some(at) = args.vector("at") {
            import.shift(at)?;
        }
        self.add_cadwork(import)
    }

    /// The file as a new drawing, which has no file of its own yet. An error leaves everything as
    /// it was.
    pub(crate) fn open_cadwork(&mut self, path: &Path) -> Result<Outcome, CommandError> {
        let import = read(path, self.csv.language)?;
        let (mut doc, mut outcome) = (Doc::default(), Outcome::default());
        let hidden = import.fill(&mut doc, &mut outcome)?;
        let opened = Opened {
            doc,
            hidden,
            ..Opened::default()
        };
        self.start_with(opened, false, None);
        Ok(outcome)
    }

    pub(crate) fn hide(&mut self, mut hidden: BTreeSet<ElementId>) {
        if !hidden.is_empty() {
            self.covers.extend(&hidden);
            hidden.extend(self.visibility.hidden());
            self.visibility.set(hidden);
            self.revision += 1;
            self.scene_revision += 1;
        }
    }

    fn add_cadwork(&mut self, import: Import) -> Result<Outcome, CommandError> {
        let mut hidden = BTreeSet::new();
        let outcome = self.bring(
            Message::new("Read cadwork file", "cadwork-Datei einlesen"),
            None,
            |doc, outcome| {
                hidden = import.fill(doc, outcome)?;
                Ok(())
            },
        )?;
        self.hide(hidden);
        Ok(outcome)
    }
}

impl Part {
    fn is_auxiliary(&self) -> bool {
        self.element.role == frato_timber::Role::Auxiliary
    }
}

impl Import {
    fn shift(&mut self, by: DVec3) -> Result<(), CommandError> {
        for part in &mut self.parts {
            let frame = part.element.frame.moved(by);
            part.element.frame = frame.map_err(crate::commands::geometry_error)?;
        }
        for axis in &mut self.axes {
            axis.start += by;
        }
        Ok(())
    }

    /// Hides openings, auxiliary solids and the envelopes of walls and roofs, which would cover the
    /// timber inside, and says what is hidden. Something always stays to be seen.
    fn hide_covers(&mut self) -> Option<Message> {
        let concealed: BTreeSet<i64> = (self.parts.iter())
            .filter(|part| part.hidden)
            .map(|part| part.id)
            .collect();
        // An envelope covers nothing as long as all its parts are hidden.
        let empty: BTreeSet<i64> = (self.groups.iter())
            .filter_map(|group| group.parts.split_first())
            .filter(|(_, parts)| parts.iter().all(|part| concealed.contains(part)))
            .map(|(envelope, _)| *envelope)
            .collect();
        let covers = |part: &Part| part.is_auxiliary() && !empty.contains(&part.id);
        if self.parts.iter().all(|part| part.hidden) {
            let is_timber = self.parts.iter().any(|part| !part.is_auxiliary());
            for part in &mut self.parts {
                part.hidden = is_timber && part.is_auxiliary();
            }
            let covers = self.parts.iter().filter(|part| part.hidden).count();
            return (!self.parts.is_empty()).then(|| {
                if covers == 0 {
                    return Message::new(
                        "In cadwork all parts are hidden, here they are shown.",
                        "In cadwork sind alle Bauteile ausgeblendet, hier sind sie zu sehen.",
                    );
                }
                let covers = COVERS.counted(covers);
                Message::new(
                    format!("In cadwork all parts are hidden, here only {}.", covers.en),
                    format!(
                        "In cadwork sind alle Bauteile ausgeblendet, hier nur {}.",
                        covers.de
                    ),
                )
            });
        }
        let hidden = |part: &Part| part.hidden || covers(part);
        if self.parts.iter().all(hidden) {
            // Only covers are left to be seen, so they stay.
            let count = PARTS.counted(concealed.len());
            return (!concealed.is_empty()).then(|| hidden_note(&count));
        }
        let mut added = 0;
        for part in &mut self.parts {
            let is_new = !part.hidden && covers(part);
            added += usize::from(is_new);
            part.hidden |= is_new;
        }
        let as_there = PARTS.counted(concealed.len());
        let covers = COVERS.counted(added);
        match (concealed.is_empty(), added) {
            (true, 0) => None,
            (true, _) => Some(hidden_note(&covers)),
            (false, 0) => Some(hidden_note(&as_there)),
            (false, _) => Some(hidden_note(&Message::new(
                format!("{} as in cadwork and {}", as_there.en, covers.en),
                format!("{} wie in cadwork und {}", as_there.de, covers.de),
            ))),
        }
    }

    /// Adds the parts to a drawing and says which of them are hidden.
    fn fill(
        &self,
        doc: &mut Doc,
        outcome: &mut Outcome,
    ) -> Result<BTreeSet<ElementId>, CommandError> {
        // Numbers from the file only make sense while the drawing has none of its own.
        let own = [PRODUCTION, ORDER].map(|purpose| doc.numbers.contains_key(purpose));
        let mut hidden = BTreeSet::new();
        let mut unused = false;
        let mut places = HashMap::new();
        let mut cut = 0;
        for part in &self.parts {
            let element = part.element.clone();
            let id = doc.model.add_element(element).map_err(model_error)?;
            places.insert(part.id, id);
            cut += usize::from(!part.carving.is_empty());
            for plane in &part.carving.cuts {
                let cut = JointParams::PlaneCut(PlaneCut {
                    element: id,
                    point: plane.origin(),
                    normal: plane.normal(),
                    keep: plane.origin() - plane.normal(),
                });
                doc.model.add_joint(cut).map_err(model_error)?;
            }
            for planes in &part.carving.notches {
                let notch = JointParams::Recess(Recess {
                    element: id,
                    sides: planes.iter().map(RecessSide::from).collect(),
                    counted: None,
                });
                doc.model.add_joint(notch).map_err(model_error)?;
            }
            // The number of a wall belongs to its assembly.
            let is_listed = part.element.role != frato_timber::Role::Auxiliary;
            let numbers = [(PRODUCTION, part.production), (ORDER, part.order)];
            let numbers = numbers.map(|(purpose, n)| (purpose, n.filter(|_| is_listed)));
            for ((purpose, number), own) in numbers.into_iter().zip(own) {
                let Some(number) = number else { continue };
                if own {
                    unused = true;
                } else {
                    let numbers = doc.numbers.entry(purpose.to_owned()).or_default();
                    numbers.insert(id, number);
                }
            }
            if part.lengthening > 0.0 && !doc.names.lengthen(id, part.lengthening) {
                return Err(refused(
                    "Too many parts of the file are cut longer than they are.",
                    "Zu viele Bauteile der Datei haben ein Übermaß in der Länge.",
                ));
            }
            if part.hidden {
                hidden.insert(id);
            }
        }
        let mut assemblies = 0;
        for group in &self.groups {
            let parts: Vec<ElementId> = group
                .parts
                .iter()
                .filter_map(|id| places.get(id).copied())
                .collect();
            // A drawing holds many assemblies, but not any number. The rest stay single parts.
            let Ok(id) = doc.assemblies.create(&parts, &group.name, "", false) else {
                break;
            };
            assemblies += 1;
            if let Some(assembly) = doc.assemblies.get_mut(id) {
                assembly.number = group.number;
            }
        }
        for (material, density) in &self.densities {
            let there = (doc.materials.iter()).any(|row| row.name.eq_ignore_ascii_case(material));
            if !there && doc.materials.len() < frato_materials::MAX_ROWS {
                doc.materials.push(Material::bare(material, *density));
            }
        }
        let solid = (self.parts.iter())
            .filter(|part| !part.is_auxiliary() && part.became != Became::Surface)
            .filter_map(|part| Some((*places.get(&part.id)?, part.joined)));
        let bolts = axes::add(&mut doc.model, &self.axes, &solid.collect::<Vec<_>>());
        let count = |became: Became| self.counts.get(&became).copied().unwrap_or(0);
        outcome.value = json!({
            "source": self.source,
            "beams": count(Became::Beam),
            "panels": count(Became::Panel),
            "bodies": count(Became::Body),
            "surfaces": count(Became::Surface),
            "cut_beams": cut,
            "assemblies": assemblies,
            "hidden": hidden.len(),
            "fasteners": bolts.whole,
            "bores": bolts.holes_only,
        });
        outcome.notes.extend(self.notes.iter().cloned());
        let missing = (bolts.missing() > 0).then(|| BOLTS.counted(bolts.missing()));
        let [heavy, light] = &self.lacking;
        let lacking = heavy.iter().chain(&missing).chain(light);
        let lacking: Vec<Message> = lacking.cloned().collect();
        outcome.notes.extend(what_lacks(&lacking, self.is_more));
        outcome.details.extend(self.details.iter().cloned());
        outcome.details.extend(bolts.details());
        if assemblies > 0 {
            outcome.details.push(Message::new(
                format!("Walls and roof elements that became assemblies with their parts: {assemblies}."),
                format!("Wände und Dachelemente, die mit ihren Teilen zu Baugruppen wurden: {assemblies}."),
            ));
        }
        if unused {
            outcome.details.push(Message::new(
                "The part numbers of the file were left out because the drawing has its own.",
                "Die Positionsnummern der Datei fehlen, weil die Zeichnung schon eigene hat.",
            ));
        }
        Ok(hidden)
    }
}

fn read(path: &Path, language: Language) -> Result<Import, CommandError> {
    let unreadable = |en: &str, de: &str| {
        refused(
            format!("The cadwork file cannot be read: {en}"),
            format!("Die cadwork-Datei lässt sich nicht lesen: {de}"),
        )
    };
    let failed = |error: &dyn std::fmt::Display| {
        let text = error.to_string();
        unreadable(&text, &text)
    };
    let file = File::open(path).map_err(|error| failed(&error))?;
    let mut bytes = Vec::new();
    let mut limited = file.take(MOST_BYTES + 1);
    limited
        .read_to_end(&mut bytes)
        .map_err(|error| failed(&error))?;
    if u64::try_from(bytes.len()).is_ok_and(|length| length > MOST_BYTES) {
        return Err(unreadable(
            "it is larger than 1 GiB",
            "sie ist größer als 1 GiB",
        ));
    }
    let said = |message: Message| refused(message.en, message.de);
    let file = frato_io_cadwork::read(&bytes).map_err(|error| said(error.message()))?;
    drop(bytes);
    let model = match &file.solids {
        Some(solids) => frato_io_acis::read(solids).map_err(|error| said(error.message()))?,
        None => AcisModel {
            scale: 1.0,
            tolerance: ALIKE,
            bodies: Vec::new(),
            notes: Vec::new(),
        },
    };
    let mut import = take_over(&file, &model, language);
    if kind_of(path) == Some(FileKind::Catalogue) {
        // Its numbers belong to the catalogue.
        for part in &mut import.parts {
            (part.production, part.order) = (None, None);
        }
    }
    if import.parts.is_empty() {
        let list = |text: fn(&Message) -> &String| {
            let lines: Vec<&str> = import
                .details
                .iter()
                .map(|note| text(note).as_str())
                .collect();
            lines.join(" ")
        };
        let en = format!("There are no parts in this file. {}", list(|n| &n.en));
        let de = format!("In dieser Datei sind keine Bauteile. {}", list(|n| &n.de));
        return Err(refused(en.trim_end(), de.trim_end()));
    }
    Ok(import)
}

/// What is not taken over, in the order of the note about it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Skipped {
    Lines,
    Surfaces,
    Letters,
    Axes,
    Auxiliary,
    Unknown,
}

impl Skipped {
    fn words(self) -> (&'static str, &'static str) {
        match self {
            Self::Lines => ("lines", "Linien"),
            Self::Surfaces => ("surfaces", "Flächen"),
            Self::Letters => ("letters of texts", "Buchstaben von Texten"),
            Self::Axes => ("axes of bolts and screws", "Verbindungsmittelachsen"),
            Self::Auxiliary => ("auxiliary geometry", "Hilfsgeometrie"),
            Self::Unknown => ("things of an unknown kind", "Dinge unbekannter Art"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Role {
    Part,
    /// Shown, but in no list.
    Auxiliary,
    Skipped(Skipped),
    /// Not a thing in the model, so not worth a word.
    Nothing,
}

/// What an element counts as. All that is known about the kinds of elements is in this place. A kind
/// that the reader does not know is a part if it has faces.
fn role_of(given: &Given, shape: Option<&Brep>) -> Role {
    use ElementKind as K;
    let faces = shape.is_some_and(|shape| !shape.faces.is_empty());
    match given.kind {
        K::Solid => Role::Part,
        // Those that have parts become auxiliary later on. Without parts they are solid timber.
        K::Wall | K::Roof if faces => Role::Part,
        // Frames of windows, and the space that a window takes.
        K::AuxiliarySolid | K::Opening if faces => Role::Auxiliary,
        K::AuxiliarySolid | K::Wall | K::Roof | K::Opening => Role::Skipped(Skipped::Auxiliary),
        K::Other if faces => Role::Part,
        K::Other if shape.is_none() => Role::Skipped(Skipped::Unknown),
        K::Other | K::Line => Role::Skipped(Skipped::Lines),
        // Even if they have a shape: that of a scene is a cube, that of a profiled end a cutter.
        K::Text | K::Scene | K::ExportSolid | K::EndProfile | K::Building | K::Storey => {
            Role::Nothing
        }
        // The reader counts them itself.
        K::Dimension => Role::Nothing,
        K::Surface => {
            let letter = given.parents.iter().any(|p| p.relation == Relation::Text);
            Role::Skipped(if letter {
                Skipped::Letters
            } else {
                Skipped::Surfaces
            })
        }
        // With a place and a length they are looked at one by one.
        K::ConnectorAxis => Role::Skipped(Skipped::Axes),
        K::Node | K::AuxiliaryPoint | K::AuxiliaryLine | K::AuxiliaryCircle => {
            Role::Skipped(Skipped::Auxiliary)
        }
    }
}

fn take_over(file: &CadworkFile, model: &AcisModel, language: Language) -> Import {
    let source = file.program.as_ref().map_or_else(
        // Old files do not name the program, only the version of their database.
        || match file.database_version {
            Some((main, _)) => format!("cadwork {main}"),
            None => "cadwork".to_owned(),
        },
        |program| {
            let parts: Vec<&str> = program.build.split('.').take(2).collect();
            let version: String = parts.join(".").chars().take(20).collect();
            format!("cadwork {version}").trim_end().to_owned()
        },
    );
    let mut shapes: HashMap<i64, &AcisBody> = HashMap::new();
    for body in &model.bodies {
        if let Some(id) = body.id {
            shapes.entry(id).or_insert(body);
        }
    }
    let storeys = file
        .elements
        .iter()
        .filter(|own| own.kind == ElementKind::Storey);
    let storeys = storeys.filter_map(|own| Some((own.id, own.text.as_deref()?.trim())));
    let storeys: HashMap<i64, &str> = storeys.collect();
    let mut import = Import {
        source,
        ..Import::default()
    };
    let mut known = Known::default();
    let mut skipped: BTreeMap<Skipped, usize> = BTreeMap::new();
    let (mut shapeless, mut unsound, mut damaged) = (0, 0, 0);
    let (mut cut, mut longer) = (0, 0);
    let mut joints: BTreeMap<String, usize> = BTreeMap::new();
    for given in &file.elements {
        let shape = given
            .body
            .and_then(|id| shapes.get(&i64::from(id)).copied());
        let role = role_of(given, shape.map(|shape| &shape.brep));
        let is_axis = role == Role::Skipped(Skipped::Axes);
        if let Some(axis) = Axis::of(given).filter(|_| is_axis) {
            import.axes.push(axis);
            continue;
        }
        match role {
            Role::Part | Role::Auxiliary => {}
            Role::Skipped(why) => {
                *skipped.entry(why).or_default() += 1;
                continue;
            }
            Role::Nothing => continue,
        }
        let found = match shape {
            Some(shape) => element_of(given, &shape.brep, &mut known, &import.source),
            None => blank_of(given),
        };
        let Ok(Found {
            mut element,
            became,
            carving,
        }) = found
        else {
            unsound += 1;
            continue;
        };
        if role == Role::Auxiliary {
            element.role = frato_timber::Role::Auxiliary;
        }
        shapeless += usize::from(shape.is_none());
        damaged += usize::from(shape.is_some_and(|shape| !shape.notes.is_empty()));
        *import.counts.entry(became).or_default() += 1;
        if let Some(material) = file.material_of(given) {
            element.attributes.material.clone_from(&material.name);
            if let Some(density) = material.density.filter(|d| d.is_finite() && *d > 0.0) {
                import.densities.insert(material.name.clone(), density);
            }
        }
        attributes(&mut element, given, language);
        let mut parents = given.parents.iter();
        let storey = parents.find_map(|parent| storeys.get(&parent.id));
        element.attributes.storey = storey.map(|name| (*name).to_owned()).unwrap_or_default();
        let concealed = matches!(given.visibility, Visibility::Hidden | Visibility::Internal);
        cut += usize::from(!carving.is_empty());
        let mut lengthening = 0.0;
        for used in &given.end_types {
            match used.measures {
                EndMeasures::Lengthening(by) => lengthening += by,
                _ => *joints.entry(used.end_type.name.clone()).or_default() += 1,
            }
        }
        // Less is rounding, more is damage.
        let is_listed = element.role != frato_timber::Role::Auxiliary;
        if !is_listed || !(0.05..=10_000.0).contains(&lengthening) {
            lengthening = 0.0;
        }
        longer += usize::from(lengthening > 0.0);
        import.parts.push(Part {
            id: given.id,
            element,
            carving,
            production: given.production_number.filter(|number| *number > 0),
            order: given.part_number.filter(|number| *number > 0),
            lengthening,
            hidden: concealed,
            became,
            joined: given.joined,
        });
    }

    import.groups = groups_of(file, &import.parts);
    // The space of a wall would count its timber a second time.
    let envelopes = import.groups.iter().filter_map(|group| group.parts.first());
    let envelopes: BTreeSet<i64> = envelopes.copied().collect();
    for part in &mut import.parts {
        if envelopes.contains(&part.id) {
            part.element.role = frato_timber::Role::Auxiliary;
        }
    }
    let seen = import.hide_covers();

    let count = |became: Became| import.counts.get(&became).copied().unwrap_or(0);
    let mut details = Vec::new();
    if count(Became::Body) > 0 {
        details.push(Message::new(
            "Bodies keep the shape that cadwork gave them. They can be moved, cut and joined.",
            "Körper behalten die Form aus cadwork. Sie lassen sich verschieben, schneiden und verbinden.",
        ));
    }
    let mut counted = |count: usize, en: &str, de: &str| {
        if count > 0 {
            details.push(Message::new(
                format!("{en}: {count}."),
                format!("{de}: {count}."),
            ));
        }
    };
    let auxiliary = import.parts.iter().filter(|part| part.is_auxiliary());
    counted(
        auxiliary.count(),
        "In no list, as in cadwork (envelopes of walls and roofs, openings, auxiliary solids)",
        "Wie in cadwork in keiner Liste (Hüllen von Wänden und Dächern, Öffnungen, Hilfskörper)",
    );
    counted(
        cut,
        "Beams whose straight cuts and notches can be changed",
        "Balken, deren gerade Schnitte und Aussparungen sich ändern lassen",
    );
    counted(
        longer,
        "Cut longer than they are, as in cadwork; this is their oversize in length",
        "Länger zugeschnitten, als sie sind, wie in cadwork; das ist ihr Übermaß in der Länge",
    );
    counted(
        count(Became::Surface),
        "Shown only, because they enclose nothing; without volume and joints",
        "Nur gezeigt, weil sie nichts umschließen; ohne Volumen und Verbindungen",
    );
    counted(
        shapeless,
        "Without a shape in the file, so taken over uncut",
        "Ohne Form in der Datei, darum ungeschnitten übernommen",
    );
    counted(
        damaged,
        "Bodies of which something could not be read",
        "Körper, von denen etwas nicht lesbar war",
    );
    counted(
        unsound,
        "Left out, because their shape or size makes no sense",
        "Weggelassen, weil Form oder Maße nicht stimmen können",
    );
    if !joints.is_empty() {
        let names = joints
            .iter()
            .map(|(name, count)| format!("{name} ({count})"));
        let names: Vec<String> = names.take(20).collect();
        let names = names.join(", ");
        details.push(Message::new(
            format!("Joints of end types that the shapes do not show, and that are not taken over: {names}."),
            format!("Verbindungen aus Endtypen, die in den Formen fehlen und nicht übernommen sind: {names}."),
        ));
    }
    if !skipped.is_empty() {
        let list = |german: bool| {
            let words = skipped.iter().map(|(what, count)| {
                let (en, de) = what.words();
                format!("{} ({count})", if german { de } else { en })
            });
            words.collect::<Vec<_>>().join(", ")
        };
        details.push(Message::new(
            format!("Not taken over: {}.", list(false)),
            format!("Nicht übernommen: {}.", list(true)),
        ));
    }
    details.extend(file.notes.iter().cloned());
    details.extend(model.notes.iter().cloned());

    // What weighs most comes first, because the message only names three.
    let unknown = skipped.get(&Skipped::Unknown).copied().unwrap_or(0);
    let lines = skipped.get(&Skipped::Lines).copied().unwrap_or(0);
    let heavy = [
        (unsound, WRONG),
        (damaged, INCOMPLETE),
        (count(Became::Surface), OPEN),
        (shapeless, SHAPELESS),
    ];
    let light = [
        (joints.values().sum(), END_JOINTS),
        (unknown, STRANGE),
        (lines, LINES),
    ];
    let said = |items: &[(usize, Words)]| {
        let items = items.iter().filter(|(count, _)| *count > 0);
        items.map(|(count, words)| words.counted(*count)).collect()
    };
    let lacking = [said(&heavy), said(&light)];
    let named = skipped.keys().filter(|what| {
        // The others are only in the details.
        !matches!(what, Skipped::Unknown | Skipped::Lines)
    });
    let is_more = named.count() + file.notes.len() + model.notes.len() > 0;
    let came_in = [
        (count(Became::Beam), BEAMS),
        (count(Became::Panel), PANELS),
        (count(Became::Body) + count(Became::Surface), BODIES),
    ];
    let came_in = came_in.iter().filter(|(count, _)| *count > 0);
    let came_in: Vec<Message> = came_in.map(|(n, words)| words.counted(*n)).collect();
    if !came_in.is_empty() {
        let what = listed(&came_in, false);
        let source = &import.source;
        import.notes.push(Message::new(
            format!("From {source}: {}.", what.en),
            format!("Aus {source}: {}.", what.de),
        ));
    }
    import.notes.extend(seen);
    (import.lacking, import.is_more) = (lacking, is_more);
    import.details = details;
    import
}

/// Says what is hidden and how to bring it back.
pub(crate) fn hidden_note(what: &Message) -> Message {
    Message::new(
        format!("Hidden: {}; “Show everything” brings it all back.", what.en),
        format!(
            "Ausgeblendet: {}; „Alles zeigen“ blendet alles ein.",
            what.de
        ),
    )
}

/// One and many of a thing, English and German.
pub(crate) struct Words(pub [&'static str; 2], pub [&'static str; 2]);

pub(crate) const BEAMS: Words = Words(["beam", "beams"], ["Balken", "Balken"]);
pub(crate) const PANELS: Words = Words(["panel", "panels"], ["Platte", "Platten"]);
pub(crate) const BODIES: Words = Words(["body", "bodies"], ["Körper", "Körper"]);
const PARTS: Words = Words(["part", "parts"], ["Bauteil", "Bauteile"]);
pub(crate) const COVERS: Words = Words(
    [
        "envelope, opening or auxiliary solid",
        "envelopes, openings and auxiliary solids",
    ],
    [
        "Hülle, Öffnung oder Hilfskörper",
        "Hüllen, Öffnungen und Hilfskörper",
    ],
);
const WRONG: Words = Words(
    ["part of impossible size", "parts of impossible size"],
    [
        "Bauteil mit unmöglichen Maßen",
        "Bauteile mit unmöglichen Maßen",
    ],
);
const INCOMPLETE: Words = Words(
    ["body read in part", "bodies read in part"],
    [
        "unvollständig gelesener Körper",
        "unvollständig gelesene Körper",
    ],
);
pub(crate) const OPEN: Words = Words(
    ["open body", "open bodies"],
    ["offener Körper", "offene Körper"],
);
const SHAPELESS: Words = Words(
    ["part without a shape", "parts without a shape"],
    ["Bauteil ohne Form", "Bauteile ohne Form"],
);
const BOLTS: Words = Words(
    ["bolt or screw", "bolts and screws"],
    ["Bolzen oder Schraube", "Bolzen und Schrauben"],
);
const END_JOINTS: Words = Words(
    ["joint of an end type", "joints of end types"],
    ["Verbindung aus Endtypen", "Verbindungen aus Endtypen"],
);
const STRANGE: Words = Words(
    ["thing of an unknown kind", "things of an unknown kind"],
    ["Ding unbekannter Art", "Dinge unbekannter Art"],
);
const LINES: Words = Words(["line", "lines"], ["Linie", "Linien"]);

impl Words {
    pub fn counted(&self, count: usize) -> Message {
        let Self(en, de) = self;
        let pick =
            |[one, many]: [&str; 2]| format!("{count} {}", if count == 1 { one } else { many });
        Message::new(pick(*en), pick(*de))
    }
}

/// `a, b and c`, or `a, b, c and more`.
pub(crate) fn listed(items: &[Message], and_more: bool) -> Message {
    let list = |text: fn(&Message) -> &String, and: &str, more: &str| {
        let mut words: Vec<&str> = items.iter().map(|item| text(item).as_str()).collect();
        if and_more {
            words.push(more);
        }
        match words.split_last() {
            Some((last, [])) => (*last).to_owned(),
            Some((last, first)) => format!("{} {and} {last}", first.join(", ")),
            None => String::new(),
        }
    };
    Message::new(
        list(|item| &item.en, "and", "more"),
        list(|item| &item.de, "und", "anderes"),
    )
}

/// One sentence about what is missing or not sure. `is_more` if the details name more than this.
pub(crate) fn what_lacks(items: &[Message], is_more: bool) -> Option<Message> {
    let (named, rest) = items.split_at(items.len().min(3));
    let is_more = is_more || !rest.is_empty();
    if named.is_empty() {
        return is_more.then(|| {
            Message::new(
                "What else is missing or not sure is among the messages.",
                "Was sonst fehlt oder unsicher ist, steht in den Meldungen.",
            )
        });
    }
    let what = listed(named, is_more);
    Some(Message::new(
        format!("Missing or not sure: {}; see the messages.", what.en),
        format!("Fehlt oder ist unsicher: {}; siehe Meldungen.", what.de),
    ))
}

/// Walls and roof elements with the parts that name them. Where no part does, those with the same
/// group and subgroup belong to it.
fn groups_of(file: &CadworkFile, parts: &[Part]) -> Vec<Group> {
    let there: BTreeSet<i64> = parts.iter().map(|part| part.id).collect();
    let is_envelope = |given: &&Given| {
        matches!(given.kind, ElementKind::Wall | ElementKind::Roof) && there.contains(&given.id)
    };
    let envelopes: Vec<&Given> = file.elements.iter().filter(is_envelope).collect();
    let mut groups: BTreeMap<i64, Group> = BTreeMap::new();
    let mut place_of: HashMap<i64, i64> = HashMap::new();
    for envelope in &envelopes {
        let words = [&envelope.name, &envelope.group, &envelope.subgroup];
        let words = words.into_iter().flatten().map(|word| word.trim());
        let words: Vec<&str> = words.filter(|word| !word.is_empty()).collect();
        let group = Group {
            name: words.join(" "),
            number: envelope.production_number.filter(|number| *number > 0),
            parts: vec![envelope.id],
        };
        groups.insert(envelope.id, group);
        place_of.insert(envelope.id, envelope.id);
    }
    let others = || {
        let there = file.elements.iter().filter(|e| there.contains(&e.id));
        there.filter(|e| !matches!(e.kind, ElementKind::Wall | ElementKind::Roof))
    };
    for given in others() {
        let mut parents = given.parents.iter();
        let parent = parents.find(|p| p.relation == Relation::Member && groups.contains_key(&p.id));
        if let Some(parent) = parent {
            place_of.insert(given.id, parent.id);
        }
    }
    let named: BTreeSet<i64> = others()
        .filter_map(|given| place_of.get(&given.id).copied())
        .collect();
    let key = |given: &Given| {
        let group = given
            .group
            .clone()
            .filter(|group| !group.trim().is_empty())?;
        Some((group, given.subgroup.clone().unwrap_or_default()))
    };
    let mut by_name = HashMap::new();
    for envelope in envelopes.iter().filter(|e| !named.contains(&e.id)) {
        if let Some(key) = key(envelope) {
            by_name.entry(key).or_insert(envelope.id);
        }
    }
    for given in others() {
        let place = place_of.get(&given.id).copied();
        let place = place.or_else(|| by_name.get(&key(given)?).copied());
        if let Some(group) = place.and_then(|place| groups.get_mut(&place)) {
            group.parts.push(given.id);
        }
    }
    // An envelope alone is no assembly.
    let groups = groups.into_values();
    groups.filter(|group| group.parts.len() > 1).collect()
}

/// Names and texts; the material is already in place.
fn attributes(element: &mut Element, given: &Given, language: Language) {
    let german = language == Language::German;
    let text = |text: &Option<String>| text.clone().unwrap_or_default();
    let a = &mut element.attributes;
    a.name = text(&given.name);
    a.group = text(&given.group);
    a.subgroup = text(&given.subgroup);
    a.comment = text(&given.comment);
    let mut put = |title: &str, value: &str| {
        if value.trim().is_empty() {
            return;
        }
        // Titles need not differ in the file.
        let mut key = title.trim().to_owned();
        let mut again = 2;
        while a.user.contains_key(&key) {
            key = format!("{} {again}", title.trim());
            again += 1;
        }
        a.user.insert(key, value.to_owned());
    };
    if let Some(profile) = &given.profile {
        put(if german { "Profil" } else { "Profile" }, profile);
    }
    if let Some(article) = &given.article {
        put(if german { "Artikel" } else { "Article" }, article);
    }
    if let Some(assembly) = &given.assembly_number {
        put(if german { "Baugruppe" } else { "Assembly" }, assembly);
    }
    for user in &given.user_attributes {
        if user.title.trim().is_empty() {
            let word = if german { "Benutzer" } else { "User" };
            put(&format!("{word} {}", user.number), &user.value);
        } else {
            put(&user.title, &user.value);
        }
    }
    for other in &given.other_attributes {
        if let Some(title) = &other.type_name {
            put(title, &other.value);
        }
    }
}

/// The timber of a part as the database gives it, seen from its axis: X from 0 to the length, the
/// section with its middle on the axis.
struct Timber {
    shape: SectionShape,
    length: f64,
    width: f64,
    height: f64,
}

impl Timber {
    fn of(given: &Given) -> Option<Self> {
        let (section, length) = given.section.zip(given.length)?;
        let sizes = [length, section.width, section.height];
        let sound = sizes.iter().all(|size| size.is_finite() && *size > 0.0);
        sound.then_some(Self {
            shape: section.shape,
            length,
            width: section.width,
            height: section.height,
        })
    }

    fn low(&self) -> DVec3 {
        DVec3::new(0.0, -self.width / 2.0, -self.height / 2.0)
    }

    fn high(&self) -> DVec3 {
        DVec3::new(self.length, self.width / 2.0, self.height / 2.0)
    }

    /// Its section, if that is one of ours.
    fn section(&self) -> Option<Section> {
        let (width, height) = (self.width, self.height);
        match self.shape {
            SectionShape::Rectangle => Some(Section::Rect { width, height }),
            SectionShape::Round if (width - height).abs() <= NEAR => {
                Some(Section::Round { diameter: width })
            }
            _ => None,
        }
    }
}

fn vector([x, y, z]: [f64; 3]) -> DVec3 {
    DVec3::new(x, y, z)
}

fn axis_of(given: &Given) -> Option<Frame> {
    let frame = given.frame.as_ref()?;
    Frame::new(vector(frame.origin), vector(frame.x), vector(frame.y)).ok()
}

/// The frame with its origin moved to a place given in it.
fn shifted(frame: &Frame, to: DVec3) -> Result<Frame, ModelError> {
    Ok(frame.moved(frame.vector_to_world(to))?)
}

struct Found {
    element: Element,
    became: Became,
    carving: Carving,
}

impl Found {
    fn new(element: Element, became: Became) -> Self {
        Self {
            element,
            became,
            carving: Carving::default(),
        }
    }
}

/// A part whose shape is missing, as the uncut timber.
fn blank_of(given: &Given) -> Result<Found, ModelError> {
    let missing = ModelError::Invalid("a body needs faces or edges");
    let (Some(axis), Some(timber)) = (axis_of(given), Timber::of(given)) else {
        return Err(missing);
    };
    let section = timber.section().unwrap_or(Section::Rect {
        width: timber.width,
        height: timber.height,
    });
    let frame = shifted(&axis, timber.low())?;
    let element = Element::beam(frame, section, timber.length)?;
    Ok(Found::new(element, Became::Beam))
}

fn element_of(
    given: &Given,
    brep: &Brep,
    known: &mut Known,
    source: &str,
) -> Result<Found, ModelError> {
    let nothing = || ModelError::Invalid("a body needs faces or edges");
    let axis = match axis_of(given) {
        Some(axis) => axis,
        None => Frame::WORLD.moved(brep.bounds().ok_or_else(nothing)?.min)?,
    };
    let own = brep.seen_from(&axis)?;
    let bounds = own.bounds().ok_or_else(nothing)?;
    let timber = Timber::of(given);
    if given.is_panel()
        && let Some(panel) = panel_of(&own, &bounds, &axis)
    {
        return Ok(Found::new(panel, Became::Panel));
    }
    // The space that a wall takes is no beam, even if it is a box.
    let envelope = matches!(
        given.kind,
        ElementKind::Wall | ElementKind::Roof | ElementKind::Opening
    );
    if let Some(timber) = timber.as_ref().filter(|_| !envelope) {
        let (low, high) = (timber.low(), timber.high());
        let carving = match timber.section() {
            Some(Section::Rect { .. }) => carving_of(&own, low, high),
            Some(Section::Round { diameter }) => {
                fills_rod(&own, timber.length, diameter).then(Carving::default)
            }
            None => None,
        };
        if let Some((section, carving)) = timber.section().zip(carving) {
            let frame = shifted(&axis, low)?;
            return Ok(Found {
                element: Element::beam(frame, section, timber.length)?,
                became: Became::Beam,
                carving,
            });
        }
    }
    // The timber it is cut from, if the shape stays inside; else the box around the shape.
    let inside = timber.as_ref().filter(|timber| {
        (bounds.min - timber.low()).min_element() >= -INSIDE
            && (timber.high() - bounds.max).min_element() >= -INSIDE
    });
    let (low, section, length) = match inside.and_then(|t| Some((t, t.section()?))) {
        Some((timber, section)) => (timber.low(), section, timber.length),
        None => {
            // What the database says is rounded better than what the shape gives.
            let stated = timber.map_or(DVec3::ZERO, |timber| timber.high() - timber.low());
            let size = bounds.size();
            let pick = |stated: f64, real: f64| {
                let better = stated >= real - INSIDE;
                if better { stated } else { real }.max(ALIKE)
            };
            let section = Section::Rect {
                width: pick(stated.y, size.y),
                height: pick(stated.z, size.z),
            };
            (bounds.min, section, pick(stated.x, size.x))
        }
    };
    let frame = shifted(&axis, low)?;
    let brep = known.shared(brep.seen_from(&frame)?)?;
    let became = if brep.is_closed() {
        Became::Body
    } else {
        Became::Surface
    };
    let body = Body {
        section,
        length,
        brep,
        source: source.to_owned(),
        profile: None,
    };
    Ok(Found::new(Element::body(frame, body)?, became))
}

/// One piece without hollows.
fn is_plain(brep: &Brep) -> bool {
    brep.is_closed() && matches!(brep.pieces.as_slice(), [piece] if piece.shells.len() == 1)
}

/// The straight cuts and the notches that make the shape of a box, seen from its lowest corner. None
/// if there is more to it, such as a bore.
fn carving_of(brep: &Brep, low: DVec3, high: DVec3) -> Option<Carving> {
    let bounds = brep.bounds()?;
    // The timber is as long as the part, but a cut along it can take a whole side away.
    let reach = (bounds.min.x - low.x).max(high.x - bounds.max.x);
    if reach > NEAR {
        return None;
    }
    let mut found = Carving::of(brep, low, high, NEAR, MOST_CUTS)?;
    for plane in found
        .cuts
        .iter_mut()
        .chain(found.notches.iter_mut().flatten())
    {
        *plane = Plane::new(plane.origin() - low, plane.normal()).ok()?;
    }
    Some(found)
}

/// A round timber about the X axis.
fn fills_rod(brep: &Brep, length: f64, diameter: f64) -> bool {
    let Some(bounds) = brep.bounds() else {
        return false;
    };
    let along = |frame: &Frame| frame.z().x.abs() > 1.0 - 1e-9;
    is_plain(brep)
        && bounds.min.x.abs() <= NEAR
        && (bounds.max.x - length).abs() <= NEAR
        && brep.faces.iter().all(|face| match &face.surface {
            Surface::Plane(frame) => {
                let x = frame.origin().x;
                along(frame) && (x.abs() <= NEAR || (x - length).abs() <= NEAR)
            }
            Surface::Cylinder { frame, radius } => {
                along(frame)
                    && frame.origin().with_x(0.0).length() <= NEAR
                    && (radius - diameter / 2.0).abs() <= NEAR
            }
            _ => false,
        })
}

/// A part of the same thickness everywhere, with straight edges and sides square to its face. The
/// thickness runs along Z.
fn panel_of(brep: &Brep, bounds: &Aabb, seen_from: &Frame) -> Option<Element> {
    if !is_plain(brep) {
        return None;
    }
    let [u, v, up] = [DVec3::X, DVec3::Y, DVec3::Z];
    let thickness = bounds.size().z;
    let (bottom, top) = (bounds.min.dot(up), bounds.max.dot(up));
    // One face lies on the bottom and one on the top; the others stand between them.
    let mut lids = Vec::new();
    for face in &brep.faces {
        let Surface::Plane(frame) = &face.surface else {
            return None;
        };
        let lean = frame.z().dot(up).abs();
        if lean > 1.0 - 1e-9 {
            let at = frame.origin().dot(up);
            lids.push((face, at));
        } else if lean > 1e-7 {
            return None;
        }
    }
    let on = |at: f64, side: f64| (at - side).abs() <= NEAR;
    let (lid, _) = match lids.as_slice() {
        [a, b] if on(a.1, bottom) && on(b.1, top) => a,
        [a, b] if on(b.1, bottom) && on(a.1, top) => b,
        _ => return None,
    };
    let mut rings = Vec::new();
    for ring in &lid.loops {
        rings.push(corners(brep, ring)?);
    }
    let mut rings: Vec<Vec<DVec2>> = rings
        .into_iter()
        .map(|ring| {
            ring.iter()
                .map(|p| DVec2::new(p.dot(u), p.dot(v)))
                .collect()
        })
        .collect();
    // The outline is the ring that reaches farthest.
    let reach = |ring: &Vec<DVec2>| {
        let far = ring.iter().map(|p| p.x);
        far.fold(f64::MIN, f64::max)
    };
    rings.sort_by(|a, b| reach(b).total_cmp(&reach(a)));
    let mut rings = rings.into_iter();
    let outer = rings.next()?;
    // The outline starts at its lowest corner, so that the panel lies like one that is drawn.
    let corner = DVec2::new(bounds.min.dot(u), bounds.min.dot(v));
    let flush = |ring: Vec<DVec2>| ring.into_iter().map(|p| p - corner).collect::<Vec<_>>();
    let outline = Region::new(flush(outer), rings.map(flush).collect()).ok()?;
    let origin = seen_from.point_to_world(u * corner.x + v * corner.y + up * bottom);
    let (x, y) = (seen_from.vector_to_world(u), seen_from.vector_to_world(v));
    let frame = Frame::new(origin, x, y).ok()?;
    Element::panel(frame, outline, thickness).ok()
}

/// The corners of a ring of straight edges.
fn corners(brep: &Brep, ring: &Loop) -> Option<Vec<DVec3>> {
    let Loop::Edges(uses) = ring else { return None };
    let corner = |used: &frato_geom::brep::EdgeUse| {
        let edge = brep.edges.get(usize::try_from(used.edge).ok()?)?;
        let [from, to] = edge.vertices;
        let start = if used.forward { from } else { to };
        let straight = matches!(edge.curve, Curve::Line { .. });
        let start = brep.vertices.get(usize::try_from(start).ok()?)?;
        straight.then_some(*start)
    };
    uses.iter().map(corner).collect()
}

/// The shapes so far, so that equal parts share one. It is then built, stored and numbered once.
#[derive(Default)]
struct Known(HashMap<[u64; 6], Vec<SharedBrep>>);

impl Known {
    fn shared(&mut self, brep: Brep) -> Result<SharedBrep, ModelError> {
        // Parts whose size lies just between two numbers may be missed, which only costs time.
        let size = brep.bounds().map_or(DVec3::ZERO, |bounds| bounds.size());
        let [x, y, z] = size.round().to_array().map(f64::to_bits);
        let count = |n: usize| u64::try_from(n).unwrap_or(u64::MAX);
        let (faces, edges) = (count(brep.faces.len()), count(brep.edges.len()));
        let key = [faces, edges, count(brep.vertices.len()), x, y, z];
        let alike = self.0.entry(key).or_default();
        if let Some(found) = alike.iter().find(|other| other.is_like(&brep, ALIKE)) {
            return Ok(found.clone());
        }
        let new = SharedBrep::new(brep)?;
        alike.push(new.clone());
        Ok(new)
    }
}
