use std::collections::{BTreeMap, BTreeSet, HashMap};

use frato_command::Message;
use frato_geom::{DVec2, DVec3, Frame, Region};
use frato_timber::{Element, ElementId, JointId, Kind, Model, Part, Role, Section};

use crate::cuts::{missing, processings};
use crate::error::{BtlxError, Result};
use crate::guid::guid;
use crate::left::Left;
use crate::nails::{self, NailRow};
use crate::processing::Processing;
use crate::side::Dims;
use crate::xml::{Node, fine, num};

/// What the export tells about itself, in both languages: one note for each kind of thing that is
/// left out or changed, with its count and the parts.
pub type Note = Message;

/// The name of this program in a file. The reader knows its own files by it.
pub(crate) const PROGRAM: &str = "FratoCAD";
/// The schema version written: 2.1.0, see `docs/specs/btlx.md`.
pub const BTLX_VERSION: &str = "2.1.0";

/// The most parts one file takes.
pub const MAX_PARTS: usize = 200_000;

/// What the head of the file and the project element say.
#[derive(Debug, Clone, PartialEq)]
pub struct BtlxProject {
    /// Identifies the document; with the element id it fixes every GUID, so that a second export
    /// carries the same ones.
    pub document_id: String,
    pub name: String,
    pub number: String,
    pub customer: String,
    pub architect: String,
    pub editor: String,
    pub comment: String,
    pub program_name: String,
    pub program_version: String,
    /// `de` or `en`.
    pub language: String,
    /// ISO 8601, `2026-12-22T10:00:00`. Supplied by the caller so that the same input gives the
    /// same file; anything else is left out of the head.
    pub timestamp: String,
}

impl Default for BtlxProject {
    fn default() -> Self {
        Self {
            document_id: String::new(),
            name: PROGRAM.into(),
            number: String::new(),
            customer: String::new(),
            architect: String::new(),
            editor: String::new(),
            comment: String::new(),
            program_name: PROGRAM.into(),
            program_version: String::new(),
            language: "en".into(),
            timestamp: String::new(),
        }
    }
}

/// A part that is the same workpiece as another one.
#[derive(Debug, Clone, PartialEq)]
pub struct Equal {
    /// The one that all its equals name; it need not be named for itself.
    pub to: ElementId,
    /// The frame of the part, given in the frame of that one: it may lie on another side or the
    /// other way round.
    pub frame: Frame,
    /// For each cut of that one the place of the same cut in this part.
    pub cuts: Vec<usize>,
}

/// What the lists say about the parts, so that the file says the same.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Positions {
    /// The part numbers.
    pub numbers: BTreeMap<ElementId, u32>,
    /// A part that is not in here has no equal before it.
    pub equal: BTreeMap<ElementId, Equal>,
    /// How panels are fastened. Equal ones with other rows become two parts in the file.
    pub nails: BTreeMap<ElementId, Vec<NailRow>>,
}

/// Writes the parts as a BTLx 2.1 file: each timber with its processings, as a part that another
/// timber CAD program can take over as a beam. `parts` come from `Model::part`; their joints are
/// looked up in `model`. Equal parts, as `positions` has them, with the same number and attributes
/// become one part with a count and one transformation for each. The part number is
/// `SingleMemberNumber`. If no part has one, it is the id of the element, which is unique; if only
/// some have one, the others get none. Auxiliary elements are left out without a note.
///
/// What cannot be written exactly is left out and named in the notes; a processing is never
/// written in a shape that differs from the model's.
pub fn export_btlx(
    project: &BtlxProject,
    model: &Model,
    parts: &[Part],
    positions: &Positions,
) -> Result<(Vec<u8>, Vec<Note>)> {
    let written = project.write_members(model, parts, positions)?;
    Ok((written.bytes, written.notes))
}

