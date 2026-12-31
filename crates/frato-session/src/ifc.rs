//! IFC files: their elements for the drawing.
//!
//! The reader finds the timber, the cuts and the shapes; it borrows the geometry kernel for openings
//! and notches. Here every row becomes an element with its joints, walls with their studs become
//! assemblies, and what belongs to the building around gets an assembly of its own by storeys: it is
//! seen, can be hidden in one go, and is in no list.

use std::collections::{BTreeMap, BTreeSet};
use std::fs::File;
use std::path::PathBuf;
use std::sync::Arc;

use frato_command::{CommandError, Language, Message, Outcome, plural};
use frato_geom::{Brep, Cut, DVec3, Frame, Plane, Region, Shape, SharedBrep};
use frato_io_ifc::{
    AttributeValue, Carved, Drill, Import, ImportedElement, ImportedKind, Layer, Limits, Location,
    ONLY_STOREY, Purpose, Role as IfcRole, Section as IfcSection, import_ifc,
};
use frato_timber::{
    Body, Drilling, Element, ElementId, JointId, JointParams, Kind, ModelError, Part, PartCut,
    PlaneCut, Recess, RecessSide, Role, Section,
};
use serde_json::json;

use crate::assemblies::prefix_of;
use crate::cadwork::{BEAMS, BODIES, COVERS, OPEN, PANELS, Words, hidden_note, listed, what_lacks};
use crate::commands::{busy, model_error, refused};
use crate::doc::{Doc, PRODUCTION};
use crate::geometry::Geometry;
use crate::names::material_colour;
use crate::params::{Args, need};
use crate::session::Session;

const SURFACES: Words = Words(["flat face", "flat faces"], ["Fläche", "Flächen"]);
const BUILDING: Words = Words(
    ["part of the building", "parts of the building"],
    ["Teil des Gebäudes", "Teile des Gebäudes"],
);
const BOUGHT: Words = Words(
    ["other bought part", "other bought parts"],
    ["anderes Kaufteil", "andere Kaufteile"],
);
const FITTED: Words = Words(
    ["part of windows and doors", "parts of windows and doors"],
    [
        "Teil von Fenstern und Türen",
        "Teile von Fenstern und Türen",
    ],
);
const SHAPELESS: Words = Words(
    ["part of unreadable shape", "parts of unreadable shape"],
    ["Bauteil ohne lesbare Form", "Bauteile ohne lesbare Form"],
);
const UNCUT: Words = Words(
    ["part that lacks cuts", "parts that lack cuts"],
    [
        "Bauteil mit fehlenden Schnitten",
        "Bauteile mit fehlenden Schnitten",
    ],
);

const OTHER_VOLUME: Words = Words(
    [
        "part of another volume than the file states",
        "parts of another volume than the file states",
    ],
    [
        "Teil mit anderem Rauminhalt als in der Datei angegeben",
        "Teile mit anderem Rauminhalt als in der Datei angegeben",
    ],
);

/// The key in the file of a drawing under which it keeps where the house of an IFC file was.
const IFC_ORIGIN: &str = "ifc_origin";

