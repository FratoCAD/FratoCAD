//! Reading BTLx: the parts of a file of another timber program, or of our own, as timbers and sheets with their cuts.
//!
//! Every processing becomes what it takes out of the wood: a plane, a notch between some planes, or a hole. What it was
//! for is not known, because a file has the parts one by one: a tenon and its mortise do not know of each other.

mod cuts;
mod defaults;
mod parts;
mod settle;
mod tree;

use std::collections::BTreeMap;

use frato_command::Message;
use frato_geom::{DVec3, Frame, Plane};
use frato_timber::{
    Drilling, Element, ElementId, JointParams, Kind, ModelError, PlaneCut, Recess, RecessSide,
};

use crate::export::MAX_PARTS;

/// The room between parts that lie beside each other because the file does not say where they are, in mm.
const APART: f64 = 100.0;
/// Most cuts, corners and words of all pieces together. A short file can say of a part with a thousand holes that there are
/// a hundred thousand of it, and each piece gets its own.
const MOST_COPIED: usize = 2_000_000;
/// So many letters weigh as much as one cut.
const LETTERS: usize = 100;

/// Why a file cannot be read.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum ReadError {
    #[error("it is no BTLx file. Files of the older BTL, plain text, are not read")]
    Other,
    #[error("its XML is broken ({0})")]
    Broken(String),
    #[error("it has more parts or larger parts than this program takes")]
    TooLarge,
}

impl ReadError {
    /// The same in German.
    pub fn german(&self) -> String {
        match self {
            Self::Other => {
                "Es ist keine BTLx-Datei. Dateien im älteren BTL, reinem Text, werden nicht gelesen"
                    .to_owned()
            }
            Self::Broken(why) => format!("Ihr XML ist beschädigt ({why})"),
            Self::TooLarge => {
                "Sie hat mehr oder größere Teile, als dieses Programm aufnimmt".to_owned()
            }
        }
    }
}

/// Wood that a processing takes away, in the frame of the element.
#[derive(Debug, Clone, PartialEq)]
pub enum Gone {
    /// All on the side that the plane's normal points to.
    Behind(Plane),
    /// What lies in front of all of these planes at once.
    Between(Vec<Plane>),
    /// A round hole from a point on; without a depth it goes through.
    Bore {
        origin: DVec3,
        direction: DVec3,
        diameter: f64,
        depth: Option<f64>,
    },
}

/// What of a part is not in the drawing.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Unread {
    /// Processings that are not understood, by their names in the format.
    pub kinds: BTreeMap<String, usize>,
    /// Processings of which something is missing, such as rounded corners.
    pub partly: usize,
    /// Processings that take away no wood.
    pub idle: usize,
    /// Marks and texts on the wood.
    pub marks: usize,
    /// Outlines and holes of sheets that are simpler here.
    pub outlines: usize,
}

/// A part of the file.
#[derive(Debug, Clone, PartialEq)]
pub struct ReadPart {
    pub kind: Kind,
    /// Its blank: along X, along Y and along Z of the element.
    pub size: DVec3,
    /// Where its pieces are.
    pub frames: Vec<Frame>,
    /// How many of its pieces the file gives no place.
    pub loose: usize,
    pub cuts: Vec<Gone>,
    pub name: String,
    pub storey: String,
    pub group: String,
    pub subgroup: String,
    pub material: String,
    pub comment: String,
    /// The number as it is in the file.
    pub number: String,
    /// Whether this program wrote it.
    pub is_ours: bool,
    /// Whether the number of our own file is a part number.
    pub is_numbered: bool,
    pub user: Vec<(String, String)>,
    pub unread: Unread,
    /// Leaning laps of a file of ours up to 0.6.0. They are read as they were meant; the file says something else.
    pub wrong_laps: usize,
}