/// Occurrences refer to the Part and Transformation in the bytes, both from zero.
#[derive(Default)]
pub struct Written {
    pub bytes: Vec<u8>,
    pub notes: Vec<Note>,
    pub details: Vec<Note>,
    pub counts: Vec<usize>,
    pub placed: Vec<(ElementId, usize, usize)>,
    pub skipped: Vec<ElementId>,
}

impl BtlxProject {
    /// Only these shapes can pass the material gate, even with all materials enabled.
    pub fn supports(element: &Element, part: &Part) -> bool {
        element.profile().is_none() && !matches!(part.kind, Kind::Body(_))
    }

    /// Like [`export_btlx`], with the membership of the final groups.
    pub fn write_members(
        &self,
        model: &Model,
        parts: &[Part],
        positions: &Positions,
    ) -> Result<Written> {
        write(self, model, parts, positions)
    }
}

fn write(
    project: &BtlxProject,
    model: &Model,
    parts: &[Part],
    positions: &Positions,
) -> Result<Written> {
    if parts.len() > MAX_PARTS {
        return Err(BtlxError::Limit(MAX_PARTS));
    }
    let mut written = Written::default();
    let mut left = Left::default();
    let mut seen = BTreeSet::new();
    let mut groups: Vec<Group> = Vec::new();
    let mut index: HashMap<(ElementId, Option<u32>, String), usize> = HashMap::new();
    let has_numbers = parts
        .iter()
        .any(|part| positions.numbers.contains_key(&part.element));
    for part in parts {
        if !seen.insert(part.element) {
            return Err(BtlxError::Duplicate(part.element));
        }
        let element = model
            .element(part.element)
            .ok_or(BtlxError::UnknownElement(part.element))?;
        if element.role == Role::Auxiliary {
            written.skipped.push(part.element);
            continue;
        }
        let name = model.called(part.element);
        if element.profile().is_some() {
            written.skipped.push(part.element);
            left.add(
                Message::new("Steel beam", "Stahlträger"),
                missing(&Message::new(
                    "This file is for timber machines.",
                    "Diese Datei ist für Holzmaschinen.",
                )),
                &name,
            );
            continue;
        }
        if !BtlxProject::supports(element, part) {
            written.skipped.push(part.element);
            left.add(
                Message::new(
                    "Body of another program",
                    "Körper aus einem anderen Programm",
                ),
                missing(&Message::new(
                    "Its processings are not known.",
                    "Seine Bearbeitungen sind nicht bekannt.",
                )),
                &name,
            );
            continue;
        }
        let mut built = build_part(model, element, part, &name, &mut left)?;
        let same = positions.equal.get(&part.element);
        let member = Member {
            id: part.element,
            frame: element.frame,
            place: same.map_or(Frame::WORLD, |same| same.frame),
            joints: match same {
                Some(same) => same
                    .cuts
                    .iter()
                    .map(|&i| part.cuts.get(i).map(|cut| (i, cut.joint)))
                    .collect::<Option<_>>()
                    .ok_or(BtlxError::BadValue {
                        id: part.element,
                        what: "cut index",
                    })?,
                None => part.cuts.iter().map(|cut| cut.joint).enumerate().collect(),
            },
        };
        if let Some(rows) = positions.nails.get(&part.element) {
            built.nails = nails::processings(rows, &built.dims, &name, &mut left);
            built.key.push_str(&nails::key(rows, &member.place));
        }
        let number = match positions.numbers.get(&part.element) {
            Some(number) => Some(*number),
            None if has_numbers => None,
            None => u32::try_from(part.element.0).ok(),
        };
        let listed = number.filter(|_| has_numbers);
        let key = (
            same.map_or(part.element, |same| same.to),
            listed,
            built.key.clone(),
        );
        match index.get(&key) {
            Some(&at) => {
                if let Some(group) = groups.get_mut(at) {
                    group.others.push(member);
                }
            }
            None => {
                index.insert(key, groups.len());
                groups.push(Group {
                    number,
                    built,
                    first: member,
                    others: Vec::new(),
                });
            }
        }
    }

    let mut parts_node = Node::new("Parts");
    for group in &groups {
        let node = group.node(&project.document_id, &mut written);
        parts_node.push(node.map_err(|_| BtlxError::BadValue {
            id: group.first.id,
            what: "place",
        })?);
    }
    let mut project_node = Node::new("Project").attr("Name", non_empty(&project.name, PROGRAM));
    project_node = project_node.attr("GUID", guid(&project.document_id, "project", 0, 0));
    for (key, value) in [
        ("Number", &project.number),
        ("Customer", &project.customer),
        ("Architect", &project.architect),
        ("Editor", &project.editor),
        ("Comment", &project.comment),
    ] {
        if !value.is_empty() {
            project_node = project_node.attr(key, value.as_str());
        }
    }
    if !groups.is_empty() {
        project_node.push(parts_node);
    }

    let mut program = Node::new("InitialExportProgram")
        .attr("ProgramName", non_empty(&project.program_name, PROGRAM));
    if !project.program_version.is_empty() {
        program = program.attr("ProgramVersion", project.program_version.as_str());
    }
    if let Some((date, time)) = split_timestamp(&project.timestamp) {
        program = program.attr("Date", date).attr("Time", time);
    }
    let language = if project.language == "de" { "de" } else { "en" };
    let root = Node::new("BTLx")
        .attr("xmlns", "https://www.design2machine.com")
        .attr("xmlns:xsi", "http://www.w3.org/2001/XMLSchema-instance")
        .attr(
            "xsi:schemaLocation",
            "https://www.design2machine.com https://www.design2machine.com/btlx/BTLx_2_1_0.xsd",
        )
        .attr("Version", BTLX_VERSION)
        .attr("Language", language)
        .kid(Node::new("FileHistory").kid(program))
        .kid(project_node);
    let mut text = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    root.render(&mut text, 0);
    written.bytes = text.into_bytes();
    (written.notes, written.details) = left.into_notes();
    Ok(written)
}