impl Session {
    pub(crate) fn import_ifc(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let path = PathBuf::from(need(args.text("path"), "path")?);
        let unreadable = |english: &dyn std::fmt::Display, german: String| {
            refused(
                format!("The IFC file cannot be read: {english}"),
                format!("Die IFC-Datei lässt sich nicht lesen: {german}"),
            )
        };
        let file = File::open(&path).map_err(|error| {
            let why = frato_io_native::reason(&error);
            unreadable(&why.en, why.de)
        })?;
        let geometry = self
            .with_engine(|engine| Arc::clone(engine.geometry()))
            .ok_or_else(busy)?;
        let mut names = self.history.state().names.resolver();
        let carve = |blank: &Shape, cuts: &[Cut]| carved(geometry.as_ref(), blank, cuts);
        let known = self.ifc_origin();
        let import = import_ifc(file, &Limits::default(), known, &carve)
            .map_err(|error| unreadable(&error, error.german()))?;
        let language = self.csv.language;
        let read = Read {
            elements: import
                .elements
                .iter()
                .map(|row| {
                    let mut element = element_of(row, &import, language).ok()?;
                    let attributes = &mut element.attributes;
                    // What it looks like anyway by its name or its material is no colour of its own.
                    let is_own = |colour: &[u8; 3]| {
                        names.colour_of(attributes) != Some(*colour)
                            && material_colour(attributes, &self.materials) != *colour
                    };
                    attributes.colour = row.colour.filter(is_own);
                    Some(element)
                })
                .collect(),
            name: path
                .file_stem()
                .map(|stem| stem.to_string_lossy().into_owned())
                .unwrap_or_default(),
            language,
            import,
        };
        if read.elements.iter().all(Option::is_none) {
            let notes = &read.import.notes;
            let list = |text: fn(&Message) -> &String| {
                let lines: Vec<&str> = notes.iter().map(|note| text(note).as_str()).collect();
                lines.join(" ")
            };
            let en = format!("There are no parts in this file. {}", list(|n| &n.en));
            let de = format!("In dieser Datei sind keine Bauteile. {}", list(|n| &n.de));
            return Err(refused(en.trim_end(), de.trim_end()));
        }
        let origin = read.import.location.origin;
        let mut hidden = BTreeSet::new();
        let outcome = self.bring(
            Message::new("Read IFC file", "IFC-Datei einlesen"),
            None,
            |doc, outcome| {
                hidden = read.fill(doc, outcome)?;
                Ok(())
            },
        )?;
        self.hide(hidden);
        if known.is_none() && origin != DVec3::ZERO {
            let origin = json!(origin.to_array());
            self.rest.insert(IFC_ORIGIN.to_owned(), origin);
        }
        Ok(outcome)
    }

    /// The point that was moved to the origin with the first file from far away in this drawing.
    fn ifc_origin(&self) -> Option<DVec3> {
        // Whoever starts again with an empty drawing may start with another house.
        self.need_elements().ok()?;
        let point = self.rest.get(IFC_ORIGIN)?;
        let point: [f64; 3] = serde_json::from_value(point.clone()).ok()?;
        Some(DVec3::from_array(point))
    }
}

/// The content of a file as it goes into a drawing.
struct Read {
    import: Import,
    /// One for each row of the import, or `None` if its sizes are impossible.
    elements: Vec<Option<Element>>,
    /// The name of the file.
    name: String,
    language: Language,
}

impl Read {
    fn pick<'a>(&self, english: &'a str, german: &'a str) -> &'a str {
        match self.language {
            Language::German => german,
            Language::English => english,
        }
    }

    /// Adds everything to a drawing and tells what came in. The elements to hide come back.
    fn fill(
        &self,
        doc: &mut Doc,
        outcome: &mut Outcome,
    ) -> Result<BTreeSet<ElementId>, CommandError> {
        // Numbers from the file only make sense while the drawing has none of its own.
        let numbered = doc.numbers.contains_key(PRODUCTION);
        let mut refused = 0;
        let mut ids = Vec::with_capacity(self.elements.len());
        for (row, element) in self.import.elements.iter().zip(&self.elements) {
            let Some(element) = element else {
                ids.push(None);
                continue;
            };
            let id = doc
                .model
                .add_element(element.clone())
                .map_err(model_error)?;
            ids.push(Some(id));
            for joint in joints_of(id, &element.frame, row) {
                refused += usize::from(doc.model.add_joint(joint).is_err());
            }
            // The tags of other programs are numbers of their own.
            let number = row.part_number.trim().parse::<u32>().ok();
            let is_ours = row.element_id.is_some() && !numbered;
            if let Some(number) = number.filter(|n| *n > 0 && is_ours) {
                let numbers = doc.numbers.entry(PRODUCTION.to_owned()).or_default();
                numbers.insert(id, number);
            }
        }
        let assemblies = self.assemblies(doc, &ids);
        let rows = || {
            let rows = self.import.elements.iter().zip(&ids);
            rows.filter_map(|(row, id)| Some((row, (*id)?)))
        };
        let envelopes = rows().filter(|(row, _)| row.purpose == Purpose::Envelope);
        let mut hidden: BTreeSet<ElementId> = envelopes.map(|(_, id)| id).collect();
        if hidden.len() == rows().count() {
            hidden.clear();
        }
        self.tell(doc, &ids, &hidden, assemblies, refused, outcome);
        Ok(hidden)
    }