impl ReadPart {
    /// How much each of its pieces has of its own: cuts, corners and words.
    fn weight(&self) -> usize {
        let corners = match &self.kind {
            Kind::Panel { outline, .. } => {
                let holes = outline.holes().iter().map(Vec::len);
                outline.outer().len() + holes.sum::<usize>()
            }
            Kind::Beam { .. } | Kind::Body(_) => 0,
        };
        let words = [
            &self.name,
            &self.storey,
            &self.group,
            &self.subgroup,
            &self.material,
            &self.comment,
        ];
        let user = self.user.iter().flat_map(|(name, value)| [name, value]);
        let letters: usize = words.into_iter().chain(user).map(String::len).sum();
        1 + self.cuts.len() + corners + self.user.len() + letters / LETTERS
    }

    /// The piece with this frame, without its cuts and its names.
    pub fn element(&self, frame: Frame) -> Result<Element, ModelError> {
        element(&self.kind, frame)
    }

    /// The joints that cut the piece with this frame.
    pub fn joints(&self, element: ElementId, frame: &Frame) -> Vec<JointParams> {
        let joint = |cut: &Gone| match cut {
            Gone::Behind(plane) => JointParams::PlaneCut(PlaneCut {
                element,
                point: plane.origin(),
                normal: plane.normal(),
                keep: plane.origin() - plane.normal(),
            }),
            Gone::Between(planes) => recess(element, planes),
            Gone::Bore {
                origin,
                direction,
                diameter,
                depth,
            } => JointParams::Drilling(Drilling {
                elements: vec![element],
                origin: frame.point_to_world(*origin),
                direction: frame.vector_to_world(*direction),
                diameter: *diameter,
                depth: *depth,
                anchor: None,
            }),
        };
        // A bore takes its anchor when the joint is added. Its file coordinates refer
        // to the blank: a later end cut would carry the mouth along to the new end.
        let is_bore = |cut: &&Gone| matches!(cut, Gone::Bore { .. });
        let cuts = self.cuts.iter().filter(|cut| !is_bore(cut));
        cuts.chain(self.cuts.iter().filter(is_bore))
            .map(joint)
            .collect()
    }
}

fn element(kind: &Kind, frame: Frame) -> Result<Element, ModelError> {
    match kind {
        Kind::Beam { section, length } => Element::beam(frame, *section, *length),
        Kind::Panel { outline, thickness } => Element::panel(frame, outline.clone(), *thickness),
        Kind::Body(_) => Err(ModelError::Invalid("a BTLx file has no bodies")),
    }
}

fn recess(element: ElementId, planes: &[Plane]) -> JointParams {
    JointParams::Recess(Recess {
        element,
        sides: planes.iter().map(RecessSide::from).collect(),
        counted: None,
    })
}

/// The content of a file.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct BtlxImport {
    /// The program that wrote it.
    pub program: String,
    /// Another program has changed it since.
    pub is_edited: bool,
    /// The file claims a length unit other than millimetres, which BTLx does not support.
    pub foreign_length_unit: bool,
    pub parts: Vec<ReadPart>,
    /// Pieces that lie beside each other because the file does not say where they are.
    pub loose: usize,
    /// Parts without a size.
    pub impossible: usize,
    /// Parts whose Count is not a nonnegative whole number.
    pub unread_parts: usize,
}

impl BtlxImport {
    /// What the user has to know about the file itself: that nobody may saw from it.
    pub fn warning(&self) -> Option<Message> {
        let wrong = self.parts.iter().filter(|part| part.wrong_laps > 0);
        let count: usize = wrong.map(|part| part.frames.len()).sum();
        if count == 0 {
            return None;
        }
        let (timbers, hoelzer) = if count == 1 {
            ("timber is", "Holz steht")
        } else {
            ("timbers are", "Hölzer stehen")
        };
        // Then a slanting lap can be of either program.
        let (here, hier) = if self.is_edited {
            (
                "Another program has changed the file since: check these timbers in this drawing.",
                "Ein anderes Programm hat die Datei seitdem geändert: diese Hölzer in der Zeichnung prüfen.",
            )
        } else {
            (
                "In this drawing they are right.",
                "In dieser Zeichnung stimmen sie.",
            )
        };
        let warning = Message::new(
            format!(
                "Do not saw from this file: {count} {timbers} wrong in it, at slanting tenons or notches. FratoCAD up to \
                 version 0.6.0 wrote them so. {here} Write the BTLx file anew before anybody saws."
            ),
            format!(
                "Nicht nach dieser Datei sägen: {count} {hoelzer} falsch darin, an schrägen Zapfen oder Ausklinkungen. FratoCAD bis \
                 Version 0.6.0 hat sie so geschrieben. {hier} Die BTLx-Datei neu schreiben, bevor jemand sägt."
            ),
        );
        Some(warning.warning())
    }
}

