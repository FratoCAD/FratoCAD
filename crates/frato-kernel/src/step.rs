use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;

use frato_geom::Frame;
use solidcore_ops::{Body, placed_bodies};
use solidcore_record::step::p21::{self, Exchange, Param};
use solidcore_record::step::product;
use solidcore_step::topology::read_solids_with;
use solidcore_step::units::unit_factor;
use solidcore_step::write::product::{ExportBody, ExportProduct, Header, products};

use crate::brep::{Projected, checked};
use crate::error::failed;
use crate::{KernelError, Result, Solid, worker};

/// A small file can place one part in another again and again; past this many it is refused.
const MOST_SOLIDS: usize = 20_000;

/// Where a solid sits, as SolidCore writes it: the images of the axes, then the movement.
pub(crate) type Matrix = [[f64; 4]; 4];

const IDENTITY: Matrix = [
    [1.0, 0.0, 0.0, 0.0],
    [0.0, 1.0, 0.0, 0.0],
    [0.0, 0.0, 1.0, 0.0],
    [0.0, 0.0, 0.0, 1.0],
];

/// What a STEP file says of itself.
#[derive(Debug, Clone, Copy, Default)]
pub struct StepHead<'a> {
    /// What all parts together are called.
    pub assembly: &'a str,
    pub file_name: &'a str,
    /// ISO 8601, `2026-12-22T10:00:00`.
    pub time: &'a str,
    /// The program that writes the file, with its version.
    pub program: &'a str,
}

/// One part of a STEP file.
#[derive(Clone, Copy)]
pub struct StepPart<'a> {
    pub name: &'a str,
    /// Its number in the lists; empty if it has none.
    pub number: &'a str,
    pub solid: &'a Solid,
    /// Where the solid stands.
    pub frame: &'a Frame,
    /// An earlier part that this one is said to be equal to, and the frame of this one in the frame of that.
    pub like: Option<(usize, Frame)>,
}

/// A product of the file: all parts of one name and number that share their solid.
struct Same {
    name: String,
    number: String,
    body: Arc<Body>,
    places: Vec<Matrix>,
}

/// The text of a STEP file (AP242) in millimetres: one assembly, in which every part is a product with its name and its
/// place. Parts of the same name and number are one product that is used several times, if they are clones of a solid or
/// `like` another one, turned: the solids are compared, and one that is not the same to the last digits keeps its own
/// shape. The identifier of a product is the number, or the name if there is none. Several products of one identifier
/// differ in their revision.
pub fn to_step(head: &StepHead<'_>, parts: &[StepPart<'_>]) -> Result<String> {
    let mut found: Vec<Same> = Vec::new();
    // For each solid of a name and number its product, and how the product is turned to be it.
    let mut known: HashMap<(*const Body, &str, &str), (usize, Frame)> = HashMap::new();
    for part in parts {
        let key = |part: &StepPart<'_>| Arc::as_ptr(&part.solid.body);
        let mine = (key(part), part.name, part.number);
        let mut is_mine = known.get(&mine).copied();
        if is_mine.is_none()
            && let Some((other, seen)) = part.like
            && let Some(other) = parts.get(other)
            && let Some((at, turn)) = known.get(&(key(other), part.name, part.number)).copied()
            && part
                .solid
                .is_same(other.solid, &seen.relative(&Frame::WORLD)?)?
        {
            is_mine = Some((at, seen.relative(&Frame::WORLD)?.compose(&turn)?));
        }
        if let Some((at, turn)) = is_mine
            && let Some(same) = found.get_mut(at)
        {
            known.insert(mine, (at, turn));
            same.places.push(matrix(&part.frame.compose(&turn)?));
            continue;
        }
        known.insert(mine, (found.len(), Frame::WORLD));
        found.push(Same {
            name: part.name.to_owned(),
            number: part.number.to_owned(),
            body: Arc::clone(&part.solid.body),
            places: vec![matrix(part.frame)],
        });
    }
    let assembly = head.assembly.to_owned();
    let header = Header {
        file_name: head.file_name.to_owned(),
        time_stamp: head.time.to_owned(),
        preprocessor_version: head.program.to_owned(),
        originating_system: head.program.to_owned(),
        ..Header::default()
    };
    worker::run(move || {
        let records: Result<Vec<_>> = found
            .iter()
            .map(|same| same.body.to_record().map_err(failed("reading the solid")))
            .collect();
        let records = records?;
        let mut taken = HashMap::new();
        let mut all = vec![ExportProduct {
            part_number: assembly.clone(),
            revision: String::new(),
            name: assembly.clone(),
            bodies: Vec::new(),
            children: Vec::new(),
        }];
        let mut children = Vec::new();
        for (same, (record, _)) in found.into_iter().zip(&records) {
            let at = all.len();
            children.extend(
                same.places
                    .into_iter()
                    .map(|place| (at, place, String::new())),
            );
            let (name, number) = (same.name.as_str(), same.number.as_str());
            let id = [number, name, "Part"]
                .into_iter()
                .find(|id| !id.trim().is_empty());
            let id = id.unwrap_or_default().to_owned();
            all.push(ExportProduct {
                revision: revision(&mut taken, &id),
                part_number: id,
                name: same.name.clone(),
                bodies: vec![ExportBody {
                    name: same.name,
                    record,
                    color: None,
                    faces: Vec::new(),
                    layer: String::new(),
                    material: None,
                }],
                children: Vec::new(),
            });
        }
        if let Some(root) = all.first_mut() {
            root.children = children;
            // The numbers of the parts come first, also where the drawing has the name of one.
            root.revision = revision(&mut taken, &assembly);
        }
        products(&all, 0, &header).map_err(|error| KernelError::Step(error.to_string()))
    })
}