    /// Makes an assembly of the building around and one of each wall with its timber. Says how many
    /// there are, and how many found no room in the drawing.
    fn assemblies(&self, doc: &mut Doc, ids: &[Option<ElementId>]) -> (usize, usize) {
        let wholes = &self.import.wholes;
        let (mut made, mut left) = (0, 0);
        // How deep each whole lies in others, and the outermost of them.
        let place = |whole: usize| {
            let (mut at, mut depth) = (whole, 0);
            while let Some(next) = wholes.get(at).and_then(|whole| whole.whole)
                && depth < wholes.len()
            {
                (at, depth) = (next, depth + 1);
            }
            (depth, at)
        };
        let places: Vec<(usize, usize)> = (0..wholes.len()).map(place).collect();
        let outermost = |whole: Option<usize>| places.get(whole?).map(|(_, outermost)| *outermost);
        let rows = || {
            let rows = self.import.elements.iter().zip(ids);
            rows.filter_map(|(row, id)| Some((row, (*id)?)))
        };
        let timber: BTreeSet<usize> = rows()
            .filter(|(row, _)| row.purpose == Purpose::Part)
            .filter_map(|(row, _)| outermost(row.whole))
            .collect();
        let mut inside: Vec<Vec<ElementId>> = vec![Vec::new(); wholes.len()];
        let mut building: BTreeMap<Option<usize>, Vec<ElementId>> = BTreeMap::new();
        for (row, id) in rows() {
            let with_timber = outermost(row.whole).is_some_and(|whole| timber.contains(&whole));
            if let Some(inside) = row.whole.and_then(|whole| inside.get_mut(whole))
                && with_timber
            {
                inside.push(id);
            } else if row.purpose != Purpose::Part {
                building.entry(row.storey).or_default().push(id);
            }
        }
        // As with the numbers of the parts.
        let is_numbered = doc.assemblies.iter().any(|own| own.number.is_some());
        // A drawing holds many assemblies, but not any number, and they are only so deep.
        let mut make = |doc: &mut Doc, parts: &[ElementId], name: &str, comment: &str| {
            let id = doc.assemblies.create(parts, name, comment, false).ok();
            made += usize::from(id.is_some());
            left += usize::from(id.is_none());
            id
        };
        let where_it_lies = whereabouts(&self.import.location, &self.name);
        let comment: Vec<&str> = where_it_lies
            .iter()
            .map(|text| self.pick(&text.en, &text.de))
            .collect();
        let comment = comment.join(" ");
        if building.len() > 1 {
            for (storey, parts) in &building {
                let name = storey.map(|storey| self.storey(storey));
                let without = self.pick("Without a storey", "Ohne Geschoss");
                make(doc, parts, name.as_deref().unwrap_or(without), "");
            }
        }
        let around: Vec<ElementId> = building.into_values().flatten().collect();
        if !around.is_empty() {
            make(doc, &around, &self.building(), &comment);
        }
        let mut order: Vec<usize> = (0..wholes.len()).collect();
        order.sort_by_key(|whole| std::cmp::Reverse(places.get(*whole).map(|place| place.0)));
        for place in order {
            let parts = inside
                .get_mut(place)
                .map(std::mem::take)
                .unwrap_or_default();
            let Some(whole) = wholes.get(place) else {
                continue;
            };
            // Other programs make an assembly of every beam. One part alone is one only if somebody made it here.
            if parts.len() > 1 || whole.is_joined.is_some() && !parts.is_empty() {
                let id = make(doc, &parts, whole.name.trim(), whole.comment.trim());
                if let Some(own) = id.and_then(|id| doc.assemblies.get_mut(id)) {
                    own.number = whole.number.filter(|_| !is_numbered);
                    own.prefix = prefix_of(&whole.prefix).unwrap_or_default();
                    own.joined = whole.is_joined == Some(true);
                }
            }
            if let Some(outer) = whole.whole.and_then(|outer| inside.get_mut(outer)) {
                outer.extend(parts);
            }
        }
        if around.is_empty() && self.import.location.origin != DVec3::ZERO {
            // Where the house was is kept with it.
            let all: Vec<ElementId> = ids.iter().flatten().copied().collect();
            let word = self.pick("Model from", "Modell aus");
            make(doc, &all, &format!("{word} {}", self.name), &comment);
        }
        (made, left)
    }

    /// The name of the assembly of all that belongs to the building.
    fn building(&self) -> String {
        format!(
            "{} {}",
            self.pick("Building from", "Gebäude aus"),
            self.name
        )
    }

    fn storey(&self, place: usize) -> String {
        storey_name(&self.import, place, self.language)
    }

