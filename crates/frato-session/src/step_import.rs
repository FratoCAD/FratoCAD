//! STEP files of other programs: their parts as bodies in the drawing.
//!
//! STEP knows shapes, names and places, but neither timbers nor cuts. So every part stays a body in its exact shape,
//! such as a welded steel part from the locksmith or a connector from its maker.

use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use frato_command::{
    CommandError, CommandGroup, CommandSpec, Fallback, Message, Outcome, ParamKind,
};
use frato_geom::{Brep, DVec3, Frame, SharedBrep};
use frato_timber::{Body, Element, ElementId, ModelError, Role, Section};
use serde_json::json;

use crate::cadwork::{BODIES, OPEN, Words, listed};
use crate::commands::{busy, model_error, refused};
use crate::doc::Doc;
use crate::geometry::{StepShape, StepShapes};
use crate::modules::Module;
use crate::params::{Args, need};
use crate::session::Session;
use crate::specs::{p, spec, t};

pub(crate) static MODULE: Module = Module {
    specs: SPECS,
    run: |session, id, args| match id {
        "file.import_step" => session.import_step(args),
        _ => Err(CommandError::Unknown(id.to_owned())),
    },
    available: |_, _, _| Ok(()),
};

static SPECS: &[CommandSpec] = &[spec(
    "file.import_step",
    t("readstep", "stepeinlesen"),
    t("Read STEP", "STEP einlesen"),
    t(
        "Adds the parts of a STEP file to this drawing as bodies in their exact shape, such as steel parts from the locksmith. Several parts come as an assembly with the name of the file.",
        "Fügt die Teile einer STEP-Datei als Körper mit genauer Form in diese Zeichnung ein, zum Beispiel Stahlteile vom Schlosser. Mehrere Teile kommen als Baugruppe mit dem Namen der Datei.",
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
const MOST_BYTES: u64 = 256 << 20;
/// The least size of the timber that a body is cut from, in mm: a flat surface has no thickness.
const THIN: f64 = 1e-3;
/// Most letters of a name.
const MOST_LETTERS: usize = 200;
/// Most bodies that could not be read that the messages explain one by one.
const MOST_TOLD: usize = 10;

const MISSING: Words = Words(
    ["body that cannot be read", "bodies that cannot be read"],
    [
        "Körper, der sich nicht lesen lässt",
        "Körper, die sich nicht lesen lassen",
    ],
);
const IMPOSSIBLE: Words = Words(
    [
        "body of impossible size or too far from the origin",
        "bodies of impossible size or too far from the origin",
    ],
    [
        "Körper mit unmöglichen Maßen oder zu weit weg vom Nullpunkt",
        "Körper mit unmöglichen Maßen oder zu weit weg vom Nullpunkt",
    ],
);

fn unreadable(why: &Message) -> CommandError {
    refused(
        format!("The STEP file cannot be read: {}", why.en),
        format!("Die STEP-Datei lässt sich nicht lesen: {}", why.de),
    )
}

/// Whether the text begins as every STEP file does. Blanks and a comment can stand before it.
fn is_step(text: &str) -> bool {
    let start: String = text.chars().take(2000).collect();
    start.contains("ISO-10303-21")
}

fn no_step(path: &Path, why: &Message) -> CommandError {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    refused(
        format!(
            "“{name}” is no STEP file: it does not begin like one. ({})",
            why.en
        ),
        format!(
            "„{name}“ ist keine STEP-Datei: Sie fängt nicht so an. ({})",
            why.de
        ),
    )
}

impl Session {
    fn import_step(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let path = PathBuf::from(need(args.text("path"), "path")?);
        let at = args.vector("at").unwrap_or(DVec3::ZERO);
        let text = read(&path)?;
        let geometry = self
            .with_engine(|engine| Arc::clone(engine.geometry()))
            .ok_or_else(busy)?;
        let found = geometry
            .read_step(&text)
            .map_err(|error| match is_step(&text) {
                true => unreadable(&error.text()),
                false => no_step(&path, &error.text()),
            })?;
        drop(text);
        let (elements, impossible) = elements_of(&found, at);
        let missing: Vec<Message> = [(found.missing.len(), MISSING), (impossible, IMPOSSIBLE)]
            .iter()
            .filter(|(count, _)| *count > 0)
            .map(|(count, words)| words.counted(*count))
            .collect();
        let reasons = found.missing.iter().take(MOST_TOLD);
        let reasons: Vec<Message> = reasons.map(|why| Message::new(why, why)).collect();
        if elements.is_empty() {
            let mut why = listed(&missing, false);
            if missing.is_empty() {
                why = Message::new("there is no body in it", "darin ist kein Körper");
            }
            if let Some(first) = reasons.first() {
                why = Message::new(
                    format!("{} ({})", why.en, first.en),
                    format!("{} ({})", why.de, first.de),
                );
            }
            return Err(unreadable(&why));
        }
        let name = path.file_stem().unwrap_or_default().to_string_lossy();
        self.bring(
            Message::new("Read STEP file", "STEP-Datei einlesen"),
            None,
            |doc, outcome| {
                let surfaces = elements.iter().filter(|one| one.role == Role::Auxiliary);
                let surfaces = surfaces.count();
                let bodies = elements.len() - surfaces;
                let assemblies = usize::from(fill(doc, elements, &name)?);
                outcome.value = json!({
                    "bodies": bodies,
                    "surfaces": surfaces,
                    "missing": found.missing.len() + impossible,
                    "assemblies": assemblies,
                });
                let came = [(bodies, BODIES), (surfaces, OPEN)];
                let came = came.iter().filter(|(count, _)| *count > 0);
                let came: Vec<Message> = came.map(|(n, words)| words.counted(*n)).collect();
                let came = listed(&came, false);
                outcome.notes.push(Message::new(
                    format!("From the STEP file: {}.", came.en),
                    format!("Aus der STEP-Datei: {}.", came.de),
                ));
                if !missing.is_empty() {
                    let missing = listed(&missing, false);
                    outcome.notes.push(Message::new(
                        format!("Missing: {}.", missing.en),
                        format!("Es fehlt: {}.", missing.de),
                    ));
                }
                outcome.details.extend(reasons);
                Ok(())
            },
        )
    }
}

/// STEP files are plain ASCII. In names some programs still write letters of their own code page; those are replaced.
fn read(path: &std::path::Path) -> Result<String, CommandError> {
    let failed = |error: &std::io::Error| unreadable(&frato_io_native::reason(error));
    let file = File::open(path).map_err(|error| failed(&error))?;
    let mut bytes = Vec::new();
    let mut limited = file.take(MOST_BYTES + 1);
    limited
        .read_to_end(&mut bytes)
        .map_err(|error| failed(&error))?;
    if u64::try_from(bytes.len()).is_ok_and(|length| length > MOST_BYTES) {
        return Err(unreadable(&Message::new(
            "it is larger than 256 MiB",
            "sie ist größer als 256 MiB",
        )));
    }
    Ok(String::from_utf8(bytes)
        .unwrap_or_else(|error| String::from_utf8_lossy(error.as_bytes()).into_owned()))
}

/// One element for each place of each body, and how many of them are impossible.
fn elements_of(found: &StepShapes, at: DVec3) -> (Vec<Element>, usize) {
    let mut elements = Vec::new();
    let mut impossible = 0;
    for shape in &found.shapes {
        let Ok((body, own)) = body_of(&shape.brep) else {
            impossible += shape.places.len();
            continue;
        };
        for place in &shape.places {
            match element(shape, &body, &own, place, at) {
                Ok(element) => elements.push(element),
                Err(_) => impossible += 1,
            }
        }
    }
    (elements, impossible)
}

fn element(
    shape: &StepShape,
    body: &Body,
    own: &Frame,
    place: &Frame,
    at: DVec3,
) -> Result<Element, ModelError> {
    let origin = place.point_to_world(own.origin()) + at;
    let (x, y) = (
        place.vector_to_world(own.x()),
        place.vector_to_world(own.y()),
    );
    let mut element = Element::body(Frame::new(origin, x, y)?, body.clone())?;
    if !body.is_solid() {
        // Nothing can be made of a mere surface, so it is in no list.
        element.role = Role::Auxiliary;
    }
    let name = shape.name.as_deref().unwrap_or_default().trim();
    let letters = name.chars().filter(|letter| !letter.is_control());
    element.attributes.name = letters.take(MOST_LETTERS).collect();
    Ok(element)
}

/// The body in the smallest box along its own axes, with the longest side along X as for a timber, and where this box
/// is.
fn body_of(brep: &Brep) -> Result<(Body, Frame), ModelError> {
    let empty = ModelError::Invalid("a body without points");
    let size = brep.bounds().ok_or(empty)?.size();
    // Turned in a circle, so that it is no mirror image. Of equal sides the first one counts.
    let axes = if size.x >= size.y - THIN && size.x >= size.z - THIN {
        [DVec3::X, DVec3::Y]
    } else if size.y >= size.z - THIN {
        [DVec3::Y, DVec3::Z]
    } else {
        [DVec3::Z, DVec3::X]
    };
    let turned = Frame::new(DVec3::ZERO, axes[0], axes[1])?;
    let bounds = brep.seen_from(&turned)?.bounds();
    let bounds = bounds.ok_or(ModelError::Invalid("a body without points"))?;
    let own = turned.moved(turned.vector_to_world(bounds.min))?;
    let size = bounds.size().max(DVec3::splat(THIN));
    let body = Body {
        section: Section::Rect {
            width: size.y,
            height: size.z,
        },
        length: size.x,
        brep: SharedBrep::new(brep.seen_from(&own)?)?,
        source: "STEP".to_owned(),
        profile: None,
    };
    Ok((body, own))
}

/// Adds the elements, several as one assembly. Says whether there is one.
fn fill(doc: &mut Doc, elements: Vec<Element>, name: &str) -> Result<bool, CommandError> {
    let ids: Result<Vec<ElementId>, _> = elements
        .into_iter()
        .map(|element| doc.model.add_element(element).map_err(model_error))
        .collect();
    let ids = ids?;
    // A drawing holds many assemblies, but not any number. Without one the parts stay single.
    Ok(ids.len() > 1 && doc.assemblies.create(&ids, name, "", false).is_ok())
}