fn count(tag: &tree::Tag) -> Result<usize, std::num::ParseIntError> {
    tag.attribute("Count").map_or(Ok(1), str::parse)
}

/// Reads the parts of a BTLx file. They stand where it says; those without a place lie beside each other.
pub fn read_btlx(bytes: &[u8]) -> Result<BtlxImport, ReadError> {
    let mut import = BtlxImport::default();
    let (mut pieces, mut copied) = (0_usize, 0_usize);
    // A mortise has the same number of strokes as its tenon even when play makes its radius larger.
    // Our writer names the joint on both, in either order. Other files need no second pass.
    let mut tenons = BTreeMap::new();
    if std::str::from_utf8(bytes)
        .is_ok_and(|xml| xml.contains("ShapeRadius") && xml.contains("FratoCAD.Joint"))
    {
        tree::parts(bytes, |tag, _| {
            if !count(tag).is_ok_and(|count| count > 0) {
                return Ok(());
            }
            for tenon in tag.all("Processings", "Tenon") {
                let value = |name| defaults::value(tenon, name, None);
                if value("Shape") == "radius"
                    && let Some(r) = tree::finite(value("ShapeRadius")).filter(|r| *r > 0.0)
                {
                    for id in parts::joint_ids(tenon) {
                        if tenons.len() >= MOST_COPIED {
                            return Err(ReadError::TooLarge);
                        }
                        tenons.insert(id.to_owned(), r);
                    }
                }
            }
            Ok(())
        })?;
    }
    let info = tree::parts(bytes, |tag, info| {
        let count = match count(tag) {
            Ok(0) => return Ok(()),
            Ok(count) => count,
            Err(error) if *error.kind() == std::num::IntErrorKind::PosOverflow => {
                return Err(ReadError::TooLarge);
            }
            Err(_) => {
                import.unread_parts += 1;
                return Ok(());
            }
        };
        let Some(part) = parts::part(tag, count, &tenons, info) else {
            import.impossible += 1;
            return Ok(());
        };
        let own = part.frames.len().saturating_add(part.loose);
        pieces = pieces.saturating_add(own);
        copied = copied.saturating_add(own.saturating_mul(part.weight()));
        if pieces > MAX_PARTS || copied > MOST_COPIED {
            return Err(ReadError::TooLarge);
        }
        // An impossible blank must not set the place of the next timber.
        if part.element(Frame::WORLD).is_err() {
            import.impossible += own;
            return Ok(());
        }
        import.parts.push(part);
        Ok(())
    })?;
    import.program = info.program;
    import.is_edited = info.is_edited;
    import.foreign_length_unit = info.foreign_length_unit;
    // Away from the building, which mostly stands on the other side of the origin.
    let mut y = 0.0;
    for part in &mut import.parts {
        let placed = part.frames.len();
        for _ in 0..part.loose {
            y -= part.size.y + APART;
            if let Ok(frame) = Frame::new(DVec3::Y * y, DVec3::X, DVec3::Y) {
                part.frames.push(frame);
            }
        }
        let set_down = part.frames.len() - placed;
        import.impossible += part.loose - set_down;
        part.loose = set_down;
        import.loose += set_down;
    }
    Ok(import)
}