    /// Three sentences about what came in, what is hidden and what is missing. The rest is among the
    /// messages.
    fn tell(
        &self,
        doc: &Doc,
        ids: &[Option<ElementId>],
        hidden: &BTreeSet<ElementId>,
        (assemblies, left): (usize, usize),
        refused: usize,
        outcome: &mut Outcome,
    ) {
        let import = &self.import;
        let (mut beams, mut panels, mut bodies, mut surfaces) = (0, 0, 0, 0);
        let (mut fitted, mut bought, mut building) = (0, 0, 0);
        let is_fitted = |whole: &frato_io_ifc::Whole| {
            matches!(whole.kind, ImportedKind::Window | ImportedKind::Door)
        };
        for (row, element) in import.elements.iter().zip(&self.elements) {
            let Some(element) = element else { continue };
            match (row.purpose, &element.kind) {
                (Purpose::Envelope, _) => {}
                (Purpose::Building, _) => building += 1,
                (Purpose::Part, _) if element.is_bought => {
                    let whole = row.whole.and_then(|whole| import.wholes.get(whole));
                    if whole.is_some_and(is_fitted) {
                        fitted += 1;
                    } else {
                        bought += 1;
                    }
                }
                (Purpose::Part, _) if row.is_flat() => surfaces += 1,
                (Purpose::Part, Kind::Beam { .. }) => beams += 1,
                (Purpose::Part, Kind::Panel { .. }) => panels += 1,
                (Purpose::Part, Kind::Body(_)) => bodies += 1,
            }
        }
        let came_in = [
            (beams, BEAMS),
            (panels, PANELS),
            (bodies, BODIES),
            (surfaces, SURFACES),
            (fitted, FITTED),
            (bought, BOUGHT),
            (building, BUILDING),
        ];
        let came_in = came_in.iter().filter(|(count, _)| *count > 0);
        let came_in: Vec<Message> = came_in.map(|(n, words)| words.counted(*n)).collect();
        let what = listed(&came_in, false);
        let program: String = import.program.trim().chars().take(40).collect();
        let (from, aus) = if program.is_empty() {
            ("the IFC file", "der IFC-Datei")
        } else {
            (program.as_str(), program.as_str())
        };
        let origin = import.location.origin;
        let (moved, moved_de) = if origin == DVec3::ZERO {
            Default::default()
        } else {
            let [x, y, z] = origin.to_array().map(|mm| digits(mm / 1e3, 3));
            (
                format!(
                    "; moved to the origin, by {x} m along X, {y} m along Y and {z} m in height"
                ),
                format!(
                    "; an den Nullpunkt gerückt, um {} m in X, {} m in Y und {} m in der Höhe",
                    with_comma(&x),
                    with_comma(&y),
                    with_comma(&z)
                ),
            )
        };
        if !came_in.is_empty() {
            outcome.notes.push(Message::new(
                format!("From {from}: {}{moved}.", what.en),
                format!("Aus {aus}: {}{moved_de}.", what.de),
            ));
        }
        if !hidden.is_empty() {
            let covers = COVERS.counted(hidden.len());
            outcome.notes.push(hidden_note(&covers));
        }
        let unsound = ids.iter().filter(|id| id.is_none()).count();
        let gaps = import.gaps;
        let lacking = [
            (gaps.left_out + unsound, SHAPELESS),
            (gaps.lacking, UNCUT),
            (gaps.other_volume, OTHER_VOLUME),
            (gaps.open, OPEN),
        ];
        let lacking = lacking.iter().filter(|(count, _)| *count > 0);
        let lacking: Vec<Message> = lacking.map(|(n, words)| words.counted(*n)).collect();
        let is_more = gaps.is_more || refused > 0;
        outcome.notes.extend(what_lacks(&lacking, is_more));

        let details = &mut outcome.details;
        details.extend(whereabouts(&import.location, &self.name));
        if building > 0 {
            let name = self.building();
            let (choose, choose_de) = if doc.assemblies.iter().any(|made| made.name == name) {
                (
                    format!(" They make the assembly “{name}”: choose it to hide them all."),
                    format!(" Sie bilden die Baugruppe „{name}“: Wähle sie, um alle auszublenden."),
                )
            } else {
                Default::default()
            };
            details.push(Message::new(
                format!(
                    "Walls, slabs, roofs, stairs and windows without timber of their own are in no list ({building}).{choose}"
                ),
                format!(
                    "Wände, Decken, Dächer, Treppen und Fenster ohne eigene Hölzer stehen in keiner Liste ({building}).{choose_de}"
                ),
            ));
        }
        if bodies > 0 {
            details.push(Message::new(
                format!(
                    "{bodies} {}. Bodies keep their shape as it is.",
                    plural(
                        bodies,
                        "part is no plain beam and no plain panel",
                        "parts are no plain beams or panels"
                    )
                ),
                format!(
                    "{bodies} {}. Körper behalten ihre Form, wie sie ist.",
                    plural(
                        bodies,
                        "Teil ist kein einfacher Balken und keine einfache Platte",
                        "Teile sind keine einfachen Balken oder Platten"
                    )
                ),
            ));
        }
        if unsound > 0 {
            details.push(Message::new(
                format!(
                    "{unsound} {} impossible sizes and {} left out.",
                    plural(unsound, "element has", "elements have"),
                    plural(unsound, "was", "were")
                ),
                format!(
                    "{unsound} {} unmögliche Maße und {} weggelassen.",
                    plural(unsound, "Holz hat", "Hölzer haben"),
                    plural(unsound, "wurde", "wurden")
                ),
            ));
        }
        if left > 0 {
            details.push(Message::new(
                format!("A drawing holds only so many assemblies: {left} are missing, their parts are there."),
                format!("Eine Zeichnung fasst nur eine bestimmte Zahl Baugruppen: {left} fehlen, ihre Teile sind da."),
            ));
        }
        details.extend(import.notes.iter().cloned());
        if refused > 0 {
            details.push(Message::new(
                format!(
                    "{refused} {} of the file could not be made into {} and {} left out.",
                    plural(refused, "cut or hole", "cuts and holes"),
                    plural(refused, "a joint", "joints"),
                    plural(refused, "was", "were")
                ),
                format!(
                    "{refused} {} aus der Datei nicht als Verbindung gesetzt werden und {} weggelassen.",
                    plural(refused, "Schnitt oder Loch konnte", "Schnitte und Löcher konnten"),
                    plural(refused, "wurde", "wurden")
                ),
            ));
        }
        outcome.value = json!({
            "schema": import.schema,
            "source": program,
            "beams": beams,
            "panels": panels,
            "bodies": bodies,
            "surfaces": surfaces,
            "bought": fitted + bought,
            "building": building,
            "assemblies": assemblies,
            "hidden": hidden.len(),
            "origin": import.location.origin.to_array(),
        });
    }
}