/// Nothing for the first product of an identifier, then `2` and so on. Many readers take two products for the same if
/// neither the identifier nor the revision differs.
fn revision(taken: &mut HashMap<String, usize>, id: &str) -> String {
    let count = taken.entry(id.to_owned()).or_default();
    *count += 1;
    match *count {
        1 => String::new(),
        count => count.to_string(),
    }
}

fn matrix(frame: &Frame) -> Matrix {
    let row = |v: frato_geom::DVec3, last: f64| [v.x, v.y, v.z, last];
    [
        row(frame.x(), 0.0),
        row(frame.y(), 0.0),
        row(frame.z(), 0.0),
        row(frame.origin(), 1.0),
    ]
}

/// Every solid of a STEP file at its place in the world, with its name if it has one. A part used
/// several times comes back once for each use. A file is read whole or not at all.
pub fn from_step(text: &str) -> Result<Vec<(Option<String>, Solid)>> {
    let text = text.to_owned();
    worker::run(move || {
        let file = read_exchange(&text)?;
        let parts = parts(&file)?;
        let known = parts.keys().copied().collect();
        uses(&file, &known)?
            .into_iter()
            .map(|(id, matrix)| {
                let (name, body) = parts
                    .get(&id)
                    .ok_or_else(|| KernelError::Step(format!("the STEP file lacks solid #{id}")))?;
                let body = body.copy().map_err(failed("copying the solid"))?;
                body.transform(&matrix)
                    .map_err(failed("placing the imported solid"))?;
                let body = Arc::new(body);
                Ok((name.clone(), Solid { body }))
            })
            .collect()
    })
}

pub(crate) fn read_exchange(text: &str) -> Result<Exchange> {
    let file = p21::parse(text).map_err(|error| KernelError::Step(error.to_string()))?;
    // SolidCore defaults to millimetres and radians even when a stated factor is unusable.
    let units = file.entities.values().filter_map(|entity| {
        entity
            .record("GLOBAL_UNIT_ASSIGNED_CONTEXT")?
            .first()?
            .as_list()
    });
    for id in units.flatten().filter_map(Param::as_ref_id) {
        if let Some(unit) = file.get(id)
            && unit.has("CONVERSION_BASED_UNIT")
            && (unit.has("LENGTH_UNIT") || unit.has("PLANE_ANGLE_UNIT"))
            && unit_factor(&file, id).is_none()
        {
            return Err(KernelError::StepUnit(id));
        }
    }
    Ok(file)
}

type Parts = BTreeMap<u64, (Option<String>, Body)>;

/// The solids of the file by entity number, each in its own coordinates.
fn parts(file: &Exchange) -> Result<Parts> {
    let read = read_solids_with(file, &Projected);
    if let Some(failure) = read.failures.first() {
        return Err(KernelError::Step(format!(
            "{} of {} solids in the STEP file cannot be read, the first being #{}: {}",
            read.failures.len(),
            read.failures.len() + read.solids.len(),
            failure.item,
            failure.message
        )));
    }
    if read.solids.is_empty() {
        return Err(KernelError::Step("the STEP file contains no solid".into()));
    }
    read.solids
        .into_iter()
        .map(|solid| {
            if solid.sheet {
                return Err(KernelError::Step(format!(
                    "#{} in the STEP file is an open surface, not a solid",
                    solid.item
                )));
            }
            // A repaired solid has all its tolerances proved again whenever it is moved, which takes
            // seconds for some round ones. So only what does not pass as it is gets repaired.
            let body = checked(&solid.brep, true).or_else(|_| {
                Body::from_record(&solid.brep, false)
                    .map(|(body, _)| body)
                    .map_err(failed("building the imported solid"))
            })?;
            let name = Some(solid.name).filter(|name| !name.is_empty());
            Ok((solid.item, (name, body)))
        })
        .collect()
}

/// Each use of a solid in the file, by entity number. One of the `known` solids that no assembly uses stays where it is.
pub(crate) fn uses(file: &Exchange, known: &BTreeSet<u64>) -> Result<Vec<(u64, Matrix)>> {
    let mut uses = placed(file)?;
    let used: BTreeSet<u64> = uses.iter().map(|(id, _)| *id).collect();
    uses.extend(known.difference(&used).map(|id| (*id, IDENTITY)));
    if uses.len() > MOST_SOLIDS {
        return Err(KernelError::Step(format!(
            "the STEP file places more than {MOST_SOLIDS} solids"
        )));
    }
    Ok(uses)
}

/// Each use of a solid in the file's assembly, by entity number.
fn placed(file: &Exchange) -> Result<Vec<(u64, Matrix)>> {
    let structure = product::read(file).map_err(|error| KernelError::Step(error.to_string()))?;
    let bodies = placed_bodies(&structure).map_err(KernelError::Step)?;
    Ok(bodies
        .into_iter()
        .map(|body| (body.entity, body.transform))
        .collect())
}