fn non_empty<'a>(value: &'a str, otherwise: &'a str) -> &'a str {
    if value.trim().is_empty() {
        otherwise
    } else {
        value
    }
}

/// `2026-12-22T10:00:00` into the date and the time, if it has that shape.
fn split_timestamp(text: &str) -> Option<(String, String)> {
    let (date, time) = text.split_once('T')?;
    let digits = |s: &str, pattern: &str| {
        s.len() == pattern.len()
            && s.chars()
                .zip(pattern.chars())
                .all(|(c, p)| if p == '0' { c.is_ascii_digit() } else { c == p })
    };
    let time = time.get(..8)?;
    (digits(date, "0000-00-00") && digits(time, "00:00:00"))
        .then(|| (date.to_owned(), time.to_owned()))
}

/// The name of the part for whoever reads the file.
fn designation(id: ElementId, element: &Element) -> String {
    match element.attributes.name.trim() {
        "" => id.code(),
        name => name.to_owned(),
    }
}

struct Member {
    id: ElementId,
    /// The frame of the element.
    frame: Frame,
    /// The same frame as the first of its equals sees it.
    place: Frame,
    /// Local cut index and joint in the order of the common reference part.
    joints: Vec<(usize, JointId)>,
}

struct Group {
    number: Option<u32>,
    built: Built,
    /// The one whose processings are written.
    first: Member,
    others: Vec<Member>,
}