fn storey_name(import: &Import, place: usize, language: Language) -> String {
    let name = import.storeys.get(place).map(|storey| storey.name.trim());
    match name.filter(|name| !name.is_empty()) {
        Some(name) => name.to_owned(),
        None if language == Language::German => format!("Geschoss {}", place + 1),
        None => format!("Storey {}", place + 1),
    }
}

/// A number with at most so many digits behind the point, and none that say nothing.
fn digits(value: f64, most: usize) -> String {
    let text = format!("{value:.most$}");
    let text = if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.')
    } else {
        &text
    };
    if text == "-0" { "0" } else { text }.to_owned()
}

fn with_comma(number: &str) -> String {
    number.replace('.', ",")
}

/// Which point of the file is the origin now, where that is on the map, and where north is.
fn whereabouts(location: &Location, file: &str) -> Vec<Message> {
    let mut told = Vec::new();
    if location.origin != DVec3::ZERO {
        let point = location.origin.to_array().map(|number| digits(number, 6));
        let point = point.join(";");
        told.push(Message::new(
            format!(
                "The point {point} (mm) of {file} is the origin of the drawing. Another file of the same house comes in where it belongs."
            ),
            format!(
                "Der Punkt {point} (mm) von {file} ist der Nullpunkt der Zeichnung. Eine andere Datei desselben Hauses kommt von selbst an die richtige Stelle."
            ),
        ));
    }
    if let Some(map) = &location.map {
        let [east, north, height] = [map.east, map.north, map.height].map(|mm| digits(mm / 1e3, 3));
        let system = map.system.trim();
        let system = if system.is_empty() { "?" } else { system };
        told.push(Message::new(
            format!(
                "On the map ({system}) the origin lies at east {east} m, north {north} m, height {height} m."
            ),
            format!(
                "Auf der Karte ({system}) liegt der Nullpunkt bei Ost {} m, Nord {} m, Höhe {} m.",
                with_comma(&east),
                with_comma(&north),
                with_comma(&height)
            ),
        ));
    }
    if let Some(angle) = location.north {
        let degrees = digits(angle.abs().to_degrees(), 2);
        let is_clockwise = angle > 0.0;
        told.push(Message::new(
            format!(
                "North is {degrees}° {} of the Y axis, seen from above.",
                if is_clockwise { "right" } else { "left" }
            ),
            format!(
                "Norden liegt {}° {} der Y-Achse, von oben gesehen.",
                with_comma(&degrees),
                if is_clockwise { "rechts" } else { "links" }
            ),
        ));
    }
    told
}

