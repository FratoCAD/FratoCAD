//! GLB and STL: the drawing as it is seen, for viewers and 3D printers.

use std::path::PathBuf;
use std::sync::Arc;

use frato_command::{
    CommandError, CommandGroup, CommandSpec, Fallback, Language, Message, Outcome, ParamKind,
};
use frato_io_mesh::{Item, Surface, glb, stl};
use frato_materials::Filling;
use serde_json::json;

use crate::braces::mm;
use crate::commands::{busy, not_built, refused, write_file};
use crate::doc::PRODUCTION;
use crate::exchange::{AUXILIARY, HARDWARE, kept_out, need_some};
use crate::modules::Module;
use crate::params::{Args, bad, need};
use crate::session::Session;
use crate::specs::{p, spec, t};
use crate::storey_names::IN_STOREY;
use crate::views::{IN_VIEW, PARTS};

pub(crate) static MODULE: Module = Module {
    specs: SPECS,
    run: |session, id, args| match id {
        "file.export_mesh" => session.export_mesh(args),
        _ => Err(CommandError::Unknown(id.to_owned())),
    },
    available: |session, _, _| session.need_elements(),
};

/// The smallest scale, as 1 to this.
const SMALLEST: f64 = 1000.0;
/// Bolts and plates have no material of their own.
const STEEL: [u8; 3] = [150, 155, 160];

static SPECS: &[CommandSpec] = &[spec(
    "file.export_mesh",
    t("glb", "glb"),
    t("Export 3D model", "3D-Modell ausgeben"),
    t(
        "Writes the drawing as it is seen: as GLB with names and colours, for viewers, phones and presentations, or as STL for a 3D printer. The ending of the file says which. Measures and lists come from the drawing, not from such a file.",
        "Schreibt die Zeichnung so, wie sie zu sehen ist: als GLB mit Namen und Farben, für Betrachter, Handys und Präsentationen, oder als STL für einen 3D-Drucker. Die Endung der Datei sagt, was es wird. Maße und Listen kommen aus der Zeichnung, nicht aus so einer Datei.",
    ),
    CommandGroup::File,
    None,
    &[
        p("path", "File", "Datei", ParamKind::Path, Fallback::Required),
        p(
            "scale",
            "Scale 1 to …, for example 50 for a model to print",
            "Maßstab 1 zu …, zum Beispiel 50 für ein Modell zum Drucken",
            ParamKind::Number,
            Fallback::Number(1.0),
        ),
        PARTS,
        IN_STOREY,
        IN_VIEW,
        HARDWARE,
        AUXILIARY,
    ],
)];

impl Session {
    fn export_mesh(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let path = PathBuf::from(need(args.text("path"), "path")?);
        let ending = path.extension().unwrap_or_default().to_ascii_lowercase();
        let is_glb = ending == "glb";
        if !is_glb && ending != "stl" {
            return Err(bad(
                "path",
                "the file has to end in .glb or .stl",
                "Die Datei muss auf .glb oder .stl enden",
            ));
        }
        let scale = args.number("scale").unwrap_or(1.0);
        if !(1.0..=SMALLEST).contains(&scale) {
            return Err(bad(
                "scale",
                "1 to 1000 are possible, 50 means 1:50",
                "Möglich sind 1 bis 1000, 50 bedeutet 1:50",
            ));
        }
        let plan = self
            .with_engine(|engine| {
                engine.wait_for_parts();
                engine.plan().cloned()
            })
            .flatten()
            .ok_or_else(busy)?;
        let doc = self.history.state();
        let mut names = doc.names.resolver();
        let with_auxiliary = args.flag("auxiliary") == Some(true);
        let only = self.parts_for_file(args)?;
        let bought = doc.bought();
        let mut out = 0;
        let mut parts = Vec::new();
        let mut included = Vec::new();
        for planned in plan.parts.iter().filter(|part| only.has(part.id)) {
            let Some(element) = doc.model.element(planned.id) else {
                continue;
            };
            if !with_auxiliary && !doc.is_built(planned.id, &bought) {
                out += 1;
                continue;
            }
            included.push(planned.id);
            let done = self
                .with_engine(|engine| engine.evaluated(&planned.key).cloned())
                .flatten()
                .ok_or_else(|| not_built(&doc.model, planned.id))?;
            let attributes = &element.attributes;
            let name = match attributes.name.trim() {
                "" => planned.id.code(),
                name => name.to_owned(),
            };
            let number = doc.number(PRODUCTION, planned.id);
            let surface = match self.materials.look(&attributes.material).filling {
                Filling::Glass => Surface::Glass,
                Filling::Metal => Surface::Metal,
                _ => Surface::Dull,
            };
            parts.push((
                name,
                number.map_or_else(String::new, |number| number.to_string()),
                attributes.material.as_str(),
                Arc::clone(&done.mesh),
                element.frame,
                names.seen_colour(attributes, &self.materials),
                surface,
            ));
        }
        need_some(parts.len(), out)?;
        let written = included.iter().map(|id| id.0);
        let hardware = self.hardware_for(args, with_auxiliary, written, |item, _| item)?;
        let language = self.csv.language;
        let of_steel = hardware.iter().map(|item| {
            let name = item.pieces.first();
            name.map_or_else(String::new, |piece| piece.article.name(language))
        });
        let of_steel: Vec<String> = of_steel.collect();
        let steel = hardware.iter().zip(&of_steel).map(|(item, name)| Item {
            name,
            number: "",
            material: match language {
                Language::German => "Stahl",
                Language::English => "Steel",
            },
            mesh: &item.mesh,
            frame: &item.frame,
            colour: STEEL,
            surface: Surface::Metal,
        });
        let timbers =
            parts.iter().map(
                |(name, number, material, mesh, frame, colour, surface)| Item {
                    name,
                    number,
                    material,
                    mesh,
                    frame,
                    colour: *colour,
                    surface: *surface,
                },
            );
        let items: Vec<Item<'_>> = timbers.chain(steel).collect();
        let written = match is_glb {
            true => glb(&self.title(), &items, 1.0 / scale),
            false => stl(&items, 1.0 / scale),
        };
        let written = written.map_err(|error| {
            refused(
                format!("The file could not be made: {error}"),
                format!("Die Datei ließ sich nicht erzeugen: {}", error.german()),
            )
        })?;
        write_file(&path, &written.bytes)?;
        let moved = written.moved_from.map(|from| {
            let point = |language| {
                let [x, y, z] = from.to_array().map(|value| mm(value, language));
                format!("{x}; {y}; {z}")
            };
            Message::new(
                format!(
                    "The model lies far from the origin. The origin of the file is the point {}.",
                    point(Language::English)
                ),
                format!(
                    "Das Modell liegt weit weg vom Nullpunkt. Der Nullpunkt der Datei ist der Punkt {}.",
                    point(Language::German)
                ),
            )
        });
        Ok(Outcome {
            value: json!({"parts": parts.len(), "hardware": hardware.len()}),
            notes: moved
                .into_iter()
                .chain(doc.output("all", included).1)
                .collect(),
            details: kept_out(out).into_iter().collect(),
            ..Outcome::default()
        })
    }
}