impl Group {
    fn node(&self, document: &str, written: &mut Written) -> frato_geom::Result<Node> {
        let built = &self.built;
        let members = || std::iter::once(&self.first).chain(&self.others);
        let count = members().count();
        let mut part = Node::new("Part").attr("Count", count.to_string());
        for (key, value) in built.attrs.iter().map(|(k, v)| (*k, v)) {
            part = part.attr(key, value.as_str());
        }
        if let Some(number) = self.number {
            part = part.attr("SingleMemberNumber", number.to_string());
        }
        let mut transformations = Node::new("Transformations");
        for (share, member) in members().enumerate() {
            // Where the element of the first one would lie to be this one.
            let frame = if member.id == self.first.id {
                member.frame
            } else {
                let back = member.place.relative(&self.first.place)?;
                member.frame.compose(&back)?
            };
            let vector = |name: &'static str, v: DVec3, text: fn(f64) -> String| {
                Node::new(name)
                    .attr("X", text(v.x))
                    .attr("Y", text(v.y))
                    .attr("Z", text(v.z))
            };
            let frame = frame.compose(&built.dims.place)?;
            transformations.push(
                Node::new("Transformation")
                    .attr("GUID", guid(document, "part", member.id.0, 0))
                    .kid(
                        Node::new("Position")
                            .kid(vector("ReferencePoint", frame.origin(), num))
                            .kid(vector("XVector", frame.x(), fine))
                            .kid(vector("YVector", frame.y(), fine)),
                    ),
            );
            written
                .placed
                .push((member.id, written.counts.len(), share));
        }
        part.push(transformations);
        written.counts.push(count);
        if !built.outlines.is_empty() {
            part.push(Node::new("Outlines").kids(built.outlines.iter().cloned()));
        }
        let ids: Vec<String> = members().map(|m| m.id.code()).collect();
        let mut user = Node::new("UserAttributes");
        for (key, value) in &built.user {
            user.push(user_attribute(key, value));
        }
        user.push(user_attribute("FratoCAD.Elements", &ids.join(",")));
        part.push(user);
        part = part.kids(built.rest.iter().cloned());
        if !(built.processings.is_empty() && built.nails.is_empty()) {
            let mut node = Node::new("Processings");
            let mut numbers = 1u32..;
            // The first written piece need not be the reference piece.
            for ((processing, index), number) in built.processings.iter().zip(&mut numbers) {
                let cut = self.first.joints.iter().position(|(i, _)| i == index);
                let ids = members().filter_map(|m| m.joints.get(cut?));
                let joints = ids.map(|(_, id)| id.code()).collect::<Vec<_>>().join(",");
                node.push(processing.clone().into_node(number, Some(&joints)));
            }
            for (row, number) in built.nails.iter().zip(numbers) {
                node.push(row.clone().into_node(number, None));
            }
            part.push(node);
        }
        Ok(part)
    }
}

fn user_attribute(name: &str, value: &str) -> Node {
    Node::new("UserAttribute")
        .attr("Name", name)
        .attr("Value", value)
        .attr("Type", "string")
}