/// The word for the elements of a class that belong to the building.
fn class_words(kind: ImportedKind) -> (&'static str, &'static str) {
    use ImportedKind as K;
    match kind {
        K::Beam | K::Member => ("Bars", "Stäbe"),
        K::Column => ("Columns", "Stützen"),
        K::Plate => ("Plates", "Platten"),
        K::Slab => ("Slabs", "Decken"),
        K::Wall => ("Walls", "Wände"),
        K::Covering => ("Coverings", "Bekleidungen"),
        K::BuildingPart => ("Layers", "Schichten"),
        K::Roof => ("Roofs", "Dächer"),
        K::Stair => ("Stairs", "Treppen"),
        K::Ramp => ("Ramps", "Rampen"),
        K::Railing => ("Railings", "Geländer"),
        K::Footing | K::Pile => ("Foundations", "Fundamente"),
        K::Chimney => ("Chimneys", "Schornsteine"),
        K::Shading => ("Shading", "Sonnenschutz"),
        K::CurtainWall => ("Window fronts", "Fassaden"),
        K::Door => ("Doors", "Türen"),
        K::Window => ("Windows", "Fenster"),
        K::Proxy | K::Assembly => ("Other parts", "Sonstige Teile"),
    }
}

/// The layers of a wall with their thickness in mm.
fn build_up(layers: &[Layer], german: bool) -> String {
    let layer = |layer: &Layer| {
        let thick = digits(layer.thickness, 1);
        let thick = if german { with_comma(&thick) } else { thick };
        format!("{} {thick}", layer.material)
            .trim_start()
            .to_owned()
    };
    layers.iter().map(layer).collect::<Vec<_>>().join(" | ")
}

/// Lends the geometry kernel to the reader: what the cuts leave of the blank, or the cut that fails.
fn carved(geometry: &dyn Geometry, blank: &Shape, cuts: &[Cut]) -> Result<Carved, Option<usize>> {
    let part = Part {
        element: ElementId(0),
        // Only the blank and the cuts count.
        kind: Kind::Beam {
            section: Section::Round { diameter: 1.0 },
            length: 1.0,
        },
        blank: blank.clone(),
        extension: (0.0, 0.0),
        cuts: cuts
            .iter()
            .map(|cut| PartCut::new(JointId(0), cut.clone()))
            .collect(),
        issues: Vec::new(),
    };
    let done = geometry.evaluate(&part).map_err(|error| error.cut)?;
    if !done.is_solid() {
        return Err(None);
    }
    Ok(Carved {
        mesh: done.mesh,
        volume: done.volume,
    })
}

/// The straight cuts, notches and round holes of an element that has just been added with this frame. That
/// of the row is another one where the thickness of a panel runs along another axis.
fn joints_of(id: ElementId, mine: &Frame, row: &ImportedElement) -> Vec<JointParams> {
    let frame = &row.frame;
    let turned = |plane: &Plane| {
        if mine == frame {
            return *plane;
        }
        let point = mine.point_to_local(frame.point_to_world(plane.origin()));
        let normal = mine.vector_to_local(frame.vector_to_world(plane.normal()));
        // Turned, it is as sound as before.
        Plane::new(point, normal).unwrap_or(*plane)
    };
    let cut = |plane: &Plane| {
        let plane = turned(plane);
        JointParams::PlaneCut(PlaneCut {
            element: id,
            point: plane.origin(),
            normal: plane.normal(),
            keep: plane.origin() - plane.normal(),
        })
    };
    let hole = |drill: &Drill| {
        JointParams::Drilling(Drilling {
            elements: vec![id],
            origin: frame.point_to_world(drill.origin),
            direction: frame.vector_to_world(drill.direction),
            diameter: drill.diameter,
            depth: drill.depth,
            anchor: None,
        })
    };
    let notch = |planes: &Vec<Plane>| {
        JointParams::Recess(Recess {
            element: id,
            sides: planes
                .iter()
                .map(|p| RecessSide::from(&turned(p)))
                .collect(),
            counted: None,
        })
    };
    let cuts = row.cuts.iter().map(cut);
    let cuts = cuts.chain(row.notches.iter().map(notch));
    cuts.chain(row.drills.iter().map(hole)).collect()
}

