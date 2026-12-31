//! `model.check`: what a workshop looks for before it cuts. Parts that overlap, lie twice or inside
//! each other, joints with issues, parts that could not be built or that fall apart, very short parts and
//! parts without name or material. See `docs/specs/checks.md`.
//!
//! Overlaps need the exact bodies. Pairs are sorted out in three steps: a sweep over the boxes of
//! the display meshes, the exact boxes of each solid as its part lies and in the world, and only then
//! the kernel, on several threads.
//!
//! The check reads a [`Job`], which holds the drawing as it was, and nothing of the session. So it can go on
//! beside the window, see [`Session::prepare_check`]; the command by itself works the same job and waits.

mod fitted;

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use frato_command::{
    Choice, CommandError, CommandGroup, CommandSpec, Fallback, Message, ObjectRef, Outcome,
    ParamKind, plural,
};
use frato_geom::{Aabb, Cut, DVec3, Frame, Shape};
use frato_timber::{ElementId, IssueKind, Joint, JointId, JointParams, Kind, Part};
use serde_json::{Value, json};

use crate::aloft;
use crate::bearing;
use crate::constructions::named;
use crate::doc::Doc;
use crate::doorways;
use crate::edge_check;
use crate::engine::{Engine, Key, Plan};
use crate::fit::unfit;
use crate::geometry::{
    Evaluated, Geometry, GeometryError, Piece, Shared, Solid, StepHead, StepItem, StepShapes,
};
use crate::joints::told;
use crate::modules::Module;
use crate::params::{Args, bad, need};
use crate::passed_by::passed_by;
use crate::reach::{Seen, View, view};
use crate::recipe::Recipe;
use crate::refastening;
use crate::resting;
use crate::roof_walls::coming_out;
use crate::screw_remarks;
use crate::session::{EvaluationNote, Session};
use crate::severed::severed;
use crate::sheathing_rows::Fastening;
use crate::specs::{ELEMENTS, choice, p, spec, t};
use crate::stair_room::low_places;
use crate::stairwell;
use crate::storey_lap;
use crate::unbored::unbored;

pub(crate) static MODULE: Module = Module {
    specs: SPECS,
    run: |session, id, args| match id {
        "model.check" => session.model_check(args),
        _ => Err(CommandError::Unknown(id.to_owned())),
    },
    available: |session, _, _| session.need_elements(),
};

static FINDS: [Choice; 17] = [
    choice("overlap", "Overlaps", "Überschneidungen"),
    choice("double", "Parts there twice", "Doppelte Teile"),
    choice("inside", "Parts inside others", "Teile in anderen Teilen"),
    choice(
        "unfit",
        "Joints that no longer fit",
        "Verbindungen, die nicht mehr passen",
    ),
    choice("joint", "Joints with issues", "Verbindungen mit Problemen"),
    choice(
        "element_screws",
        "Elements that the rule leaves without screws",
        "Elemente, die nach der Regel keine Schrauben haben",
    ),
    choice(
        "build",
        "Parts that cannot be built",
        "Nicht herstellbare Teile",
    ),
    choice("apart", "Timbers cut into pieces", "Zerschnittene Hölzer"),
    choice("short", "Very short parts", "Sehr kurze Teile"),
    choice(
        "headroom",
        "Too little headroom over stairs",
        "Zu wenig Kopfhöhe über Treppen",
    ),
    choice(
        "opening",
        "Openings that something stands in or before",
        "Öffnungen, in oder vor denen etwas steht",
    ),
    choice(
        "through",
        "Walls that come out of the roof",
        "Wände, die aus dem Dach ragen",
    ),
    choice(
        "above",
        "Roofs and floors above walls that no longer carry them",
        "Dächer und Decken über Wänden, die sie nicht mehr tragen",
    ),
    choice(
        "storey_lap",
        "Inner sheets at the joint of two storeys",
        "Innere Platten am Geschossstoß",
    ),
    choice(
        "sheathing",
        "How sheets are fastened",
        "Befestigung der Platten",
    ),
    choice("room_gaps", "Gaps in rooms", "Lücken an Räumen"),
    choice(
        "attributes",
        "Missing name or material",
        "Fehlender Name oder fehlendes Material",
    ),
];

/// Overlaps smaller than this are no findings, in mm3.
const DEFAULT_LIMIT: f64 = 1.0;
/// Overlaps less deep than this are no findings, in mm: no saw and no planer works to so little. They come from
/// lengths and heights that were typed rounded.
const LEAST_DEEP: f64 = 0.05;
/// What a depth can be off by the rounding of numbers, in mm. An overlap that may be deep enough is one.
const ROUNDING: f64 = 1e-6;
/// The inclusive depth limit for a reported overlap, allowing for rounding.
pub(crate) const REPORT_DEPTH: f64 = LEAST_DEEP - ROUNDING;
/// Beams shorter than this are findings, in mm.
const DEFAULT_SHORTEST: f64 = 50.0;
/// Parts count as equal if their volumes and the shared volume differ by less than this fraction.
const RELATIVE: f64 = 1e-4;
/// Boxes that share less than this along some axis only touch, in mm.
const LEAST_SHARED: f64 = 1e-4;
/// So many answers of checks of a few parts are kept.
const MOST_KEPT: usize = 50_000;
/// Most pairs of overlapping boxes that are looked at; a drawing with more is checked in parts.
const MOST_PAIRS: usize = 400_000;
const MOST_THREADS: usize = 8;
/// If no solid gets ready for so long, a check beside the caller goes on without those that are left.
const PATIENCE: Duration = Duration::from_secs(60);

static SPECS: &[CommandSpec] = &[spec(
    "model.check",
    t("clash", "kollision"),
    t("Check for clashes", "Auf Kollisionen prüfen"),
    t(
        "Looks for parts that overlap, lie twice or inside each other, joints that no longer fit or have issues, parts that cannot be built, timbers that their joints cut into pieces, very short parts, too little headroom over stairs, doors and windows that a wall or a timber stands in or before, walls that come out of the roof, roofs that stand above a wall made lower, joints of storeys at which the inner sheets cannot lap, sheets whose fastening has something to say, gaps or walls in another storey that leave rooms open, and parts without name or material. Changes nothing; the findings are the answer.",
        "Sucht Teile, die sich überschneiden, doppelt oder ineinander liegen, Verbindungen, die nicht mehr passen oder Probleme haben, nicht herstellbare Teile, Hölzer, die ihre Verbindungen in Stücke schneiden, sehr kurze Teile, zu wenig Kopfhöhe über Treppen, Türen und Fenster, in oder vor denen eine Wand oder ein Holz steht, Wände, die aus dem Dach ragen, Dächer über einer niedriger gemachten Wand, Geschossstöße, an denen die inneren Platten nicht überstehen können, Platten, zu deren Befestigung es etwas zu sagen gibt, Lücken und Wände in einem anderen Geschoss, die Räume offen lassen, sowie Teile ohne Namen oder Material. Ändert nichts; die Funde sind die Antwort.",
    ),
    CommandGroup::Edit,
    None,
    &[
        ELEMENTS,
        p(
            "find",
            "Look for",
            "Suchen nach",
            ParamKind::Choices(&FINDS),
            Fallback::Optional,
        ),
        p(
            "limit",
            "Smallest overlap (mm3)",
            "Kleinste Überschneidung (mm3)",
            ParamKind::Number,
            Fallback::Number(DEFAULT_LIMIT),
        ),
        p(
            "shortest",
            "Shortest beam",
            "Kürzester Balken",
            ParamKind::Length,
            Fallback::Number(DEFAULT_SHORTEST),
        ),
        p(
            "select",
            "Select what was found",
            "Gefundene Hölzer auswählen",
            ParamKind::Flag,
            Fallback::Flag(false),
        ),
    ],
)];

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Severity {
    Error,
    Warning,
    Hint,
}

impl Severity {
    fn key(self) -> &'static str {
        match self {
            Self::Error => "error",
            Self::Warning => "warning",
            Self::Hint => "hint",
        }
    }
}

/// One thing the check found.
#[derive(Debug, Clone)]
pub(crate) struct Finding {
    pub kind: &'static str,
    pub severity: Severity,
    pub elements: Vec<u64>,
    pub joint: Option<u64>,
    pub place: Option<DVec3>,
    pub size: Option<DVec3>,
    pub volume: Option<f64>,
    pub message: Message,
}

impl Finding {
    pub fn new(kind: &'static str, severity: Severity, message: Message) -> Self {
        Self {
            kind,
            severity,
            elements: Vec::new(),
            joint: None,
            place: None,
            size: None,
            volume: None,
            message,
        }
    }

    fn json(&self) -> Value {
        let triple = |v: DVec3| [v.x, v.y, v.z];
        json!({
            "kind": self.kind,
            "severity": self.severity.key(),
            "elements": self.elements,
            "joint": self.joint,
            "place": self.place.map(triple),
            "size": self.size.map(triple),
            "volume": self.volume,
            "text": {"en": self.message.en, "de": self.message.de},
        })
    }
}

/// What the check needs to know about one element.
pub(crate) struct Info {
    pub id: ElementId,
    pub frame: Frame,
    pub name: String,
    pub material: String,
    pub key: Key,
    pub part: Arc<Part>,
    pub length: Option<f64>,
    pub done: Option<Arc<Evaluated>>,
    /// The box around the display mesh in the world, a little larger than the mesh.
    pub rough: Option<Aabb>,
}

impl Info {
    /// "element #3 Purlin", in both languages.
    pub fn label(&self) -> (String, String) {
        let name = self.id.with_name(&self.name);
        (format!("element {name}"), format!("Holz {name}"))
    }
}

