use std::collections::{BTreeSet, HashMap};
use std::io::Read;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use frato_command::Message;
use frato_geom::{Cut, DVec2, DVec3, Frame, Region, Shape};

use crate::element::{Shaped, Stored, Work};
use crate::error::{IfcError, Result};
use crate::export::{PSET_ATTRIBUTES, PSET_OWN};
use crate::geometry::{Ctx, R, Skip, items, num, positive};
use crate::holes::Round;
use crate::limits::Limits;
use crate::location::{come_near, settle};
use crate::model::{
    Attribute, AttributeValue, Bore, Drill, ImportedElement, ImportedKind, Location, Purpose, Role,
    Section, Storey, Whole,
};
use crate::notes::{Gaps, Tally, other_things};
use crate::p21::{Entity, NULL, Parsed, Value, parse};
use crate::recognise::{Blank, Lean, MOST_DRILLS};
use crate::solid::{Carve, Taken};
use crate::structure::{Relations, arrange, kind_of};

/// The kernel works on so many elements at once.
const MOST_THREADS: usize = 8;
/// So many answers of the kernel are kept for equal bodies, each for a body of at most so many letters.
const MOST_ANSWERS: usize = 1_000;
const LONGEST_KEY: usize = 100_000;

/// The result of reading a file.
#[derive(Debug, Clone, PartialEq)]
pub struct Import {
    /// `FILE_SCHEMA` of the file, upper case (for example `IFC4`, `IFC2X3`).
    pub schema: String,
    /// The program that wrote the file, as it calls itself. May be empty.
    pub program: String,
    /// In the order of the entities in the file.
    pub elements: Vec<ImportedElement>,
    /// Those with elements in them, the lowest first.
    pub storeys: Vec<Storey>,
    /// What is made of other elements. The parts name it.
    pub wholes: Vec<Whole>,
    pub location: Location,
    /// What is missing or not sure, in numbers.
    pub gaps: Gaps,
    /// The same in words and what else is worth telling, one note per matter and not per element.
    pub notes: Vec<Message>,
}

/// Reads IFC4 or IFC2x3 text. Elements that cannot be read are left out and mentioned in
/// [`Import::notes`]; a file that is broken as a whole, or beyond `limits`, is an error.
///
/// A building that lies far off is moved near the origin, and [`Import::location`] says from where.
/// `known` is that place of another file that is in the drawing already: a file of the same house, no
/// more than 1 km from there, is moved by just as much, so that the two fit.
///
/// The kernel behind `carve` works out openings, notches and unions; where it fails, the element
/// comes without them and a note says so.
pub fn import_ifc<R: Read>(
    reader: R,
    limits: &Limits,
    known: Option<DVec3>,
    carve: &Carve<'_>,
) -> Result<Import> {
    let mut bytes = Vec::new();
    reader
        .take(limits.max_bytes.saturating_add(1))
        .read_to_end(&mut bytes)?;
    import_ifc_bytes(&bytes, limits, known, carve)
}

pub fn import_ifc_bytes(
    bytes: &[u8],
    limits: &Limits,
    known: Option<DVec3>,
    carve: &Carve<'_>,
) -> Result<Import> {
    if u64::try_from(bytes.len()).map_or(true, |n| n > limits.max_bytes) {
        return Err(IfcError::Limit("file size"));
    }
    let parsed = parse(bytes, limits)?;
    if !parsed.schemas.iter().any(|s| s.starts_with("IFC")) {
        return Err(IfcError::NotIfc);
    }
    read_model(&parsed, limits, known, carve)
}

#[derive(Default)]
struct Own {
    element_id: Option<u64>,
    role: Option<Role>,
    bores: Vec<Bore>,
    group: String,
    subgroup: String,
    comment: Option<String>,
    length: Option<f64>,
    section_kind: String,
    width: Option<f64>,
    height: Option<f64>,
    diameter: Option<f64>,
    outline: Option<String>,
    source: String,
}