/// The element of an IFC row that has a shape of its own.
fn body_of(row: &ImportedElement, shape: &Brep) -> Result<Element, ModelError> {
    let section = match row.section {
        IfcSection::Rect { width, height } => Section::Rect { width, height },
        IfcSection::Round { diameter } => Section::Round { diameter },
        IfcSection::Outline(_) => return Err(ModelError::Invalid("a body has no free section")),
    };
    let source = match row.source.as_str() {
        "" => "IFC",
        source => source,
    };
    let body = Body {
        section,
        length: row.length,
        brep: SharedBrep::new(shape.clone())?,
        source: source.to_owned(),
        profile: None,
    };
    Element::body(row.frame, body)
}

/// The element of an IFC row, without its cuts and holes, with its names and properties.
fn element_of(
    row: &ImportedElement,
    import: &Import,
    language: Language,
) -> Result<Element, ModelError> {
    let mut element = shaped(row)?;
    if row.purpose != Purpose::Part
        || row.is_flat()
        || row.role.is_some_and(|role| role != IfcRole::Made)
    {
        element.role = Role::Auxiliary;
    }
    element.is_bought = row.role == Some(IfcRole::Bought);
    let german = language == Language::German;
    let is_ours = row.element_id.is_some();
    let a = &mut element.attributes;
    a.name.clone_from(&row.name);
    a.group.clone_from(&row.group);
    a.subgroup.clone_from(&row.subgroup);
    a.material.clone_from(&row.material);
    a.comment.clone_from(&row.comment);
    let storey = row
        .storey
        .map(|storey| storey_name(import, storey, language));
    // What FratoCAD writes when nothing was said about storeys.
    let storey = storey.filter(|storey| !(is_ours && storey == ONLY_STOREY));
    a.storey = storey.clone().unwrap_or_default();
    let mut user = BTreeMap::new();
    if !is_ours {
        // The storey, and in it the wall or the class: so parts are found and chosen together.
        if let Some(storey) = storey.filter(|_| a.group.is_empty()) {
            a.group = storey;
        }
        if a.subgroup.is_empty() {
            let whole = row.whole.and_then(|whole| import.wholes.get(whole));
            let (en, de) = class_words(row.kind);
            a.subgroup = match (whole, row.purpose) {
                (Some(whole), Purpose::Part | Purpose::Envelope) => whole.name.clone(),
                (_, Purpose::Building) => (if german { de } else { en }).to_owned(),
                _ => String::new(),
            };
        }
        let kind = row.type_name.trim();
        if a.name.trim().is_empty() {
            kind.clone_into(&mut a.name);
        }
        let mut put = |en: &str, de: &str, value: String| {
            if !value.is_empty() {
                user.insert((if german { de } else { en }).to_owned(), value);
            }
        };
        put("Type", "Typ", kind.to_owned());
        put("Build-up", "Aufbau", build_up(&row.layers, german));
        put("Tag", "Kennzeichen", row.part_number.trim().to_owned());
    }
    user.extend(row.attributes.iter().map(|attribute| {
        let value = match &attribute.value {
            AttributeValue::Text(text) => text.clone(),
            AttributeValue::Integer(number) => number.to_string(),
            AttributeValue::Real(number) => number.to_string(),
            AttributeValue::Bool(flag) => flag.to_string(),
        };
        (attribute.name.clone(), value)
    }));
    a.user = user;
    Ok(element)
}