fn rough_box(done: &Evaluated, frame: &Frame) -> Option<Aabb> {
    let points = done.mesh.positions.iter().map(|p| frame.point_to_world(*p));
    let found = Aabb::around(points)?;
    // The mesh of a round part lies a little inside its surface.
    let margin = 0.05 + 0.005 * found.size().max_element();
    Some(Aabb {
        min: found.min - DVec3::splat(margin),
        max: found.max + DVec3::splat(margin),
    })
}

/// A number with decimals, with a comma in German.
pub(crate) fn num(value: f64, digits: usize, german: bool) -> String {
    let language = if german {
        frato_command::Language::German
    } else {
        frato_command::Language::English
    };
    frato_command::number(value, digits, language)
}

/// A volume in mm3 in the unit that reads well.
fn volume_words(volume: f64) -> (String, String) {
    let both = |value: f64, digits: usize, unit: &str| {
        (
            format!("{} {unit}", num(value, digits, false)),
            format!("{} {unit}", num(value, digits, true)),
        )
    };
    if volume < 1_000.0 {
        both(volume, 1, "mm³")
    } else if volume < 1e6 {
        both(volume / 1e3, 1, "cm³")
    } else {
        both(volume / 1e6, 2, "dm³")
    }
}

fn size_words(size: DVec3) -> (String, String) {
    let part = |german| {
        let digit = |v: f64| num(v, 0, german);
        format!(
            "{} x {} x {} mm",
            digit(size.x),
            digit(size.y),
            digit(size.z)
        )
    };
    (part(false), part(true))
}

fn axis(v: DVec3, which: usize) -> f64 {
    match which {
        0 => v.x,
        1 => v.y,
        _ => v.z,
    }
}