fn lean_of(kind: ImportedKind) -> Lean {
    use ImportedKind as K;
    match kind {
        K::Beam | K::Column | K::Member | K::Pile => Lean::Bar,
        K::Plate | K::Slab | K::Wall | K::Covering | K::BuildingPart | K::Roof => Lean::Flat,
        _ => Lean::Either,
    }
}

fn text(v: &Value) -> String {
    match v {
        Value::Text(t) => t.clone(),
        _ => String::new(),
    }
}

impl Ctx<'_> {
    /// The blank that FratoCAD stored, in the coordinates of the element's placement.
    fn own_blank(&self, own: &Own) -> Option<Blank> {
        let scale = |v: f64| v * self.unit;
        let length = positive(scale(own.length?)).ok()?;
        let section = match own.section_kind.as_str() {
            "RECT" => Section::Rect {
                width: positive(scale(own.width?)).ok()?,
                height: positive(scale(own.height?)).ok()?,
            },
            "ROUND" => Section::Round {
                diameter: positive(scale(own.diameter?)).ok()?,
            },
            "OUTLINE" => {
                let outline = own.outline.as_deref()?;
                // It counts like the outline of a profile: a small file can give the same one to every part.
                let corners = outline.split(['|', ';']).count();
                if corners > self.limits.max_points {
                    return None;
                }
                self.count_pairs(corners, corners).ok()?;
                let mut loops = Vec::new();
                for part in outline.split('|') {
                    let mut corners = Vec::new();
                    for pair in part.split(';') {
                        let (y, z) = pair.split_once(',')?;
                        corners.push(DVec2::new(scale(y.parse().ok()?), scale(z.parse().ok()?)));
                    }
                    loops.push(corners);
                }
                let mut loops = loops.into_iter();
                Section::Outline(Region::new(loops.next()?, loops.collect()).ok()?)
            }
            _ => return None,
        };
        Some(Blank {
            frame: Frame::WORLD,
            section,
            length,
        })
    }

    /// A round hole as our export writes it.
    fn bore(&self, text: &str) -> Option<Bore> {
        let words: Vec<&str> = text.split(',').take(9).collect();
        let [line @ .., diameter, end] = words.as_slice() else {
            return None;
        };
        let number = |word: &&str| word.parse::<f64>().ok().filter(|value| value.is_finite());
        let line = line.iter().map(number).collect::<Option<Vec<f64>>>()?;
        let [x, y, z, u, v, w] = *line.as_slice() else {
            return None;
        };
        let depth = match *end {
            "T" | "-" => None,
            _ => Some(positive(number(end)? * self.unit).ok()?),
        };
        Some(Bore {
            hole: Drill {
                origin: DVec3::new(x, y, z) * self.unit,
                direction: DVec3::new(u, v, w).try_normalize()?,
                diameter: positive(number(diameter)? * self.unit).ok()?,
                depth,
            },
            is_given: *end != "-",
        })
    }

    fn read_own(&self, own: &mut Own, name: &str, value: &Value) {
        let first = match value {
            Value::Typed(_, args) => args.first().unwrap_or(&NULL),
            _ => &NULL,
        };
        let real = || num(first).ok();
        match name {
            "ElementId" => {
                own.element_id = match first {
                    Value::Int(i) => u64::try_from(*i).ok(),
                    _ => None,
                }
            }
            "Role" => {
                own.role = match text(first).as_str() {
                    "MADE" => Some(Role::Made),
                    "AUXILIARY" => Some(Role::Auxiliary),
                    "BOUGHT" => Some(Role::Bought),
                    _ => None,
                }
            }
            "Bores" => {
                own.bores = match first {
                    Value::Text(bores) if self.has_room(bores.len()) => {
                        let bores = bores.split('|').take(MOST_DRILLS);
                        bores.filter_map(|text| self.bore(text)).collect()
                    }
                    _ => Vec::new(),
                }
            }
            "Group" => own.group = self.words(first),
            "Subgroup" => own.subgroup = self.words(first),
            "Comment" => own.comment = Some(self.words(first)),
            "BlankLength" => own.length = real(),
            "SectionKind" => own.section_kind = text(first),
            "SectionWidth" => own.width = real(),
            "SectionHeight" => own.height = real(),
            "SectionDiameter" => own.diameter = real(),
            "SectionOutline" => {
                own.outline = match first {
                    Value::Text(outline) if self.has_room(outline.len()) => Some(outline.clone()),
                    _ => None,
                }
            }
            "ShapeSource" => own.source = self.words(first),
            _ => {}
        }
    }

    fn read_element(
        &self,
        id: u64,
        e: &Entity,
        kind: ImportedKind,
        relations: &Relations,
        tally: &mut Tally,
    ) -> R<(ImportedElement, Work)> {
        self.start();
        let at = self.placement(e.arg(5)).map_err(|skip| {
            // Where nothing lies matters to no one.
            let is_empty = self.body_of(e, &Frame::WORLD) == Err(Skip::NoBody);
            if is_empty { Skip::NoBody } else { skip }
        })?;

        // Properties.
        let mut own = Own::default();
        let mut attributes = Vec::new();
        let mut known: BTreeSet<String> = BTreeSet::new();
        for set in relations.property_sets(self, id) {
            let set_name = text(set.arg(2));
            for property in items(set.arg(4)) {
                let Ok(property) = self.ent(property) else {
                    continue;
                };
                if property.name != "IFCPROPERTYSINGLEVALUE" {
                    tally.ignored_properties += 1;
                    continue;
                }
                let name = text(property.arg(0));
                let value = property.arg(2);
                if set_name == PSET_OWN {
                    self.read_own(&mut own, &name, value);
                } else if attributes.len() < self.limits.max_properties
                    && let Some(value) = self.attribute(value)
                    && self.has_room(set_name.len() + name.len())
                {
                    let name = if set_name == PSET_ATTRIBUTES {
                        name
                    } else {
                        format!("{set_name}.{name}")
                    };
                    // What the element says itself comes before what its type says.
                    if known.insert(name.clone()) {
                        attributes.push(Attribute { name, value });
                    }
                } else {
                    tally.ignored_properties += 1;
                }
            }
        }

        // Body and openings, in the coordinates of the placement.
        let stored = self.own_blank(&own).map(|blank| Stored {
            blank,
            source: &own.source,
            bores: match own.role {
                Some(_) => Round::Stated(&own.bores),
                // Files of older versions name neither.
                None if self.p.origin == "FratoCAD" => Round::Older(Vec::new()),
                None => Round::Others,
            },
        });
        let solid = self.body_of(e, &Frame::WORLD)?;
        let mut openings = Vec::new();
        for opening in relations.openings(id) {
            match self.opening(*opening, e, &at) {
                Ok(tool) => openings.push(tool),
                Err(_) => self.lack(),
            }
        }
        let mut work = Work::new(at, solid, openings, lean_of(kind), stored.as_ref())?;
        work.strips |= self.has_strips();
        let stuff = relations.stuff(self, id);
        let type_name = relations.type_of(self, id).map(|t| self.words(t.arg(2)));
        let element = ImportedElement {
            step_id: id,
            global_id: self.words(e.arg(0)),
            element_id: own.element_id,
            kind,
            purpose: Purpose::Building,
            role: own.role,
            // The body follows when the kernel has done its share.
            frame: at,
            section: Section::Round { diameter: 0.0 },
            length: 0.0,
            shape: None,
            cuts: Vec::new(),
            drills: Vec::new(),
            notches: Vec::new(),
            is_lacking: self.is_lacking(),
            source: own.source,
            name: self.words(e.arg(2)),
            type_name: type_name
                .filter(|name| !name.trim().is_empty())
                .unwrap_or_else(|| self.words(e.arg(4))),
            group: own.group,
            subgroup: own.subgroup,
            material: stuff.name.clone(),
            colour: relations.colour(self, id, e),
            layers: stuff.layers.clone(),
            storey: None,
            whole: None,
            part_number: self.words(e.arg(7)),
            comment: own.comment.unwrap_or_else(|| self.words(e.arg(3))),
            attributes,
        };
        Ok((element, work))
    }

    fn attribute(&self, v: &Value) -> Option<AttributeValue> {
        let Value::Typed(name, args) = v else {
            return None;
        };
        match args.first()? {
            Value::Text(_) => Some(AttributeValue::Text(self.words(args.first()?))),
            Value::Int(i) if name == "IFCINTEGER" => Some(AttributeValue::Integer(*i)),
            first @ (Value::Int(_) | Value::Real(_)) => num(first).ok().map(AttributeValue::Real),
            Value::Enum(e) if name == "IFCBOOLEAN" || name == "IFCLOGICAL" => match e.as_str() {
                "T" => Some(AttributeValue::Bool(true)),
                "F" => Some(AttributeValue::Bool(false)),
                _ => None,
            },
            _ => None,
        }
    }

    /// The space of an opening, in the coordinates of its element, which lies at `at`.
    fn opening(&self, id: u64, element: &Entity, at: &Frame) -> R<Taken> {
        let opening = self.ent(&Value::Ref(id))?;
        let base = self.placed_in(opening.arg(5), element.arg(5), at)?;
        Ok(Taken::Solid(self.body_of(opening, &base)?))
    }
}