fn shaped(row: &ImportedElement) -> Result<Element, ModelError> {
    let frame = &row.frame;
    let flat = !matches!(
        row.kind,
        ImportedKind::Beam
            | ImportedKind::Column
            | ImportedKind::Member
            | ImportedKind::Pile
            | ImportedKind::Proxy
    );
    Ok(match (&row.shape, &row.section) {
        (Some(shape), _) => body_of(row, shape)?,
        (None, IfcSection::Rect { width, height }) if flat => {
            let (length, width, height) = (row.length, *width, *height);
            // The thickness is the smallest of the three sizes.
            let (frame, outline, thickness) = if height <= width && height <= length {
                (*frame, (length, width), height)
            } else if width <= length {
                let turned = Frame::new(frame.origin(), frame.z(), frame.x())?;
                (turned, (height, length), width)
            } else {
                let turned = Frame::new(frame.origin(), frame.y(), frame.z())?;
                (turned, (width, height), length)
            };
            let outline = Region::rectangle(outline.0, outline.1)?;
            Element::panel(frame, outline, thickness)?
        }
        (None, IfcSection::Rect { width, height }) => {
            let (width, height) = (*width, *height);
            Element::beam(*frame, Section::Rect { width, height }, row.length)?
        }
        (None, IfcSection::Round { diameter }) => {
            let diameter = *diameter;
            Element::beam(*frame, Section::Round { diameter }, row.length)?
        }
        // The thickness of a sheet runs along X in a row and along Z here.
        (None, IfcSection::Outline(outline)) => {
            let turned = Frame::new(frame.origin(), frame.y(), frame.z())?;
            Element::panel(turned, outline.clone(), row.length)?
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use frato_geom::DVec2;

    /// Rows as other programs write them: a plate may be extruded along any of its sides.
    #[test]
    fn flat_boxes_and_outlines_become_panels_and_bars_beams() -> Result<(), ModelError> {
        let rect = |width, height| IfcSection::Rect { width, height };
        // A profile of 100 x 200 whose lowest corner is at (10, 20), with one corner cut off.
        let corners = [
            (10., 20.),
            (110., 20.),
            (110., 220.),
            (50., 220.),
            (10., 180.),
        ];
        let profile = Region::new(corners.map(|(x, y)| DVec2::new(x, y)).to_vec(), Vec::new())?;
        // (kind, section, length, thickness of the panel or 0 for a beam)
        let cases = [
            (ImportedKind::Plate, rect(1250., 15.), 2500., 15.),
            (ImportedKind::Slab, rect(15., 1250.), 2500., 15.),
            (ImportedKind::Wall, rect(2500., 1250.), 15., 15.),
            (ImportedKind::Beam, rect(100., 200.), 3000., 0.),
            (ImportedKind::Beam, IfcSection::Outline(profile), 60., 60.),
        ];
        let frame = Frame::new(DVec3::new(1., 2., 3.), DVec3::Y, DVec3::Z)?;
        for (kind, section, length, thick) in cases {
            let what = format!("{kind:?} {section:?} {length}");
            let row = ImportedElement {
                step_id: 1,
                global_id: String::new(),
                element_id: None,
                kind,
                purpose: Purpose::Part,
                role: None,
                frame,
                section,
                length,
                shape: None,
                source: String::new(),
                name: String::new(),
                type_name: String::new(),
                group: String::new(),
                subgroup: String::new(),
                material: String::new(),
                colour: None,
                layers: Vec::new(),
                storey: None,
                whole: None,
                part_number: String::new(),
                comment: String::new(),
                attributes: Vec::new(),
                cuts: Vec::new(),
                drills: Vec::new(),
                notches: Vec::new(),
                is_lacking: false,
            };
            let element = shaped(&row)?;
            // Wherever its axes point, the element fills the box that the row describes.
            let (low, size) = match &element.kind {
                Kind::Beam { section, length } => {
                    assert_eq!(thick, 0.0, "{what}");
                    (
                        DVec3::ZERO,
                        DVec3::new(*length, section.width(), section.height()),
                    )
                }
                Kind::Panel { outline, thickness } => {
                    assert_eq!(*thickness, thick, "{what}");
                    let fold = |start: f64, pick: fn(DVec2, DVec2) -> DVec2| {
                        outline
                            .outer()
                            .iter()
                            .copied()
                            .fold(DVec2::splat(start), pick)
                    };
                    let (low, high) = (fold(f64::MAX, DVec2::min), fold(f64::MIN, DVec2::max));
                    (low.extend(0.0), (high - low).extend(*thickness))
                }
                Kind::Body(_) => unreachable!(),
            };
            let (from, to) = match row.section {
                IfcSection::Rect { width, height } => (DVec2::ZERO, DVec2::new(width, height)),
                _ => (DVec2::new(10., 20.), DVec2::new(110., 220.)),
            };
            for (mine, theirs) in [
                (low, DVec3::new(0.0, from.x, from.y)),
                (low + size, DVec3::new(length, to.x, to.y)),
            ] {
                let gap = element.frame.point_to_world(mine) - frame.point_to_world(theirs);
                assert!(gap.length() < 1e-9, "{what}: {gap}");
            }
        }
        Ok(())
    }
}