/// Pairs of boxes (by their position in `boxes`) that share more than a touch along every axis and
/// of which `wanted` says yes. Also whether the list was cut short.
pub(crate) fn candidate_pairs(
    boxes: &[(usize, Aabb)],
    wanted: impl Fn(usize, usize) -> bool,
    most: usize,
) -> (Vec<(usize, usize)>, bool) {
    // Sweep along the axis on which the boxes are spread out most, compared with their size.
    let spread = |which: usize| {
        let low = boxes
            .iter()
            .map(|(_, b)| axis(b.min, which))
            .fold(f64::MAX, f64::min);
        let high = boxes
            .iter()
            .map(|(_, b)| axis(b.max, which))
            .fold(f64::MIN, f64::max);
        let total: f64 = boxes
            .iter()
            .map(|(_, b)| axis(b.max, which) - axis(b.min, which))
            .sum();
        (high - low) * boxes.len() as f64 / total.max(1e-9)
    };
    let along = (0..3usize)
        .max_by(|a, b| spread(*a).total_cmp(&spread(*b)))
        .unwrap_or(0);
    let mut order: Vec<usize> = (0..boxes.len()).collect();
    order.sort_by(|a, b| {
        let low = |i: &usize| boxes.get(*i).map_or(0.0, |(_, b)| axis(b.min, along));
        low(a).total_cmp(&low(b))
    });
    let mut pairs = Vec::new();
    for (slot, &first) in order.iter().enumerate() {
        let Some((id_a, a)) = boxes.get(first) else {
            continue;
        };
        let end = axis(a.max, along) - LEAST_SHARED;
        for &second in order.iter().skip(slot + 1) {
            let Some((id_b, b)) = boxes.get(second) else {
                continue;
            };
            if axis(b.min, along) >= end {
                break;
            }
            let shared = a.max.min(b.max) - a.min.max(b.min);
            if shared.min_element() <= LEAST_SHARED || !wanted(*id_a, *id_b) {
                continue;
            }
            if pairs.len() >= most {
                return (pairs, true);
            }
            pairs.push(((*id_a).min(*id_b), (*id_a).max(*id_b)));
        }
    }
    pairs.sort_unstable();
    (pairs, false)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Clash {
    Overlap,
    Double,
    /// The smaller part lies inside the other; true if that is the first one.
    Inside {
        first_is_inside: bool,
    },
}

/// What the common volume of two parts means, given their own volumes.
pub(crate) fn classify(first: f64, second: f64, shared: f64, limit: f64) -> Option<Clash> {
    if shared.is_nan() || shared <= limit {
        return None;
    }
    let (small, big) = if first <= second {
        (first, second)
    } else {
        (second, first)
    };
    let whole = shared >= small * (1.0 - RELATIVE);
    Some(if whole && big - small <= RELATIVE * big {
        Clash::Double
    } else if whole {
        Clash::Inside {
            first_is_inside: first <= second,
        }
    } else {
        Clash::Overlap
    })
}

/// Runs `work` for `0..count` on several threads and gives the answers in order. The calling
/// thread works too, so a thread that cannot start costs only speed.
pub(crate) fn parallel<T: Send>(count: usize, work: impl Fn(usize) -> T + Sync) -> Vec<T> {
    let threads = thread::available_parallelism()
        .map_or(2, |n| n.get())
        .min(MOST_THREADS)
        .min(count);
    if threads <= 1 {
        return (0..count).map(work).collect();
    }
    let next = AtomicUsize::new(0);
    let done: Mutex<Vec<(usize, T)>> = Mutex::new(Vec::with_capacity(count));
    let worker = || {
        loop {
            let index = next.fetch_add(1, Ordering::Relaxed);
            if index >= count {
                break;
            }
            let answer = work(index);
            done.lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push((index, answer));
        }
    };
    thread::scope(|scope| {
        for number in 1..threads {
            // A thread that does not start leaves its share to the others.
            let _ = thread::Builder::new()
                .name(format!("frato-check-{number}"))
                .spawn_scoped(scope, worker);
        }
        worker();
    });
    let mut all = done.into_inner().unwrap_or_else(PoisonError::into_inner);
    all.sort_by_key(|(index, _)| *index);
    all.into_iter().map(|(_, answer)| answer).collect()
}

pub(crate) fn guarded<T>(call: impl FnOnce() -> Result<T, GeometryError>) -> Result<T, Message> {
    catch_unwind(AssertUnwindSafe(call))
        .unwrap_or_else(|_| {
            Err(GeometryError::new("the geometry stopped unexpectedly")
                .in_german("Die Geometrie ist unerwartet stehen geblieben."))
        })
        .map_err(|error| error.text())
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct Wanted {
    pub overlap: bool,
    pub double: bool,
    pub inside: bool,
}

#[derive(Default)]
pub(crate) struct Clashes {
    pub findings: Vec<Finding>,
    /// Pairs the kernel was asked about.
    pub compared: usize,
    /// Calls to the kernel: pairs of equal parts in equal positions share one, and what an earlier check asked is
    /// known.
    pub calls: usize,
    /// Overlaps that are no findings because they are less than [`LEAST_DEEP`].
    pub shallow: usize,
    /// False if some pairs could not be looked at.
    pub complete: bool,
}

fn same_place(a: &Info, b: &Info) -> bool {
    a.key == b.key
        && (a.frame.origin() - b.frame.origin()).length() < 0.01
        && (a.frame.x() - b.frame.x()).length() < 1e-6
        && (a.frame.y() - b.frame.y()).length() < 1e-6
}

/// Whether two boxes, each in a frame of its own, share more than a touch along every edge of both.
/// If not, what is in them does not either. The boxes of a rafter and of the ceiling joist under it
/// are apart, those around them in the world are not.
pub(crate) fn boxes_meet(first: (&Frame, &Aabb), second: (&Frame, &Aabb)) -> bool {
    let along = |(frame, around): (&Frame, &Aabb), way: DVec3| {
        let middle = frame.point_to_world((around.min + around.max) / 2.0);
        let half = frame
            .vector_to_local(way)
            .abs()
            .dot(around.max - around.min)
            / 2.0;
        (middle.dot(way) - half, middle.dot(way) + half)
    };
    let mut ways = [first.0, second.0]
        .into_iter()
        .flat_map(|frame| [frame.x(), frame.y(), frame.z()]);
    ways.all(|way| {
        let (a, b) = (along(first, way), along(second, way));
        a.1.min(b.1) - a.0.max(b.0) > LEAST_SHARED
    })
}

/// Asks the kernel unless nobody wants to know any more. The answer is then an error, and no error is kept.
fn unless_stopped<T>(
    stop: &AtomicBool,
    call: impl FnOnce() -> Result<T, GeometryError>,
) -> Result<T, Message> {
    if stop.load(Ordering::Relaxed) {
        return Err(Message::new("stopped", "abgebrochen"));
    }
    guarded(call)
}

/// The exact box around each of these parts, in the frame that `place` puts its solid in.
fn boxes_of(
    parts: &[usize],
    infos: &[Info],
    geometry: &Arc<dyn Geometry>,
    stop: &AtomicBool,
    place: impl Fn(&Info) -> Frame + Sync,
) -> Vec<Result<Aabb, Message>> {
    parallel(parts.len(), |n| {
        let info = parts.get(n).and_then(|&i| infos.get(i));
        match info.and_then(|info| info.done.as_ref().map(|done| (info, done))) {
            Some((info, done)) => {
                unless_stopped(stop, || geometry.bounds(&done.solid, &place(info)))
            }
            None => Err(Message::new(
                "the part has no solid",
                "das Holz hat keinen Körper",
            )),
        }
    })
}

/// The parts of the pairs, each once and in order.
fn parts_of(pairs: impl Iterator<Item = (usize, usize)>) -> Vec<usize> {
    let mut parts: Vec<usize> = pairs.flat_map(|(i, j)| [i, j]).collect();
    parts.sort_unstable();
    parts.dedup();
    parts
}

/// What two solids in one position to each other have in common.
#[derive(Debug, Clone, Copy)]
enum Common {
    /// Their boxes do not meet, so the kernel was not asked.
    Apart,
    /// What the kernel said, and by how much, in mm3, the volume can be another one: nothing if it was asked about
    /// these two, a little if about two that look alike. Their depth differs by far less than [`LEAST_DEEP`] then.
    Asked(Option<Shared>, f64),
}

impl Common {
    /// Whether it means the same however much of its margin is true.
    fn is_settled(&self, first: f64, second: f64, limit: f64) -> bool {
        let Self::Asked(shared, margin) = *self else {
            return true;
        };
        if margin == 0.0 {
            return true;
        }
        // Close to the least depth the small difference could decide.
        let near = LEAST_DEEP * 0.5..LEAST_DEEP * 2.0;
        if shared.is_some_and(|shared| near.contains(&shared.depth)) {
            return false;
        }
        let volume = shared.map_or(0.0, |shared| shared.volume);
        let means = |volume: f64| classify(first, second, volume, limit);
        margin.is_finite() && means(volume - margin) == means(volume + margin)
    }
}

/// What the kernel said in earlier checks, so that the next one asks only about what has changed.
///
/// An answer hangs on the content of both parts and their exact position to each other and on nothing else, so it
/// never gets wrong. One that was given for two that look alike keeps its margin, and counts only where that changes nothing.
/// A check of the whole drawing throws away all answers that it did not need, one of a few parts the
/// oldest above [`MOST_KEPT`], and another drawing all of them. What went wrong is not kept.
#[derive(Default)]
pub(crate) struct Known {
    /// The number of the check that is running or was the last.
    check: u64,
    /// Each with the last check that needed it.
    boxes: HashMap<Key, (u64, Aabb)>,
    common: HashMap<Signature, (u64, Common)>,
}

/// Throws the oldest away until no more than `most` are left. Those of the check `now` stay in any case.
fn forget_oldest<K, V>(kept: &mut HashMap<K, (u64, V)>, now: u64, most: usize) {
    let over = kept.len().saturating_sub(most);
    let mut ages: Vec<u64> = kept.values().map(|(check, _)| *check).collect();
    ages.sort_unstable();
    if let Some(last) = over.checked_sub(1).and_then(|at| ages.get(at)) {
        kept.retain(|_, (check, _)| *check > *last || *check == now);
    }
}

/// A geometry that answers with an error once nobody wants to know any more, also in the middle of a pair.
struct Stoppable {
    inner: Arc<dyn Geometry>,
    stop: Arc<AtomicBool>,
}

impl Stoppable {
    fn ask(&self) -> Result<&dyn Geometry, GeometryError> {
        if self.stop.load(Ordering::Relaxed) {
            return Err(GeometryError::new("stopped").in_german("abgebrochen"));
        }
        Ok(self.inner.as_ref())
    }
}

impl Geometry for Stoppable {
    fn evaluate(&self, part: &Part) -> Result<Evaluated, GeometryError> {
        self.ask()?.evaluate(part)
    }

    fn joined(&self, shapes: &[Shape], cuts: &[Cut]) -> Result<Solid, GeometryError> {
        self.ask()?.joined(shapes, cuts)
    }

    fn step(&self, head: &StepHead<'_>, items: &[StepItem<'_>]) -> Result<String, GeometryError> {
        self.ask()?.step(head, items)
    }

    fn read_step(&self, text: &str) -> Result<StepShapes, GeometryError> {
        self.ask()?.read_step(text)
    }

    fn bounds(&self, solid: &Solid, frame: &Frame) -> Result<Aabb, GeometryError> {
        self.ask()?.bounds(solid, frame)
    }

    fn centroid(&self, solid: &Solid) -> Result<DVec3, GeometryError> {
        self.ask()?.centroid(solid)
    }

    fn corners(&self, solid: &Solid) -> Result<Vec<DVec3>, GeometryError> {
        self.ask()?.corners(solid)
    }

    fn boundary(&self, solid: &Solid) -> Result<frato_geom::Brep, GeometryError> {
        self.ask()?.boundary(solid)
    }

    fn area(&self, solid: &Solid) -> Result<f64, GeometryError> {
        self.ask()?.area(solid)
    }

    fn pieces(&self, solid: &Solid) -> Result<Vec<Piece>, GeometryError> {
        self.ask()?.pieces(solid)
    }

    fn pieces_if_split(&self, solid: &Solid) -> Result<Vec<Piece>, GeometryError> {
        self.ask()?.pieces_if_split(solid)
    }

    fn common(
        &self,
        first: &Solid,
        second: &Solid,
        second_in_first: &Frame,
    ) -> Result<Option<Shared>, GeometryError> {
        let stop = self.stop.as_ref();
        self.ask()?
            .common_until(first, second, second_in_first, stop)
    }
}

/// Finds overlaps, doubles and parts inside others among `infos`. `in_scope[i]` says which parts
/// the user asked about; a pair counts if one of them is.
pub(crate) fn find_clashes(
    infos: &[Info],
    in_scope: &[bool],
    wanted: Wanted,
    geometry: &Arc<dyn Geometry>,
    limit: f64,
    known: &mut Known,
    stop: &AtomicBool,
) -> Clashes {
    let mut result = Clashes {
        complete: true,
        ..Clashes::default()
    };
    if !(wanted.overlap || wanted.double || wanted.inside) {
        return result;
    }
    let boxes: Vec<(usize, Aabb)> = infos
        .iter()
        .enumerate()
        .filter_map(|(i, info)| Some((i, info.rough?)))
        .collect();
    let scoped = |i: usize| in_scope.get(i).copied().unwrap_or(false);
    let (pairs, cut_short) = candidate_pairs(&boxes, |a, b| scoped(a) || scoped(b), MOST_PAIRS);
    if cut_short {
        result.complete = false;
        result.findings.push(Finding::new(
            "incomplete",
            Severity::Hint,
            Message::new(
                "There are too many parts close to each other to compare them all. Check a smaller selection.",
                "Es liegen zu viele Teile dicht beieinander, um alle zu vergleichen. Besser eine kleinere Auswahl prüfen.",
            ),
        ));
    }
    let info_at = |i: usize| infos.get(i);
    let mut need_kernel: Vec<(usize, usize)> = Vec::new();
    for (i, j) in pairs {
        let (Some(a), Some(b)) = (info_at(i), info_at(j)) else {
            continue;
        };
        if same_place(a, b) {
            if wanted.double {
                result.findings.push(double_finding(a, b));
            }
            continue;
        }
        let (Some(da), Some(db)) = (&a.done, &b.done) else {
            continue;
        };
        let alike = (da.volume - db.volume).abs() <= RELATIVE * da.volume.max(db.volume);
        if wanted.overlap || wanted.inside || (wanted.double && alike) {
            need_kernel.push((i, j));
        }
    }
    if need_kernel.is_empty() {
        return result;
    }
    // Exact boxes: pairs that only touch are done with here. The box in the frame of a part is mostly
    // the tighter one, the box in the world for some that are cut askew.
    known.check += 1;
    let mut own: HashMap<Key, Aabb> = HashMap::new();
    let mut unknown: Vec<usize> = Vec::new();
    let mut seen: HashSet<&Key> = HashSet::new();
    for part in parts_of(need_kernel.iter().copied()) {
        let Some(info) = info_at(part).filter(|info| seen.insert(&info.key)) else {
            continue;
        };
        match known.boxes.get(&info.key) {
            Some((_, around)) => {
                own.insert(info.key.clone(), *around);
            }
            None => unknown.push(part),
        }
    }
    let measured = boxes_of(&unknown, infos, geometry, stop, |_| Frame::WORLD);
    let mut first_error = None;
    for (part, around) in unknown.into_iter().zip(measured) {
        match (info_at(part), around) {
            (Some(info), Ok(around)) => {
                own.insert(info.key.clone(), around);
            }
            (_, Err(error)) => {
                first_error.get_or_insert(error);
            }
            (None, Ok(_)) => {}
        }
    }
    if let Some(error) = first_error {
        result.complete = false;
        result.findings.push(Finding::new(
            "incomplete",
            Severity::Hint,
            Message::new(
                format!(
                    "Some parts could not be measured for the comparison: {}",
                    error.en
                ),
                format!(
                    "Einige Teile ließen sich für den Vergleich nicht vermessen: {}",
                    error.de
                ),
            ),
        ));
    }
    let placed = |i: usize| {
        let info = info_at(i)?;
        Some((&info.frame, own.get(&info.key)?))
    };
    need_kernel.retain(|&(i, j)| {
        let boxes = placed(i).zip(placed(j));
        boxes.is_some_and(|(first, second)| boxes_meet(first, second))
    });

    // Pairs of equal parts in equal positions to each other, to the last bit, have the same answer.
    let mut kinds: HashMap<Signature, usize> = HashMap::new();
    let mut firsts: Vec<(usize, usize, Frame)> = Vec::new();
    let mut pairs: Vec<(usize, usize, usize)> = Vec::with_capacity(need_kernel.len());
    for (i, j) in need_kernel {
        let (Some(a), Some(b)) = (info_at(i), info_at(j)) else {
            continue;
        };
        let Ok(second_in_first) = a.frame.relative(&b.frame) else {
            continue;
        };
        let kind = kinds.entry(signature(a, b, &second_in_first));
        let kind = *kind.or_insert_with(|| {
            firsts.push((i, j, second_in_first));
            firsts.len() - 1
        });
        pairs.push((i, j, kind));
    }
    let volume = |i: usize| Some(info_at(i)?.done.as_ref()?.volume);
    let mut answers: Vec<Option<Result<Common, Message>>> = (firsts.iter())
        .map(|(i, j, frame)| {
            let (_, answer) = known
                .common
                .get(&signature(info_at(*i)?, info_at(*j)?, frame))?;
            let is_settled = answer.is_settled(volume(*i)?, volume(*j)?, limit);
            is_settled.then_some(Ok(*answer))
        })
        .collect();
    let is_open = |answers: &[Option<_>], at: usize| matches!(answers.get(at), Some(None));
    let open = firsts.iter().enumerate();
    let open = open.filter(|(at, _)| is_open(&answers, *at));
    let around = parts_of(open.map(|(_, (i, j, _))| (*i, *j)));
    let boxes = boxes_of(&around, infos, geometry, stop, |info| info.frame);
    let boxes: HashMap<usize, Aabb> = (around.into_iter().zip(boxes))
        .filter_map(|(part, around)| Some((part, around.ok()?)))
        .collect();
    let in_world = |i: usize| Some((&Frame::WORLD, boxes.get(&i)?));
    let mut calls: Vec<usize> = Vec::new();
    for (at, (i, j, _)) in firsts.iter().enumerate() {
        let Some(slot) = answers.get_mut(at).filter(|slot| slot.is_none()) else {
            continue;
        };
        let meets = in_world(*i).zip(in_world(*j));
        if meets.is_none_or(|(first, second)| boxes_meet(first, second)) {
            calls.push(at);
        } else {
            *slot = Some(Ok(Common::Apart));
        }
    }
    let said = shared_of(&calls, &firsts, infos, &own, geometry, limit, stop);
    result.calls = said.1;
    for (at, answer) in calls.into_iter().zip(said.0) {
        if let Some(slot) = answers.get_mut(at) {
            *slot = Some(answer);
        }
    }
    let now = known.check;
    let own = own.into_iter().map(|(key, around)| (key, (now, around)));
    known.boxes.extend(own);
    let said = kinds
        .into_iter()
        .map(|(kind, at)| (kind, answers.get(at).and_then(Option::as_ref)));
    known.common.extend(said.filter_map(|(kind, answer)| {
        let answer = *answer?.as_ref().ok()?;
        Some((kind, (now, answer)))
    }));
    // One that was stopped has not seen all that it needs.
    let is_whole = in_scope.iter().all(|yes| *yes) && !stop.load(Ordering::Relaxed);
    let most = if is_whole { 0 } else { MOST_KEPT };
    forget_oldest(&mut known.boxes, now, most);
    forget_oldest(&mut known.common, now, most);
    for (i, j, kind) in pairs {
        let (Some(a), Some(b)) = (info_at(i), info_at(j)) else {
            continue;
        };
        let Some(answer) = answers.get(kind).and_then(Option::as_ref) else {
            continue;
        };
        result.compared += usize::from(!matches!(answer, Ok(Common::Apart)));
        match answer {
            Err(error) => {
                result.complete = false;
                result.findings.push(unchecked_finding(a, b, error));
            }
            Ok(Common::Apart | Common::Asked(None, _)) => {}
            Ok(Common::Asked(Some(shared), _)) => {
                let volumes = a.done.as_ref().zip(b.done.as_ref());
                let Some((da, db)) = volumes else { continue };
                let clash = classify(da.volume, db.volume, shared.volume, limit);
                let finding = match clash {
                    Some(Clash::Overlap) if wanted.overlap && shared.depth < REPORT_DEPTH => {
                        result.shallow += 1;
                        continue;
                    }
                    Some(Clash::Overlap) if wanted.overlap => overlap_finding(a, b, shared),
                    Some(Clash::Double) if wanted.double => double_finding(a, b),
                    Some(Clash::Inside { first_is_inside }) if wanted.inside => {
                        if first_is_inside {
                            inside_finding(a, b, a, shared)
                        } else {
                            inside_finding(b, a, a, shared)
                        }
                    }
                    _ => continue,
                };
                result.findings.push(finding);
            }
        }
    }
    result
}

/// What the parts of these pairs share, and how often the kernel was asked. Pairs that look alike where their parts can
/// meet have one answer, moved along: see [`crate::reach`]. But a pair for which the small difference between them could
/// change what is found asks for itself, so nothing hangs on which of them came first.
fn shared_of(
    calls: &[usize],
    pairs: &[(usize, usize, Frame)],
    infos: &[Info],
    own: &HashMap<Key, Aabb>,
    geometry: &Arc<dyn Geometry>,
    limit: f64,
    stop: &AtomicBool,
) -> (Vec<Result<Common, Message>>, usize) {
    let pair = |n: usize| {
        let (i, j, frame) = calls.get(n).and_then(|at| pairs.get(*at))?;
        Some((infos.get(*i)?, infos.get(*j)?, frame))
    };
    let asked = AtomicUsize::new(0);
    let ask = |n: usize| {
        let Some((a, b, frame)) = pair(n) else {
            return Ok(Common::Asked(None, 0.0));
        };
        let (Some(first), Some(second)) = (&a.done, &b.done) else {
            return Ok(Common::Asked(None, 0.0));
        };
        if let Some(bound) = fitted::bound(a, b, frame, geometry.as_ref(), limit, stop) {
            return Ok(Common::Asked(None, bound));
        }
        asked.fetch_add(1, Ordering::Relaxed);
        unless_stopped(stop, || geometry.common(&first.solid, &second.solid, frame))
            .map(|shared| Common::Asked(shared, 0.0))
    };
    let mut alike: HashMap<View, usize> = HashMap::new();
    // Whether the kernel sees that the boxes only touch and looks no further. It measures both in the frame of the first.
    let is_thin = |n: usize| -> Option<bool> {
        let (a, b, frame) = pair(n)?;
        let first = own.get(&a.key)?;
        let solid = &b.done.as_ref()?.solid;
        let second = unless_stopped(stop, || geometry.bounds(solid, frame)).ok()?;
        let shared = first.max.min(second.max) - first.min.max(second.min);
        Some(shared.min_element() <= LEAST_SHARED)
    };
    // The first of each group and how many it has.
    let mut leads: Vec<(usize, usize)> = Vec::new();
    let mut groups: Vec<(usize, DVec3, f64)> = Vec::with_capacity(calls.len());
    for n in 0..calls.len() {
        let seen = pair(n)
            .and_then(|(a, b, frame)| view((a, own.get(&a.key)?), (b, own.get(&b.key)?), frame));
        let next = leads.len();
        let (group, from, margin) = match seen {
            Some(Seen { view, from, margin }) => (*alike.entry(view).or_insert(next), from, margin),
            None => (next, DVec3::ZERO, 0.0),
        };
        match leads.get_mut(group) {
            Some((_, count)) => *count += 1,
            None => leads.push((n, 1)),
        }
        groups.push((group, from, margin));
    }
    let answers = parallel(leads.len(), |at| match leads.get(at) {
        Some((n, count)) => (ask(*n), *count > 1 && is_thin(*n) == Some(false)),
        None => (Ok(Common::Apart), false),
    });
    let said = parallel(calls.len(), |n| {
        let own_answer = || ask(n);
        let group = groups.get(n);
        let group = group.and_then(|own| Some((own, leads.get(own.0)?.0, answers.get(own.0)?)));
        let Some(((_, from, margin), lead, (answer, lead_was_cut))) = group else {
            return own_answer();
        };
        if lead == n {
            return answer.clone();
        }
        // What the kernel cannot do for one it may do for the next.
        let Ok(Common::Asked(shared, bound)) = answer else {
            return own_answer();
        };
        match is_thin(n) {
            Some(true) => return Ok(Common::Asked(None, 0.0)),
            Some(false) if *lead_was_cut => {}
            _ => return own_answer(),
        }
        let start = groups.get(lead).map_or(*from, |(_, start, _)| *start);
        let along = *from - start;
        let moved = shared.map(|shared| Shared {
            bounds: Aabb {
                min: shared.bounds.min + along,
                max: shared.bounds.max + along,
            },
            ..shared
        });
        let moved = Common::Asked(moved, *margin + bound);
        let volumes = pair(n).and_then(|(a, b, _)| Some((a.done.as_ref()?, b.done.as_ref()?)));
        match volumes {
            Some((a, b)) if moved.is_settled(a.volume, b.volume, limit) => Ok(moved),
            _ => own_answer(),
        }
    });
    (said, asked.into_inner())
}

/// Both parts' content and where the second lies in the first, to the last bit.
type Signature = (Key, Key, [u64; 9]);

fn signature(first: &Info, second: &Info, second_in_first: &Frame) -> Signature {
    let place = place_of(second_in_first).map(f64::to_bits);
    (first.key.clone(), second.key.clone(), place)
}

/// The numbers that a frame consists of.
fn place_of(frame: &Frame) -> [f64; 9] {
    let (o, x, y) = (frame.origin(), frame.x(), frame.y());
    [o.x, o.y, o.z, x.x, x.y, x.z, y.x, y.y, y.z]
}

/// That overlaps were left out because nobody can saw them, once for all.
fn shallow_note(count: usize) -> Option<Message> {
    let text = match count {
        0 => return None,
        1 => Message::new(
            "1 overlap of less than 0.05 mm is not listed; the timbers lie against each other.",
            "1 Überschneidung unter 0,05 mm ist nicht aufgeführt; die Hölzer liegen aneinander.",
        ),
        _ => Message::new(
            format!(
                "{count} overlaps of less than 0.05 mm are not listed; the timbers lie against each other."
            ),
            format!(
                "{count} Überschneidungen unter 0,05 mm sind nicht aufgeführt; die Hölzer liegen aneinander."
            ),
        ),
    };
    Some(text)
}

/// The shared body lies in the frame of `a`: its place is given in the world, its size along the
/// axes of `a`.
fn overlap_finding(a: &Info, b: &Info, shared: &Shared) -> Finding {
    let (la, lb) = (a.label(), b.label());
    let volume = volume_words(shared.volume);
    let size = size_words(shared.bounds.size());
    let mut found = Finding::new(
        "overlap",
        Severity::Error,
        Message::new(
            format!(
                "{} and {} overlap: the common body is {}, about {}.",
                la.0, lb.0, volume.0, size.0
            ),
            format!(
                "{} und {} überschneiden sich: Der gemeinsame Körper hat {}, etwa {}.",
                la.1, lb.1, volume.1, size.1
            ),
        ),
    );
    found.elements = vec![a.id.0, b.id.0];
    found.place = Some(a.frame.point_to_world(shared.bounds.centre()));
    found.size = Some(shared.bounds.size());
    found.volume = Some(shared.volume);
    found
}

fn double_finding(a: &Info, b: &Info) -> Finding {
    let (la, lb) = (a.label(), b.label());
    let mut found = Finding::new(
        "double",
        Severity::Error,
        Message::new(
            format!("{} and {} are the same part at the same place.", la.0, lb.0),
            format!("{} und {} sind dasselbe Teil am selben Ort.", la.1, lb.1),
        ),
    );
    found.elements = vec![a.id.0, b.id.0];
    found.place = a.rough.map(|b| b.centre());
    found.size = a.rough.map(|b| b.size());
    found
}

fn inside_finding(inner: &Info, outer: &Info, first: &Info, shared: &Shared) -> Finding {
    let (li, lo) = (inner.label(), outer.label());
    let mut found = Finding::new(
        "inside",
        Severity::Warning,
        Message::new(
            format!("{} lies inside {}.", li.0, lo.0),
            format!("{} liegt in {}.", li.1, lo.1),
        ),
    );
    found.elements = vec![inner.id.0, outer.id.0];
    found.place = Some(first.frame.point_to_world(shared.bounds.centre()));
    found.size = Some(shared.bounds.size());
    found.volume = Some(shared.volume);
    found
}

fn unchecked_finding(a: &Info, b: &Info, reason: &Message) -> Finding {
    let (la, lb) = (a.label(), b.label());
    let mut found = Finding::new(
        "unchecked",
        Severity::Hint,
        Message::new(
            format!("{} and {} could not be compared: {}", la.0, lb.0, reason.en),
            format!(
                "{} und {} ließen sich nicht vergleichen: {}",
                la.1, lb.1, reason.de
            ),
        ),
    );
    found.elements = vec![a.id.0, b.id.0];
    found
}

fn short_finding(info: &Info, length: f64, shortest: f64) -> Finding {
    let l = info.label();
    let mut found = Finding::new(
        "short",
        Severity::Warning,
        Message::new(
            format!(
                "{} is only {} mm long; the limit is {} mm.",
                l.0,
                num(length, 1, false),
                num(shortest, 0, false)
            ),
            format!(
                "{} ist nur {} mm lang; die Grenze liegt bei {} mm.",
                l.1,
                num(length, 1, true),
                num(shortest, 0, true)
            ),
        ),
    );
    found.elements = vec![info.id.0];
    found.place = info.rough.map(|b| b.centre());
    found
}

/// One finding for all parts that lack the same thing.
fn missing_finding(kind: &'static str, ids: Vec<u64>) -> Finding {
    let count = ids.len();
    let message = if kind == "no_name" {
        Message::new(
            format!(
                "{count} {} no name.",
                plural(count, "part has", "parts have")
            ),
            format!(
                "{count} {} keinen Namen.",
                plural(count, "Holz hat", "Hölzer haben")
            ),
        )
    } else {
        Message::new(
            format!(
                "{count} {} no material.",
                plural(count, "part has", "parts have")
            ),
            format!(
                "{count} {} kein Material.",
                plural(count, "Holz hat", "Hölzer haben")
            ),
        )
    };
    let mut found = Finding::new(kind, Severity::Hint, message);
    found.elements = ids;
    found
}

/// Which parts the check had to do without, because their solids did not get ready.
/// What there is to say about how the sheets are fastened. Floors with tongue and groove have free edges on purpose.
fn on_sheathing(
    doc: &Doc,
    scoped: &BTreeSet<u64>,
    boxes: impl Fn(&ElementId) -> Option<Aabb>,
) -> Vec<Finding> {
    let fastening = Fastening::of(doc);
    let is_in_wall = |sheet: &ElementId| {
        let home = fastening.sheets.get(sheet).and_then(|own| own.layer);
        let home = home.and_then(|(id, _)| doc.constructions.iter().find(|own| own.id == id));
        home.is_some_and(|own| matches!(own.recipe, Recipe::Walls(_)))
    };
    let mut findings = Vec::new();
    for summary in fastening.summaries(doc) {
        for remark in summary.remarks {
            let is_meant = remark.sheets.iter().any(|sheet| scoped.contains(&sheet.0))
                && (remark.about != "free" || remark.sheets.iter().all(is_in_wall));
            if !is_meant {
                continue;
            }
            let (title, why) = (&summary.title, &remark.message);
            let message = Message::new(
                format!("{}: {}", title.en, why.en),
                format!("{}: {}", title.de, why.de),
            );
            let mut found = Finding::new("sheathing", Severity::Hint, message);
            let around = remark.sheets.iter().filter_map(&boxes);
            found.place = around.reduce(|a, b| a.union(&b)).map(|own| own.centre());
            found.elements = remark.sheets.iter().map(|sheet| sheet.0).collect();
            findings.push(found);
        }
    }
    findings
}

fn unfinished_finding(infos: &[&Info]) -> Finding {
    let (en, de) = named(infos.iter().map(|info| {
        let name = info.id.with_name(&info.name);
        (name.clone(), name)
    }));
    let mut found = Finding::new(
        "incomplete",
        Severity::Warning,
        Message::new(
            format!("Not checked, because the bodies could not be computed in time: {en}."),
            format!(
                "Nicht geprüft, weil sich die Körper nicht rechtzeitig berechnen ließen: {de}."
            ),
        ),
    );
    found.elements = infos.iter().map(|info| info.id.0).collect();
    found
}

/// How many solids a check beside the caller waits for, and since when none of them got ready.
pub(crate) struct Unfinished {
    count: usize,
    since: Instant,
}

/// The answer of a command that needs the solids while the geometry threads are not reachable.
pub(crate) fn busy() -> CommandError {
    CommandError::Refused(Message::new(
        "The geometry is busy; try again.",
        "Die Geometrie ist beschäftigt; bitte noch einmal versuchen.",
    ))
}

/// Whether an issue says that the timbers of a joint do not touch any more. Bores and fasteners go their own way.
fn is_apart(params: &JointParams, issue: &IssueKind) -> bool {
    matches!(
        issue,
        IssueKind::DoNotMeet
            | IssueKind::NoContact
            | IssueKind::NoOverlap
            | IssueKind::RecessMissesPart
    ) && !matches!(params, JointParams::Fastener(_) | JointParams::Drilling(_))
}

/// What somebody wants to know from a check, besides whether to select it.
#[derive(Debug, Clone, PartialEq)]
struct Question {
    /// Everything if empty.
    chosen: Vec<ElementId>,
    find: BTreeSet<&'static str>,
    limit: f64,
    shortest: f64,
}

impl Question {
    fn read(args: &Args) -> Result<Self, CommandError> {
        let find = match args.choices("find") {
            Some(list) if !list.is_empty() => list.iter().copied().collect(),
            _ => FINDS.iter().map(|c| c.key).collect(),
        };
        let limit = need(args.number("limit"), "limit")?;
        if limit < 0.0 {
            return Err(bad(
                "limit",
                "must not be negative",
                "Kleinste Überschneidung: darf nicht negativ sein",
            ));
        }
        Ok(Self {
            chosen: args.elements("elements").unwrap_or_default().to_vec(),
            find,
            limit,
            shortest: need(args.number("shortest"), "shortest")?,
        })
    }
}

/// What a check found.
struct Found {
    findings: Vec<Finding>,
    /// So many parts were looked at, of so many.
    checked: usize,
    all: usize,
    compared: usize,
    calls: usize,
    shallow: usize,
    complete: bool,
}

type Item = (ElementId, Key, Arc<Part>, Option<Arc<Evaluated>>);

/// A check with all it reads: one state of the drawing and its solids.
struct Job {
    question: Question,
    doc: Arc<Doc>,
    plan: Arc<Plan>,
    items: Vec<Item>,
    notes: Vec<EvaluationNote>,
    /// Their solids are not built yet.
    unfinished: BTreeSet<ElementId>,
    geometry: Arc<dyn Geometry>,
    known: Arc<Mutex<Known>>,
    stop: Arc<AtomicBool>,
}

/// A check that goes on beside the caller. It stops when it is dropped.
pub(crate) struct Beside {
    question: Question,
    /// The state of the drawing it is about, see [`Session::generation`].
    generation: u64,
    stop: Arc<AtomicBool>,
    /// None once it is asked for its answer.
    work: Option<JoinHandle<Option<Found>>>,
}

impl Drop for Beside {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

impl Job {
    fn is_stopped(&self) -> bool {
        self.stop.load(Ordering::Relaxed)
    }

    /// None if it was stopped.
    fn run(&self) -> Option<Found> {
        if self.is_stopped() {
            return None;
        }
        let Question {
            chosen,
            find,
            limit,
            shortest,
        } = &self.question;
        let (doc, geometry, stop) = (&self.doc, &self.geometry, &self.stop);
        let wanted = Wanted {
            overlap: find.contains("overlap"),
            double: find.contains("double"),
            inside: find.contains("inside"),
        };
        let bought = doc.bought();
        let mut infos: Vec<Info> = Vec::new();
        for (id, key, part, done) in &self.items {
            let Some(element) = doc.model.element(*id) else {
                continue;
            };
            if !doc.is_built(*id, &bought) {
                continue;
            }
            let rough = done.as_ref().and_then(|d| rough_box(d, &element.frame));
            let length = matches!(part.kind, Kind::Beam { .. }).then(|| part.gross_length());
            infos.push(Info {
                id: *id,
                frame: element.frame,
                name: element.attributes.name.clone(),
                material: element.attributes.material.clone(),
                key: key.clone(),
                part: Arc::clone(part),
                length,
                done: done.clone(),
                rough,
            });
        }
        let in_scope: Vec<bool> = infos
            .iter()
            .map(|info| chosen.is_empty() || chosen.contains(&info.id))
            .collect();
        let scoped_ids: BTreeSet<u64> = infos
            .iter()
            .zip(&in_scope)
            .filter(|(_, yes)| **yes)
            .map(|(info, _)| info.id.0)
            .collect();
        let at: HashMap<u64, usize> = infos
            .iter()
            .enumerate()
            .map(|(i, info)| (info.id.0, i))
            .collect();

        let clashes = {
            // One check after the other: the next one waits here until one that was stopped has ended.
            let mut known = self.known.lock().unwrap_or_else(PoisonError::into_inner);
            if self.is_stopped() {
                return None;
            }
            find_clashes(
                &infos, &in_scope, wanted, geometry, *limit, &mut known, stop,
            )
        };
        let mut findings = clashes.findings;
        let missing = infos
            .iter()
            .filter(|info| self.unfinished.contains(&info.id));
        let missing: Vec<&Info> = missing.collect();
        if !missing.is_empty() {
            findings.push(unfinished_finding(&missing));
        }

        if find.contains("joint") || find.contains("unfit") {
            let rows_by_rule = doc.element_screws.by_rule();
            for (joint, misfit) in doc.model.misfits() {
                let joint_id = &joint.id;
                let kinds = self
                    .plan
                    .issues
                    .get(joint_id)
                    .map_or(&[][..], Vec::as_slice);
                if kinds.is_empty() && misfit.is_none() {
                    continue;
                }
                let elements: Vec<u64> = joint.elements().iter().map(|e| e.0).collect();
                if !elements.iter().any(|e| scoped_ids.contains(e)) {
                    continue;
                }
                let boxes: Vec<Aabb> = elements
                    .iter()
                    .filter_map(|e| at.get(e).and_then(|i| infos.get(*i)))
                    .filter_map(|info| info.rough)
                    .collect();
                let place = boxes
                    .iter()
                    .copied()
                    .reduce(|a, b| a.union(&b))
                    .map(|b| b.centre());
                let mut tell = |key: &'static str, severity: Severity, why: Message| {
                    if !find.contains(key) {
                        return;
                    }
                    let mut found = Finding::new(
                        key,
                        severity,
                        Message::new(
                            format!("Joint {joint_id}: {}", why.en),
                            format!("Verbindung {joint_id}: {}", why.de),
                        ),
                    );
                    found.elements = elements.clone();
                    found.joint = Some(joint_id.0);
                    found.place = place;
                    findings.push(found);
                };
                if let Some(why) = &misfit {
                    tell("unfit", Severity::Warning, unfit(&doc.model, why));
                }
                for kind in kinds {
                    if misfit.is_some() && matches!(kind, IssueKind::DepthLimitExceeded { .. }) {
                        // Too deep is told already.
                        continue;
                    }
                    if matches!(kind, IssueKind::ThreadTooShort { .. })
                        && rows_by_rule.contains(joint_id)
                    {
                        // One finding of `element_screws` is about all of them.
                        continue;
                    }
                    let is_apart = is_apart(&joint.params, kind);
                    // The note that a command gives for it is a hint as well.
                    // Steel that is missing is more than that.
                    let is_past = matches!(
                        kind,
                        IssueKind::PlateLeavesSlot { .. }
                            | IssueKind::FastenersPassPlate { .. }
                            | IssueKind::ShortTenon
                    );
                    let is_hint = kind.is_advice() && !is_past;
                    // One that misses its own timber holds nothing there.
                    let severity = if matches!(
                        kind,
                        IssueKind::FastenerMisses(_) | IssueKind::SawnOff { .. }
                    ) {
                        Severity::Error
                    } else if is_hint {
                        Severity::Hint
                    } else {
                        Severity::Warning
                    };
                    let key = if is_apart { "unfit" } else { "joint" };
                    let mut why = told(&doc.model, &joint.elements(), kind);
                    if let IssueKind::ThreadTooShort {
                        holds: Some(holds), ..
                    } = kind
                        && let JointParams::Fastener(row) = &joint.params
                    {
                        let length = holds.length;
                        let diameter = holds.diameter;
                        let mut en = format!("change {joint_id} length={length}");
                        let mut de = format!("ändern {joint_id} länge={length}");
                        if diameter != row.parts.diameter {
                            en.push_str(&format!(" diameter={diameter}"));
                            de.push_str(&format!(" durchmesser={diameter}"));
                        }
                        why.en.push_str(&format!(". {en}"));
                        why.de.push_str(&format!(". {de}"));
                    }
                    tell(key, severity, why);
                }
            }
        }
        if find.contains("joint") {
            let found = unbored(
                &self.plan.fasteners,
                &infos,
                &in_scope,
                &doc.model,
                geometry,
                *limit,
                stop,
            );
            // A stair is fitted into the opening when the hangers of the floor are there, and an edge joist lies flat
            // against the inside of a wall: what is beside their sheets gives way by their 2 mm. One that stands in the
            // timbers themselves is found with these, and flanges that are turned out are found in a wall.
            let (mut stairs, mut hung) = (HashSet::new(), HashSet::new());
            let mut walls = HashSet::new();
            for construction in doc.constructions.iter() {
                match &construction.recipe {
                    Recipe::Stair(_) => {
                        stairs.extend(construction.part_keys().map(|(_, id)| id.0));
                    }
                    Recipe::Walls(_) => {
                        walls.extend(construction.part_keys().map(|(_, id)| id.0));
                    }
                    Recipe::Floor(_) => hung.extend(construction.joints().map(|id| id.0)),
                    _ => {}
                }
            }
            let is_fitted = |found: &Finding| {
                let joint = found.joint.filter(|id| hung.contains(id));
                let joint = joint.and_then(|id| doc.model.joint(JointId(id)));
                let is_inside = |joint: &Joint| matches!(&joint.params, JointParams::Hanger(hanger) if hanger.is_inside);
                let timber = found.elements.first();
                joint.zip(timber).is_some_and(|(joint, id)| {
                    stairs.contains(id) || walls.contains(id) && is_inside(joint)
                })
            };
            // A row that a rule sets keeps clear of all other timbers by itself.
            let by_rule = doc.element_screws.by_rule();
            let is_by_rule = |found: &Finding| {
                let joint = found.joint.map(JointId);
                joint.is_some_and(|joint| by_rule.contains(&joint))
            };
            let found = found.into_iter();
            findings.extend(found.filter(|found| !is_fitted(found) && !is_by_rule(found)));
            let is_in_scope = |id| scoped_ids.contains(&id);
            findings.extend(passed_by(doc, is_in_scope));
            findings.extend(edge_check::findings(doc, is_in_scope));
            findings.extend(refastening::left_out(doc, is_in_scope));
        }
        if find.contains("room_gaps") {
            findings.extend(crate::rooms::findings(doc, |id| scoped_ids.contains(&id)));
        }
        if find.contains("element_screws") {
            findings.extend(screw_remarks::check(doc, |id| scoped_ids.contains(&id)));
        }
        if find.contains("build") {
            for note in self
                .notes
                .iter()
                .filter(|n| scoped_ids.contains(&n.element))
            {
                let mut found = Finding::new("build", Severity::Error, note.message.clone());
                found.elements = vec![note.element];
                found.joint = note.joint;
                found.place = at
                    .get(&note.element)
                    .and_then(|i| infos.get(*i))
                    .map(|info| info.rough.map_or(info.frame.origin(), |b| b.centre()));
                findings.push(found);
            }
        }
        if self.is_stopped() {
            return None;
        }
        if find.contains("apart") {
            findings.extend(severed(&infos, &in_scope, &doc.model, geometry));
        }
        if find.contains("short") {
            for (info, yes) in infos.iter().zip(&in_scope) {
                if let (true, Some(length)) = (*yes, info.length)
                    && length < *shortest
                {
                    findings.push(short_finding(info, length, *shortest));
                }
            }
        }
        if self.is_stopped() {
            return None;
        }
        if find.contains("headroom") {
            let stairs = doc.constructions.iter().filter_map(|c| match &c.recipe {
                Recipe::Stair(stair) => {
                    Some((stair.as_ref(), c.part_keys().map(|(_, id)| id).collect()))
                }
                _ => None,
            });
            let is_meant = |id: ElementId| chosen.is_empty() || chosen.contains(&id);
            findings.extend(low_places(
                &stairs.collect::<Vec<_>>(),
                &infos,
                is_meant,
                geometry,
            ));
        }
        if self.is_stopped() {
            return None;
        }
        if find.contains("opening") {
            let is_meant = |id: ElementId| chosen.is_empty() || chosen.contains(&id);
            findings.extend(doorways::findings(
                &doc.constructions,
                &infos,
                &bought,
                is_meant,
            ));
        }
        if find.contains("through") {
            let walls = doc.constructions.iter().filter_map(|c| match &c.recipe {
                Recipe::Walls(walls) => Some((walls, c.parts().collect())),
                _ => None,
            });
            let is_meant = |id: ElementId| chosen.is_empty() || chosen.contains(&id);
            findings.extend(coming_out(
                &doc.constructions.plans(),
                &walls.collect::<Vec<_>>(),
                &infos,
                is_meant,
                geometry,
            ));
        }
        if find.contains("above") || find.contains("storey_lap") {
            let walls = doc.constructions.iter().filter_map(|c| match &c.recipe {
                Recipe::Walls(_) => Some(c.parts()),
                _ => None,
            });
            let walls: Vec<(u32, ElementId)> = walls.flatten().collect();
            let plans = doc.constructions.plans();
            let is_meant = |id: ElementId| chosen.is_empty() || chosen.contains(&id);
            if find.contains("above") {
                if let Some(message) = crate::floor_limits::conflict(&plans, &[])
                    .or_else(|| crate::floor_limits::loaded(doc))
                {
                    findings.push(Finding::new("above", Severity::Warning, message));
                }
                let floors = doc
                    .constructions
                    .iter()
                    .filter_map(|own| match &own.recipe {
                        Recipe::Floor(floor) => {
                            let mut parts = own.parts();
                            (chosen.is_empty() || parts.any(|(_, id)| is_meant(id)))
                                .then_some(floor)
                        }
                        _ => None,
                    });
                findings.extend(
                    floors
                        .filter_map(|floor| crate::floor_rules::too_much_between(floor))
                        .map(|message| Finding::new("above", Severity::Warning, message)),
                );
                let edges = crate::floor_edge::sloping_edges(&plans, |wall| {
                    walls.iter().any(|(w, id)| *w == wall && is_meant(*id))
                });
                findings.extend(
                    edges
                        .into_iter()
                        .map(|message| Finding::new("above", Severity::Warning, message)),
                );
                findings.extend(aloft::findings(&plans, &walls, is_meant));
                let parts = doc.constructions.iter().flat_map(|own| own.part_keys());
                let plates = parts.filter(|(key, _)| key.contains("top-plate"));
                let plates: BTreeSet<ElementId> = plates.map(|(_, part)| part).collect();
                let cut = |id: ElementId| {
                    let info = infos.get(*at.get(&id.0)?)?;
                    (!info.part.cuts.is_empty()).then_some((info, geometry.as_ref()))
                };
                findings.extend(resting::findings(
                    doc, &plans, &walls, &plates, cut, is_meant,
                ));
                let roofs = doc.constructions.iter();
                let roofs = roofs.filter(|c| matches!(c.recipe, Recipe::Roof(_)));
                let roofs: Vec<(&str, ElementId)> = roofs.flat_map(|c| c.part_keys()).collect();
                findings.extend(bearing::findings(&plans, &roofs, &walls, &infos, is_meant));
            }
            if find.contains("storey_lap") {
                findings.extend(storey_lap::findings(&plans, &walls, is_meant));
            }
        }
        if find.contains("sheathing") {
            let boxes = |id: &ElementId| infos.get(*at.get(&id.0)?)?.rough;
            findings.extend(on_sheathing(doc, &scoped_ids, boxes));
        }
        if find.contains("attributes") {
            let scoped = infos.iter().zip(&in_scope).filter(|(_, yes)| **yes);
            let mut nameless = Vec::new();
            let mut plain = Vec::new();
            for (info, _) in scoped {
                if info.name.trim().is_empty() {
                    nameless.push(info.id.0);
                }
                if info.material.trim().is_empty() {
                    plain.push(info.id.0);
                }
            }
            if !nameless.is_empty() {
                findings.push(missing_finding("no_name", nameless));
            }
            if !plain.is_empty() {
                findings.push(missing_finding("no_material", plain));
            }
        }

        stairwell::ways_out(&self.doc, &mut findings);
        let order = |kind: &str| {
            [
                "overlap",
                "double",
                "inside",
                "build",
                "apart",
                "unfit",
                "joint",
                "headroom",
                "opening",
                "through",
                "above",
                "storey_lap",
                "short",
                "sheathing",
                "unchecked",
                "incomplete",
                "no_name",
                "no_material",
            ]
            .iter()
            .position(|k| *k == kind)
            .unwrap_or(usize::MAX)
        };
        findings.sort_by(|a, b| {
            (a.severity, order(a.kind), &a.elements, a.joint).cmp(&(
                b.severity,
                order(b.kind),
                &b.elements,
                b.joint,
            ))
        });

        if self.is_stopped() {
            return None;
        }
        Some(Found {
            findings,
            checked: scoped_ids.len(),
            all: infos.len(),
            compared: clashes.compared,
            calls: clashes.calls,
            shallow: clashes.shallow,
            complete: clashes.complete && missing.is_empty(),
        })
    }
}

impl Session {
    /// The check of the drawing as it is, with the solids that are there.
    fn check_job(&self, question: Question) -> Option<Job> {
        let (plan, items, unfinished, geometry) = self
            .with_engine(|engine| {
                let plan = engine.plan().cloned()?;
                let items = plan.parts.iter().map(|planned| {
                    (
                        planned.id,
                        planned.key.clone(),
                        Arc::clone(&planned.part),
                        engine.evaluated(&planned.key).cloned(),
                    )
                });
                let items: Vec<Item> = items.collect();
                let unfinished = engine.unfinished().unwrap_or_default();
                let unfinished = unfinished.into_iter().collect();
                Some((plan, items, unfinished, Arc::clone(engine.geometry())))
            })
            .flatten()?;
        let stop: Arc<AtomicBool> = Arc::default();
        let geometry = Arc::new(Stoppable {
            inner: geometry,
            stop: Arc::clone(&stop),
        });
        Some(Job {
            question,
            doc: self.history.snapshot().after_snapshot(),
            plan,
            items,
            notes: self.evaluation_notes(),
            unfinished,
            geometry,
            known: Arc::clone(&self.known_clashes),
            stop,
        })
    }

    /// Whether the solids that are still missing have had their time.
    fn is_stuck(&mut self) -> bool {
        let Some(open) = self.with_engine(|engine| engine.unfinished()).flatten() else {
            return false;
        };
        let count = open.len();
        let before = self.unfinished.take().filter(|own| own.count == count);
        let own = before.unwrap_or_else(|| Unfinished {
            count,
            since: Instant::now(),
        });
        let is_over = own.since.elapsed() >= PATIENCE;
        self.unfinished = Some(own);
        is_over
    }

    /// Lets `model.check` go on beside the caller, see [`frato_command::CommandHost::prepare`]. There is one at
    /// a time. Another question or another state of the drawing stops it and starts anew.
    pub(crate) fn prepare_check(&mut self, args: &Args) -> bool {
        let Ok(question) = Question::read(args) else {
            self.beside = None;
            return false;
        };
        let generation = self.generation;
        let is_meant = |own: &Beside| own.generation == generation && own.question == question;
        if let Some(own) = self.beside.as_ref().filter(|own| is_meant(own)) {
            return own.work.as_ref().is_some_and(|work| !work.is_finished());
        }
        self.beside = None;
        if !self.with_engine(Engine::is_worked_out).unwrap_or(false) && !self.is_stuck() {
            return true;
        }
        self.unfinished = None;
        let Some(job) = self.check_job(question.clone()) else {
            return false;
        };
        let stop = Arc::clone(&job.stop);
        let name = "frato-check".to_owned();
        // Without a thread the command does it all by itself.
        let Ok(work) = thread::Builder::new().name(name).spawn(move || job.run()) else {
            return false;
        };
        self.beside = Some(Beside {
            question,
            generation,
            stop,
            work: Some(work),
        });
        true
    }

    /// The answer of the check beside the caller if it is about this, else of one that is made now.
    fn check(&mut self, question: Question) -> Result<Found, CommandError> {
        let beside = self.beside.take();
        let beside =
            beside.filter(|own| own.generation == self.generation && own.question == question);
        let prepared = beside.and_then(|mut own| own.work.take()?.join().ok()?);
        if let Some(found) = prepared {
            return Ok(found);
        }
        self.with_engine(Engine::wait_for_parts);
        let job = self.check_job(question).ok_or_else(busy)?;
        job.run().ok_or_else(busy)
    }

    fn model_check(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let select = args.flag("select") == Some(true);
        let found = self.check(Question::read(args)?)?;
        let findings = found.findings;

        let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
        for finding in &findings {
            *counts.entry(finding.severity.key()).or_default() += 1;
        }
        let count = |key: &str| counts.get(key).copied().unwrap_or(0);
        let checked = found.checked;
        let left_out = found.all.saturating_sub(checked);
        let value = json!({
            "checked": checked,
            "left_out": left_out,
            "compared": found.compared,
            "kernel_calls": found.calls,
            "shallow": found.shallow,
            "complete": found.complete,
            "counts": {"error": count("error"), "warning": count("warning"), "hint": count("hint")},
            "findings": findings.iter().map(Finding::json).collect::<Vec<_>>(),
        });
        let summary = if findings.is_empty() {
            Message::new("Nothing found.", "Nichts gefunden.")
        } else {
            Message::new(
                format!(
                    "{} {}, {} {}, {} {}.",
                    count("error"),
                    plural(count("error"), "error", "errors"),
                    count("warning"),
                    plural(count("warning"), "warning", "warnings"),
                    count("hint"),
                    plural(count("hint"), "hint", "hints")
                ),
                format!(
                    "{} {}, {} {}, {} {}.",
                    count("error"),
                    plural(count("error"), "Fehler", "Fehler"),
                    count("warning"),
                    plural(count("warning"), "Warnung", "Warnungen"),
                    count("hint"),
                    plural(count("hint"), "Hinweis", "Hinweise")
                ),
            )
        };
        let mut notes = vec![summary];
        if left_out > 0 {
            let all = found.all;
            notes.push(Message::new(
                format!("Only what is chosen was checked: {checked} of {all} parts. The others were not."),
                format!("Nur das Gewählte ist geprüft: {checked} von {all} Teilen. Die übrigen nicht."),
            ));
        }
        let doc = self.history.state();
        let tied = doc.model.joints().filter(|j| j.tied()).map(|j| j.id);
        for id in crate::constructions::edges(doc, tied, true, None).keys() {
            notes.push(Message::new(
                format!("Joint {id}: its stop is missing."),
                format!("Verbindung {id}: Der Anschlag fehlt."),
            ));
        }
        notes.extend(shallow_note(found.shallow));
        let mut outcome = Outcome {
            value,
            notes,
            ..Outcome::default()
        };

        if select {
            let next: BTreeSet<ElementId> = findings
                .iter()
                .flat_map(|f| f.elements.iter())
                .map(|id| ElementId(*id))
                .filter(|id| self.history.state().contains(*id))
                .collect();
            if next != *self.selection {
                outcome.changed = next
                    .symmetric_difference(&self.selection)
                    .map(|id| ObjectRef::Element(id.0))
                    .collect();
                self.selection.start_with(next);
                self.selection_changed();
            }
        }
        Ok(outcome)
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::indexing_slicing)]
pub(crate) mod tests {
    use super::*;

    fn cube(x: f64, y: f64, z: f64, side: f64) -> Aabb {
        Aabb {
            min: DVec3::new(x, y, z),
            max: DVec3::new(x + side, y + side, z + side),
        }
    }

    /// The body of a timber of 2 m never gets ready, the others at once.
    pub(crate) struct Stuck;

    impl Geometry for Stuck {
        fn evaluate(&self, part: &Part) -> Result<Evaluated, GeometryError> {
            while part.gross_length() > 1500.0 {
                thread::park();
            }
            Ok(Evaluated {
                solid: Solid::new(()),
                volume: 1.0,
                mesh: Arc::default(),
            })
        }

        fn step(&self, _: &StepHead<'_>, _: &[StepItem<'_>]) -> Result<String, GeometryError> {
            Err(GeometryError::new("not here"))
        }
    }

    #[test]
    fn a_body_that_never_gets_ready_is_named_and_holds_nothing_up() {
        use frato_command::CommandHost;

        let mut session = Session::with_workers(Arc::new(Stuck), 2);
        for (y, length) in [(0, 1000), (500, 2000)] {
            let beam =
                json!({"start": [0, y, 0], "end": [length, y, 0], "width": 100, "height": 100});
            session.execute("beam.create", &beam).unwrap();
        }
        let begun = Instant::now();
        while session.prepare("model.check", &json!({})) {
            assert!(begun.elapsed() < Duration::from_secs(30));
            // As if it had waited its time, once the other one is there.
            if let Some(open) = session.unfinished.as_mut().filter(|own| own.count == 1) {
                open.since = open.since.checked_sub(PATIENCE).unwrap();
            }
            thread::sleep(Duration::from_millis(5));
        }
        let found = session.execute("model.check", &json!({})).unwrap().value;
        assert_eq!(found["complete"], false);
        let findings = found["findings"].as_array().unwrap().iter();
        let mut named = findings.filter(|one| one["kind"] == "incomplete");
        assert_eq!(named.next().unwrap()["elements"], json!([2]));
        assert_eq!(named.next(), None);
    }

    #[test]
    fn the_oldest_answers_go_first_and_those_just_needed_stay() {
        // (how many may stay, which are left of those last needed in the checks 1, 2, 2, 3 and 4)
        for (most, left) in [
            (5, vec![1, 2, 2, 3, 4]),
            (4, vec![2, 2, 3, 4]),
            // Of one age all go.
            (3, vec![3, 4]),
            (0, vec![4]),
        ] {
            let checks = [1, 2, 2, 3, 4].into_iter().enumerate();
            let mut kept: HashMap<usize, (u64, ())> = checks.map(|(k, c)| (k, (c, ()))).collect();
            forget_oldest(&mut kept, 4, most);
            let mut found: Vec<u64> = kept.values().map(|(check, ())| *check).collect();
            found.sort_unstable();
            assert_eq!(found, left, "{most}");
        }
    }

    #[test]
    fn the_sweep_finds_what_a_pair_by_pair_search_finds_and_leaves_touching_boxes_out() {
        // A row of cubes of side 10 with their corners 8 apart along X (each overlaps the next by
        // 2), a cube that touches the first one by a face, a cube far away, and one inside another
        // along Y and Z only.
        let mut boxes: Vec<(usize, Aabb)> = (0..6)
            .map(|i| (i, cube(8.0 * i as f64, 0.0, 0.0, 10.0)))
            .collect();
        boxes.push((6, cube(0.0, 10.0, 0.0, 10.0))); // touches 0 along a face: no pair
        boxes.push((7, cube(500.0, 500.0, 500.0, 10.0))); // alone
        boxes.push((8, cube(8.0, 2.0, 2.0, 3.0))); // inside 0 and 1
        let (pairs, cut) = candidate_pairs(&boxes, |_, _| true, 1000);
        assert!(!cut);
        let brute = {
            let mut all = Vec::new();
            for (i, (_, a)) in boxes.iter().enumerate() {
                for (j, (_, b)) in boxes.iter().enumerate().skip(i + 1) {
                    let shared = a.max.min(b.max) - a.min.max(b.min);
                    if shared.min_element() > LEAST_SHARED {
                        all.push((i, j));
                    }
                }
            }
            all
        };
        assert_eq!(pairs, brute);
        // Row neighbours (0,1) (1,2) (2,3) (3,4) (4,5), and the small cube with 0 and 1.
        assert_eq!(pairs.len(), 5 + 2);
        let (limited, cut) = candidate_pairs(&boxes, |_, _| true, 3);
        assert!(cut);
        assert_eq!(limited.len(), 3);
    }

    /// A beam 100 x 100 that rises at 45 degrees from the origin. Its underside goes through
    /// (100, y, 100), which is the upper edge of a cube of 100 that begins at x = 100. Around both in
    /// the world the boxes overlap in all cases.
    #[test]
    fn boxes_that_lie_askew_meet_where_they_share_more_than_a_touch() {
        let rising = |origin| Frame::new(origin, DVec3::new(1.0, 0.0, 1.0), DVec3::Y).unwrap();
        let level = |x, y| Frame::new(DVec3::new(x, y, 0.0), DVec3::X, DVec3::Y).unwrap();
        let beam = Aabb::around([DVec3::ZERO, DVec3::new(1000.0, 100.0, 100.0)]).unwrap();
        let block = cube(0.0, 0.0, 0.0, 100.0);
        let along = DVec3::new(-1.0, 0.0, 1.0).normalize();
        for (other, around, meets) in [
            (level(100.0, 0.0), block, false),
            (level(99.9, 0.0), block, true),
            (level(50.0, 100.0), block, false),
            (level(50.0, 99.9), block, true),
            // Another one on top of it.
            (rising(along * 100.0), beam, false),
            (rising(along * 99.9), beam, true),
        ] {
            let (first, second) = ((&rising(DVec3::ZERO), &beam), (&other, &around));
            assert_eq!(boxes_meet(first, second), meets, "{other:?}");
            assert_eq!(boxes_meet(second, first), meets, "{other:?}");
        }
    }

    #[test]
    fn a_common_volume_is_told_by_its_share_of_the_two_parts() {
        let limit = 1.0;
        // Two beams 100 x 100 x 1000 crossing in a square of 100 x 100 x 100: 1e6 shared.
        // A part of 3e6 inside one of 8e6. Equal parts of 1e7 whose shared volume is all of it.
        let cases = [
            (1e7, 1e7, 1e6, Some(Clash::Overlap)),
            (
                3e6,
                8e6,
                3e6,
                Some(Clash::Inside {
                    first_is_inside: true,
                }),
            ),
            (
                8e6,
                3e6,
                3e6,
                Some(Clash::Inside {
                    first_is_inside: false,
                }),
            ),
            (1e7, 1e7, 1e7, Some(Clash::Double)),
            // The shared volume is a hair below the parts' volume: still the same part.
            (1e7, 1e7, 1e7 * (1.0 - 1e-6), Some(Clash::Double)),
            // Not above the limit: 0.5 mm3 against 1 mm3.
            (1e7, 1e7, 0.5, None),
            // Not a number: nothing is claimed.
            (1e7, 1e7, f64::NAN, None),
        ];
        for (first, second, shared, want) in cases {
            assert_eq!(classify(first, second, shared, limit), want, "{shared}");
        }
    }

    #[test]
    fn numbers_are_written_with_a_comma_in_german() {
        assert_eq!(num(12.345, 1, false), "12.3");
        assert_eq!(num(12.345, 1, true), "12,3");
        assert_eq!(volume_words(250.0).1, "250,0 mm³");
        assert_eq!(volume_words(120_000.0).0, "120.0 cm³");
        assert_eq!(volume_words(2_500_000.0).0, "2.50 dm³");
    }
}