/// Everything about a part except its position and its count.
struct Built {
    /// What equal parts may still differ in: name, material and attributes.
    key: String,
    dims: Dims,
    attrs: Vec<(&'static str, String)>,
    outlines: Vec<Node>,
    user: Vec<(String, String)>,
    rest: Vec<Node>,
    processings: Vec<(Processing, usize)>,
    /// The rows of fasteners of a sheet.
    nails: Vec<Processing>,
}

fn build_part(
    model: &Model,
    element: &Element,
    part: &Part,
    name: &str,
    left: &mut Left,
) -> Result<Built> {
    let id = part.element;
    let bad = |what| BtlxError::BadValue { id, what };
    let (dims, outlines, grain) = match &part.kind {
        Kind::Beam { section, .. } => {
            let (width, height) = match *section {
                Section::Rect { width, height } => (width, height),
                Section::Round { diameter } => {
                    left.add(
                        Message::new("Round timber", "Rundholz"),
                        Message::new(
                            "BTLx has no round beams. It is written as the box around the section.",
                            "BTLx kennt keine runden Balken. Es steht als Kantholz um den runden Querschnitt in der Datei.",
                        ),
                        name,
                    );
                    (diameter, diameter)
                }
            };
            let (length, before) = (part.gross_length(), part.extension.0);
            let dims = Dims::bar(&element.frame, (width, height), length, before);
            (dims, Vec::new(), true)
        }
        Kind::Panel { outline, thickness } => {
            let (low, high) = outline.outer().iter().fold(
                (DVec2::splat(f64::MAX), DVec2::splat(f64::MIN)),
                |(l, h), p| (l.min(*p), h.max(*p)),
            );
            let dims = Dims::panel(low, high, *thickness);
            (dims, vec![outline_node(outline, low)], false)
        }
        Kind::Body(_) => return Err(bad("kind")),
    };
    let is_sized = |d: &Dims| {
        [d.length, d.hy, d.wz]
            .iter()
            .all(|v| v.is_finite() && *v > 0.0)
    };
    let dims = dims.filter(is_sized).ok_or(bad("size"))?;

    let mut attrs: Vec<(&'static str, String)> = vec![
        ("Length", num(dims.length)),
        ("Width", num(dims.wz)),
        ("Height", num(dims.hy)),
        ("Designation", designation(id, element)),
    ];
    let a = &element.attributes;
    for (key, value) in [
        ("Storey", &a.storey),
        ("Group", &a.group),
        ("Package", &a.subgroup),
        ("Material", &a.material),
        ("Comment", &a.comment),
    ] {
        if !value.trim().is_empty() {
            attrs.push((key, value.clone()));
        }
    }
    let mut user: Vec<(String, String)> =
        a.user.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
    let key = format!("{a:?}");
    match &part.kind {
        Kind::Beam { section, .. } => user.push((
            "FratoCAD.Section".into(),
            match *section {
                Section::Rect { width, height } => format!("{}x{}", num(width), num(height)),
                Section::Round { diameter } => format!("d{}", num(diameter)),
            },
        )),
        Kind::Panel { thickness, .. } => {
            user.push(("FratoCAD.Thickness".into(), num(*thickness)));
        }
        Kind::Body(_) => {}
    }

    let mut rest = Vec::new();
    if grain {
        rest.push(
            Node::new("GrainDirection")
                .attr("X", "1")
                .attr("Y", "0")
                .attr("Z", "0")
                .attr("Align", "no"),
        );
    }
    rest.push(
        Node::new("ReferenceSide")
            .attr("Side", "3")
            .attr("Align", "no"),
    );
    let processings = processings(model, part, &dims, name, left);
    Ok(Built {
        key,
        dims,
        attrs,
        outlines,
        user,
        rest,
        processings,
        nails: Vec::new(),
    })
}

/// The contour of a panel on reference side 3, whose X and Y are those of the element.
fn outline_node(region: &Region, low: DVec2) -> Node {
    let contour = |points: &[DVec2]| {
        let point = |p: DVec2| {
            let q = p - low;
            (num(q.x), num(q.y))
        };
        let mut corners = points.iter().copied().chain(points.first().copied());
        let mut node = Node::new("Contour");
        if let Some(start) = corners.next() {
            let (x, y) = point(start);
            node.push(
                Node::new("StartPoint")
                    .attr("X", x)
                    .attr("Y", y)
                    .attr("Z", "0"),
            );
        }
        for corner in corners {
            let (x, y) = point(corner);
            node.push(
                Node::new("Line").kid(
                    Node::new("EndPoint")
                        .attr("X", x)
                        .attr("Y", y)
                        .attr("Z", "0"),
                ),
            );
        }
        node
    };
    let mut outline = Node::new("Outline")
        .attr("ReferencePlaneID", "3")
        .kid(contour(region.outer()));
    if !region.holes().is_empty() {
        outline.push(
            Node::new("Apertures").kids(
                region
                    .holes()
                    .iter()
                    .map(|hole| Node::new("Aperture").kid(contour(hole))),
            ),
        );
    }
    outline
}