/// Lets the kernel do its share of every element, some of them at once. The second number of each
/// answer tells that there was no time left for it.
fn finished(work: Vec<Work>, limits: &Limits, carve: &Carve<'_>) -> Vec<(Option<Shaped>, bool)> {
    let start = Instant::now();
    let threads = thread::available_parallelism().map_or(1, |count| count.get().min(MOST_THREADS));
    // First what lacks something without the kernel, then what only gets its round faces from it.
    let mut order: Vec<usize> = (0..work.len()).collect();
    order.sort_by_key(|place| !work.get(*place).is_some_and(Work::needs_kernel));
    let work: Vec<Mutex<Option<Work>>> = work.into_iter().map(|w| Mutex::new(Some(w))).collect();
    let done: Vec<Mutex<(Option<Shaped>, bool)>> =
        work.iter().map(|_| Mutex::new((None, false))).collect();
    // A file repeats its steel beams and its windows by the hundred. `None` if it is too late to ask.
    let answers = Mutex::new(HashMap::<String, _>::new());
    let ask = |blank: &Shape, cuts: &[Cut], time: Duration| {
        // `Debug` writes every float so that it reads back exactly.
        let key = format!("{blank:?}|{cuts:?}");
        let answers = || answers.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(answer) = answers().get(&key).cloned() {
            return Some(answer);
        }
        if start.elapsed() >= time {
            return None;
        }
        let answer = carve(blank, cuts);
        let mut answers = answers();
        if key.len() <= LONGEST_KEY && answers.len() < MOST_ANSWERS {
            answers.insert(key, answer.clone());
        }
        Some(answer)
    };
    let next = AtomicUsize::new(0);
    let one_by_one = || {
        while let Some(&place) = order.get(next.fetch_add(1, Ordering::Relaxed)) {
            let (Some(work), Some(done)) = (work.get(place), done.get(place)) else {
                break;
            };
            let work = work.lock().unwrap_or_else(PoisonError::into_inner).take();
            let is_late = AtomicBool::new(false);
            let in_time = |blank: &Shape, cuts: &[Cut]| {
                ask(blank, cuts, limits.kernel_time).unwrap_or_else(|| {
                    is_late.store(true, Ordering::Relaxed);
                    Err(None)
                })
            };
            // Without time for this a body only has flat strips for its round faces.
            let check = |blank: &Shape, cuts: &[Cut]| {
                ask(blank, cuts, limits.kernel_time / 4).unwrap_or(Err(None))
            };
            // One element that breaks the kernel does not take the others with it.
            let finish = |work: Work| work.finish(&in_time, &check);
            let shaped = catch_unwind(AssertUnwindSafe(|| work.and_then(finish)));
            let answer = (shaped.ok().flatten(), is_late.load(Ordering::Relaxed));
            *done.lock().unwrap_or_else(PoisonError::into_inner) = answer;
        }
    };
    thread::scope(|scope| {
        for _ in 1..threads.min(work.len()) {
            scope.spawn(one_by_one);
        }
        one_by_one();
    });
    let taken = done.into_iter();
    taken
        .map(|shaped| shaped.into_inner().unwrap_or_else(PoisonError::into_inner))
        .collect()
}

fn read_model(
    p: &Parsed,
    limits: &Limits,
    known: Option<DVec3>,
    carve: &Carve<'_>,
) -> Result<Import> {
    let mut ctx = Ctx::new(p, limits);
    let mut notes = Vec::new();
    ctx.angle = ctx.angle_unit();
    ctx.volume = ctx.volume_unit();
    match ctx.length_unit()? {
        Some(unit) => ctx.unit = unit,
        None => notes.push(Message::new(
            "The file names no length unit; metres were assumed.",
            "Die Datei nennt keine Längeneinheit; es wurden Meter angenommen.",
        )),
    }
    let schema = p
        .schemas
        .iter()
        .find(|s| s.starts_with("IFC"))
        .cloned()
        .unwrap_or_default();
    if !(schema.starts_with("IFC4") || schema.starts_with("IFC2X3")) {
        notes.push(Message::new(
            format!("Schema {schema} is not IFC4 or IFC2x3; it was read as IFC4."),
            format!("Das Schema {schema} ist weder IFC4 noch IFC2x3; es wurde als IFC4 gelesen."),
        ));
    }
    come_near(&mut ctx);

    let relations = Relations::of(&ctx);
    let mut tally = Tally::default();
    let (mut read, mut work, mut failed) = (Vec::new(), Vec::new(), Vec::new());
    for (id, e) in &p.entities {
        // A small part of ours is an element, the hardware of ours and of others is not.
        let is_ours = || e.name == "IFCDISCRETEACCESSORY" && relations.is_ours(&ctx, *id);
        let Some(kind) = kind_of(&e.name).or_else(|| is_ours().then_some(ImportedKind::Proxy))
        else {
            if let Some(thing) = other_things(e) {
                *tally.other_things.entry(thing).or_default() += 1;
            }
            continue;
        };
        if read.len() + failed.len() >= limits.max_elements {
            return Err(IfcError::Limit("number of elements"));
        }
        match ctx.read_element(*id, e, kind, &relations, &mut tally) {
            Ok((element, rest)) => {
                read.push(element);
                work.push(rest);
            }
            Err(skip) => failed.push((*id, skip)),
        }
    }
    let mut elements = Vec::with_capacity(read.len());
    let mut volumes = Vec::with_capacity(read.len());
    for (mut element, (shaped, is_late)) in read.into_iter().zip(finished(work, limits, carve)) {
        let Some(shaped) = shaped else {
            failed.push((element.step_id, Skip::Together));
            continue;
        };
        tally.strips += usize::from(shaped.strips);
        tally.late += usize::from(is_late);
        element.is_lacking |= shaped.lacking;
        element.frame = shaped.blank.frame;
        element.section = shaped.blank.section;
        element.length = shaped.blank.length;
        element.shape = shaped.shape;
        element.cuts = shaped.cuts;
        element.drills = shaped.drills;
        element.notches = shaped.notches;
        volumes.push((
            shaped.volume,
            relations.stated_volume(&ctx, element.step_id),
        ));
        elements.push(element);
    }
    let location = settle(&ctx, known, &mut elements);
    let (storeys, wholes, made_of_others) = arrange(&ctx, &relations, &mut elements);
    for (id, skip) in failed {
        // Something that is made of others needs no body of its own.
        if skip != Skip::NoBody || made_of_others.binary_search(&id).is_err() {
            *tally.skipped.entry(skip).or_default() += 1;
        }
    }
    for (element, volumes) in elements.iter().zip(volumes) {
        tally.compare(element, volumes);
    }
    let gaps = tally.gaps(&elements);
    notes.extend(tally.notes(&elements, &gaps, limits));
    let mut programs = p.entities.values().filter(|e| e.name == "IFCAPPLICATION");
    let program = programs.next().map(|e| ctx.words(e.arg(2)));
    Ok(Import {
        schema,
        program: program.unwrap_or_default(),
        elements,
        storeys,
        wholes,
        location,
        gaps,
        notes,
    })
}
