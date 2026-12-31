//! Wooden pegs through the tenons of the chosen timbers. The rules are in `docs/specs/fasteners.md`.

use std::collections::{BTreeMap, BTreeSet};

use frato_command::{
    Choice, CommandError, CommandGroup, CommandSpec, Fallback, Language, Message, Outcome,
    ParamKind, plural,
};
use frato_geom::DVec3;
use frato_timber::fastener::place;
use frato_timber::{
    ElementId, Fastener, FastenerGroup, FastenerKind, FastenerParts, Joint, JointId, JointParams,
    Model, Placement, Shaft, TenonFlat,
};
use serde_json::json;

use crate::braces::{listed, mm};
use crate::commands::{model_error, refused};
use crate::constructions::Construction;
use crate::doc::Doc;
use crate::fasteners::length;
use crate::fit::names;
use crate::modules::Module;
use crate::params::{Args, need};
use crate::recipe::Recipe;
use crate::session::Session;
use crate::specs::{choice, p, spec, t};
use crate::timberwall_build::{beam_of, has_wood};

pub(crate) static MODULE: Module = Module {
    specs: SPECS,
    run: |session, id, args| match id {
        "joint.pegs" => session.joint_pegs(args),
        _ => Err(CommandError::Unknown(id.to_owned())),
    },
    available: |session, _, _| session.need_elements(),
};

/// The usual diameter of a wooden peg, also in timber-framed walls.
pub(crate) const PEG: f64 = 20.0;
/// That of a peg in a tenon which has no room for one of [`PEG`], if nobody named a diameter.
pub(crate) const THINNER_PEG: f64 = 16.0;
/// How far the axis of a peg stays away from the edges of the timbers and of the tenon, in diameters.
const WOOD: f64 = 1.5;
/// The least and the usual distance of the axes of two pegs, in diameters.
const LEAST_APART: f64 = 2.0;
const APART: f64 = 4.0;
const EPS: f64 = 1e-6;

static KINDS: [Choice; 2] = [
    Choice {
        also: &["dowel"],
        ..choice("peg", "Wooden peg", "Holznagel")
    },
    choice("bore", "Only the hole", "Nur die Bohrung"),
];

static SPECS: &[CommandSpec] = &[spec(
    "joint.pegs",
    t("pegs", "vernageln"),
    t("Peg the tenons", "Zapfen vernageln"),
    t(
        "Puts wooden pegs, or only the holes for them, through every tenon between the chosen timbers, across the mortise. A peg goes aside where another one or the edge of a timber is in its way. Empty holes take pegs of their own size. Tenons that have pegs already are left alone.",
        "Setzt Holznägel oder nur die Bohrungen dafür durch jeden Zapfen zwischen den gewählten Hölzern, quer durch das Zapfenloch. Ist ein anderer Nagel oder der Rand eines Holzes im Weg, weicht der Nagel aus. Leere Bohrungen erhalten passende Holznägel. Wo schon einer sitzt, bleibt es dabei.",
    ),
    CommandGroup::Joint,
    None,
    &[
        p(
            "elements",
            "Elements (all with their tenons)",
            "Hölzer (alle mit ihren Zapfen)",
            ParamKind::Elements,
            Fallback::Optional,
        ),
        p(
            "count",
            "Number in each tenon",
            "Anzahl je Zapfen",
            ParamKind::Count,
            Fallback::Number(1.0),
        ),
        p(
            "diameter",
            "Diameter (otherwise the workshop setting; the usual 20 can go down to 16)",
            "Durchmesser (sonst die Einstellung; die üblichen 20 können auf 16 zurückgehen)",
            ParamKind::Length,
            Fallback::Optional,
        ),
        length(
            "spacing",
            "Distance (as the tenon allows if left out)",
            "Abstand (ohne Angabe, wie es der Zapfen erlaubt)",
        ),
        p(
            "kind",
            "Kind",
            "Art",
            ParamKind::Choice(&KINDS),
            Fallback::Text("peg"),
        ),
    ],
)];

/// What the user wants in each tenon.
#[derive(Clone)]
struct Wanted {
    count: u32,
    spacing: Option<f64>,
    parts: FastenerParts,
}

impl Wanted {
    /// The least that this tenon has to measure for these pegs: the larger one of its thickness and its width, and its length.
    /// Where a heel comes in, the size is the one square to its timber.
    fn least(&self, flat: &TenonFlat) -> (f64, f64) {
        let size = self.parts.diameter;
        let gaps = f64::from(self.count.saturating_sub(1));
        let spacing = self.spacing.unwrap_or(LEAST_APART * size);
        let broad = if flat.slope == 0.0 {
            2.0 * WOOD * size + gaps * spacing
        } else {
            let (sin, cos) = (flat.sin(), flat.slope.abs() * flat.sin());
            (WOOD * size * (1.0 + sin + cos) + gaps * spacing * sin - EPS).ceil()
        };
        (broad, 2.0 * WOOD * size)
    }
}

/// Why a tenon gets no peg.
#[derive(Clone, Copy, PartialEq)]
enum Without {
    Pegged,
    /// The tenon is too small for so many of this size. It would have to be so broad and so long.
    Narrow(f64, f64),
    /// Too little wood around them, or another peg.
    Room,
    /// A third timber is in the way.
    Blocked,
    /// The flat sides of the tenon lie across the other timber: a peg would go along that one, from end to end.
    Along,
    /// The same, and the other two sides of the tenon do not face across it either.
    Askew,
}

/// A stretch of a round fastener that is there already.
struct Pin {
    from: DVec3,
    to: DVec3,
    diameter: f64,
}

/// The least distance of two stretches: those of their ends, or where both come closest between them.
fn apart(a: &Pin, b: &Pin) -> f64 {
    let to_point = |pin: &Pin, point: DVec3| {
        let way = pin.to - pin.from;
        let at = (point - pin.from).dot(way) / way.length_squared().max(EPS);
        (pin.from + way * at.clamp(0.0, 1.0)).distance(point)
    };
    let ends = [
        to_point(a, b.from),
        to_point(a, b.to),
        to_point(b, a.from),
        to_point(b, a.to),
    ];
    let least = ends.into_iter().fold(f64::MAX, f64::min);
    let (own, other, by) = (a.to - a.from, b.to - b.from, b.from - a.from);
    let normal = own.cross(other);
    let size = normal.length_squared();
    if size < EPS {
        return least;
    }
    let at = [other, own].map(|way| by.cross(way).dot(normal) / size);
    let is_between = at.iter().all(|at| (0.0..=1.0).contains(at));
    if is_between {
        by.dot(normal).abs() / size.sqrt()
    } else {
        least
    }
}

/// Where pegs stand best so deep in a tenon, along its width towards the side to which its heel comes in, and how far their
/// axes may go to both sides of that, if they stay `wood` away from both edges. The tenon is `breadth` wide at its shoulder,
/// and its heel comes in by `slope` for each millimetre of depth: positive or negative as the width counts.
pub(crate) fn room((breadth, slope): (f64, f64), deep: f64, wood: f64) -> (f64, f64) {
    if slope == 0.0 {
        return (0.0, breadth / 2.0 - wood);
    }
    let (comes_in, heel) = (deep * slope.abs(), wood * slope.hypot(1.0));
    (
        slope.signum() * (comes_in + heel - wood) / 2.0,
        (breadth - comes_in - heel - wood) / 2.0,
    )
}

/// The pegs for one tenon, with the room they take.
fn pegged(
    model: &Model,
    joint: &Joint,
    wanted: &Wanted,
    pins: &[Pin],
) -> Result<(Fastener, Vec<Pin>), Without> {
    let whole = model.united(joint);
    let JointParams::Tenon(tenon) = &joint.params else {
        return Err(Without::Room);
    };
    let (Some(at), Some(guest), Some(host)) = (
        whole.tenon_place(tenon),
        whole.element(tenon.guest),
        whole.element(tenon.host),
    ) else {
        return Err(Without::Room);
    };
    let built = whole.built_tenon(tenon);
    let foot = guest.frame.point_to_world(at.foot);
    let flat = TenonFlat::of(&at, guest.frame.vector_to_local(host.frame.x()));
    let [way, across, along] =
        [at.way, flat.normal, flat.row].map(|way| guest.frame.vector_to_world(way));
    // The same side is the head of all pegs that run alike.
    let is_back = across.to_array().into_iter().find(|c| c.abs() > 0.5) < Some(0.0);
    let axis = if is_back { -across } else { across };
    let is_along = |way: DVec3| way.dot(host.frame.x()).abs() > 0.5;
    if is_along(axis) {
        let is_askew = is_along(along);
        return Err(if is_askew {
            Without::Askew
        } else {
            Without::Along
        });
    }

    let size = wanted.parts.diameter;
    let wood = WOOD * size;
    let gaps = f64::from(wanted.count.saturating_sub(1));
    // How deep, where the middle of the row is there, how far it may go aside, and the distance of the pegs.
    let rows = |deep: f64| {
        let (middle, reach) = room((flat.breadth, flat.slope), deep, wood);
        let usual = (APART * size).min(2.0 * reach / gaps.max(1.0));
        let spacing = wanted.spacing.unwrap_or(usual);
        let slack = reach - spacing * gaps / 2.0;
        let is_tight = gaps > 0.0 && spacing < LEAST_APART * size - EPS;
        (slack >= -EPS && !is_tight).then_some((deep, middle, slack, spacing))
    };
    let deep = [built.length / 2.0, wood, built.length - wood];
    let rows: Vec<_> = deep.into_iter().filter_map(rows).collect();
    if rows.is_empty() || built.length < 2.0 * wood - EPS {
        let (broad, long) = wanted.least(&flat);
        return Err(Without::Narrow(broad, long));
    }
    // How far the host goes to either side, and a little more, so that the pegs begin outside of it.
    let corners = |size: DVec3| {
        let ends = [0.0, 1.0];
        let of = move |x| ends.map(move |y| ends.map(move |z| DVec3::new(x, y, z) * size));
        ends.map(of).into_iter().flatten().flatten()
    };
    let (long, wide, high) = beam_of(host).ok_or(Without::Room)?;
    let sides = corners(DVec3::new(long, wide, high));
    let (low, top) = sides
        .map(|corner| (host.frame.point_to_world(corner) - foot).dot(axis))
        .fold((f64::MAX, f64::MIN), |(low, top), at| {
            (low.min(at), top.max(at))
        });

    // In the middle if there is wood, else aside in steps of half a peg.
    let steps = (1..=20).map(|step| size / 2.0 * f64::from(step));
    let asides = [0.0].into_iter().chain(steps.flat_map(|by| [by, -by]));
    let places = asides.flat_map(|aside: f64| {
        let rows = rows
            .iter()
            .filter(move |(_, _, slack, _)| aside == 0.0 || aside.abs() <= slack + EPS);
        rows.map(move |(deep, middle, _, spacing)| {
            let at = foot + way * *deep + along * (middle + aside);
            (at, *spacing)
        })
    });
    let ids = joint.elements();
    let mut why = Without::Room;
    for (middle, spacing) in places {
        let first = middle - along * (spacing * gaps / 2.0);
        let each = (0..wanted.count).map(|i| first + along * (spacing * f64::from(i)));
        let own: Vec<Pin> = each
            .clone()
            .map(|at| Pin {
                from: at + axis * low,
                to: at + axis * top,
                diameter: size,
            })
            .collect();
        let has_room = each.clone().all(|at| {
            has_wood(guest, at, axis, wood, false) && has_wood(host, at, axis, wood, true)
        }) && own.iter().all(|own| {
            let mut near = pins.iter();
            near.all(|pin| apart(own, pin) >= size.midpoint(pin.diameter) + size - EPS)
        });
        if !has_room {
            continue;
        }
        let at = Placement {
            start: first + axis * (low - size),
            direction: axis,
            reach: Some(top - low + 2.0 * size),
            along: Some(along),
            across: None,
            count: wanted.count,
            spacing: Some(spacing.max(size)),
            rows: 1,
            row_spacing: None,
            slot: None,
        };
        // Whatever else lies inside of the host would have to be bored as well. What only touches it from outside is not met.
        let inside = Placement {
            start: first + axis * low,
            reach: Some(top - low),
            ..at
        };
        let through = place(model, &wanted.parts, &inside, None);
        let is_other = |id: &ElementId| !ids.contains(id);
        match through {
            Ok(found) if found.elements.iter().any(is_other) => why = Without::Blocked,
            Ok(_) => {
                if let Ok(found) = place(model, &wanted.parts, &at, Some(&ids))
                    && found.elements.len() > 1
                {
                    return Ok((found, own));
                }
            }
            Err(_) => {}
        }
    }
    Err(why)
}

/// That so many tenons got thinner pegs than usual, or holes for them.
pub(crate) fn thinner_note(n: usize) -> Message {
    Message::new(
        format!(
            "{n} {} no room for {PEG} mm, there it is {THINNER_PEG} mm.",
            plural(n, "tenon has", "tenons have")
        ),
        format!("In {n} Zapfen ist für {PEG} mm kein Platz, dort sind es {THINNER_PEG} mm."),
    )
}

/// The tenons between these timbers, or all those of a single one.
fn tenons<'a>(model: &'a Model, ids: &'a [ElementId]) -> impl Iterator<Item = &'a Joint> {
    model.joints().filter(move |joint| {
        let own = joint.elements();
        let is_chosen = |id: &ElementId| ids.contains(id);
        joint.enabled
            && matches!(joint.params, JointParams::Tenon(_))
            && if ids.len() == 1 {
                own.iter().any(is_chosen)
            } else {
                own.iter().all(is_chosen)
            }
    })
}

/// Why some tenons got no pegs, one message for each reason.
fn reasons(model: &Model, left_out: &[(Without, Vec<ElementId>)], wanted: &Wanted) -> Vec<Message> {
    let size = wanted.parts.diameter;
    // Those that say so for the tenon that needs most.
    let least = left_out.iter().filter_map(|(why, _)| match why {
        Without::Narrow(broad, long) => Some((*broad, *long)),
        _ => None,
    });
    let (broad, long) = least.fold((0.0, 0.0), |most: (f64, f64), own| {
        (most.0.max(own.0), most.1.max(own.1))
    });
    let [least_en, least_de] = [Language::English, Language::German]
        .map(|language| (mm(broad, language), mm(long, language)));
    let say = |why: Without| {
        let of = left_out
            .iter()
            .filter(|(own, _)| std::mem::discriminant(own) == std::mem::discriminant(&why));
        let of: Vec<String> = of.map(|(_, ids)| names(model, ids)).collect();
        let n = of.len();
        let [en, de] = [("more", Language::English), ("weitere", Language::German)]
            .map(|(more, language)| (listed(&of, more), mm(size, language)));
        let tenons = (
            plural(n, "1 tenon", "tenons"),
            plural(n, "1 Zapfen", "Zapfen"),
        );
        let count = if n == 1 {
            String::new()
        } else {
            format!("{n} ")
        };
        let ((of_en, en), (of_de, de)) = (en, de);
        (n > 0).then(|| match why {
            Without::Pegged => Message::new(
                format!("{count}{} had pegs already: {of_en}", tenons.0),
                format!("{count}{} schon vernagelt: {of_de}", tenons.1),
            ),
            Without::Narrow(..) => Message::new(
                format!("{count}{} too small for pegs of {en} mm like that: {of_en}. Thinner or fewer pegs help, or a larger tenon: the larger one of its thickness and width at least {} mm, its length at least {} mm.", tenons.0, least_en.0, least_en.1),
                format!("{count}{} zu klein für solche Nägel von {de} mm: {of_de}. Dünnere oder weniger Nägel helfen, oder ein größerer Zapfen: das größere Maß von Dicke und Breite mindestens {} mm, die Länge mindestens {} mm.", tenons.1, least_de.0, least_de.1),
            ),
            Without::Room => Message::new(
                format!("{count}{} without pegs, because less wood than their own diameter would stay around them: {of_en}", tenons.0),
                format!("{count}{} ohne Nagel, weil um ihn herum weniger Holz bliebe, als er dick ist: {of_de}", tenons.1),
            ),
            Without::Blocked => Message::new(
                format!("{count}{} without pegs, because another timber is in the way: {of_en}", tenons.0),
                format!("{count}{} ohne Nagel, weil ein anderes Holz im Weg ist: {of_de}", tenons.1),
            ),
            Without::Along => Message::new(
                format!("{count}{} without pegs, because they would run along the timber with the mortise: {of_en}. Exchange the thickness and the width of the tenon in its properties, such as thickness 90 and width 40 instead of 40 and 90. The timber has to be wide enough for it.", tenons.0),
                format!("{count}{} ohne Nagel, weil er längs durch das Holz mit dem Zapfenloch liefe: {of_de}. Vertausche in den Eigenschaften des Zapfens Dicke und Breite, etwa Dicke 90 und Breite 40 statt 40 und 90. Das Holz muss dafür breit genug sein.", tenons.1),
            ),
            Without::Askew => Message::new(
                format!("{count}{} without pegs, because they would run slanting along the timber with the mortise: {of_en}. Turn the timber with the tenon about its own axis until its sides lie along and across the other one.", tenons.0),
                format!("{count}{} ohne Nagel, weil er schräg durch das Holz mit dem Zapfenloch liefe: {of_de}. Drehe das Holz mit dem Zapfen um die eigene Achse, bis seine Seiten längs und quer zum anderen liegen.", tenons.1),
            ),
        })
    };
    let all = [
        Without::Pegged,
        Without::Narrow(0.0, 0.0),
        Without::Room,
        Without::Blocked,
        Without::Along,
        Without::Askew,
    ];
    all.into_iter().filter_map(say).collect()
}

impl From<&Shaft> for Pin {
    fn from(shaft: &Shaft) -> Self {
        Self {
            from: shaft.frame.origin(),
            to: shaft.frame.origin() + shaft.frame.z() * shaft.length,
            diameter: shaft.diameter,
        }
    }
}

/// One existing row. Never convert an entire field if some lines miss the tenon.
struct Empty {
    id: JointId,
    row: Fastener,
    count: usize,
    partial: bool,
}

fn empty_holes(model: &Model, groups: &[FastenerGroup]) -> BTreeMap<JointId, Vec<Empty>> {
    let mut holes: BTreeMap<JointId, Vec<Empty>> = BTreeMap::new();
    for group in groups {
        let Some(tenon) = group.shafts.iter().find_map(|s| s.tenon) else {
            continue;
        };
        let Some(JointParams::Fastener(row)) = model.joint(group.joint).map(|j| &j.params) else {
            continue;
        };
        if row.parts.kind != FastenerKind::Bore
            || row.parts.hole() <= 0.0
            || row.parts.slot.is_some()
        {
            continue;
        }
        let count = group
            .shafts
            .iter()
            .filter(|s| s.tenon == Some(tenon))
            .count();
        let partial = count != group.shafts.len()
            || usize::try_from(row.axes.count.saturating_mul(row.axes.rows)).ok() != Some(count);
        let mut row = Fastener::clone(row);
        row.parts.kind = FastenerKind::Peg;
        row.parts.diameter = row.parts.hole();
        holes.entry(tenon).or_default().push(Empty {
            id: group.joint,
            row,
            count,
            partial,
        });
    }
    for (tenon, id, row) in model.peg_drillings() {
        holes.entry(tenon).or_default().push(Empty {
            id,
            row,
            count: 1,
            partial: false,
        });
    }
    holes
}

impl Empty {
    /// Only automatic filling is limited to the largest usual peg. A larger bore
    /// may have been intended for something quite different.
    fn warning(&self) -> Option<Message> {
        let id = self.id.0;
        let size = self.row.parts.diameter;
        if self.partial {
            Some(Message::new(
                format!(
                    "Joint #{id}: only part of the row of holes crosses the tenon. Check the spacing before filling it."
                ),
                format!(
                    "Verbindung #{id}: Nur ein Teil der Bohrreihe trifft den Zapfen. Vor dem Vernageln den Abstand prüfen."
                ),
            ))
        } else if size > PEG {
            Some(Message::new(
                format!(
                    "Joint #{id}: holes of {} mm stay empty; wooden pegs up to {PEG} mm fit automatically.",
                    mm(size, Language::English)
                ),
                format!(
                    "Verbindung #{id}: Bohrungen von {} mm bleiben leer. Automatisch gesetzt werden Holznägel bis {PEG} mm.",
                    mm(size, Language::German)
                ),
            ))
        } else {
            None
        }
    }
}

pub(crate) fn missing(model: &Model, groups: &[FastenerGroup]) -> Vec<Message> {
    let mut notes = Vec::new();
    let mut n = 0;
    for hole in empty_holes(model, groups).into_values().flatten() {
        if let Some(note) = hole.warning() {
            notes.push(note);
        } else {
            n += hole.count;
        }
    }
    if n > 0 {
        notes.push(Message::new(
            format!("{n} {} across tenons without wooden pegs; select the timbers and use `pegs` to fill them.", plural(n, "hole", "holes")),
            format!("{n} {} quer durch Zapfen ohne Holznägel; Hölzer wählen und mit „vernageln“ füllen.", plural(n, "Bohrung", "Bohrungen")),
        ));
    }
    notes
}

/// Count once per actual diameter, even if the request was for another size.
#[derive(Default)]
struct Sizes(BTreeMap<u64, usize>);

impl Sizes {
    fn add(&mut self, diameter: f64, count: usize) {
        *self.0.entry(diameter.to_bits()).or_default() += count;
    }

    fn say(&self, notes: &mut Vec<Message>, filling: bool, asked: Option<f64>) {
        for (&bits, &count) in &self.0 {
            let diameter = f64::from_bits(bits);
            let [en, de] = [Language::English, Language::German].map(|lang| mm(diameter, lang));
            let (mut en, mut de) = if filling {
                (
                    format!(
                        "Filled {count} existing {} with wooden pegs of {en} mm",
                        plural(count, "hole", "holes")
                    ),
                    format!(
                        "{count} vorhandene {} mit Holznägeln von {de} mm gefüllt",
                        plural(count, "Bohrung", "Bohrungen")
                    ),
                )
            } else {
                (
                    format!(
                        "Kept {count} existing {} of {en} mm",
                        plural(count, "wooden peg", "wooden pegs")
                    ),
                    format!(
                        "{count} {} von {de} mm beibehalten",
                        plural(count, "vorhandenen Holznagel", "vorhandene Holznägel")
                    ),
                )
            };
            if let Some(size) = asked.filter(|size| (*size - diameter).abs() > EPS) {
                en.push_str(&format!(
                    ", not the requested {} mm",
                    mm(size, Language::English)
                ));
                de.push_str(&format!(
                    ", nicht die angegebenen {} mm",
                    mm(size, Language::German)
                ));
            }
            notes.push(Message::new(format!("{en}."), format!("{de}.")));
        }
    }
}

fn fill(
    model: &mut Model,
    holes: Vec<Empty>,
    asked: Option<f64>,
    outcome: &mut Outcome,
) -> Result<Vec<u64>, CommandError> {
    let mut filled = Vec::new();
    let mut sizes = Sizes::default();
    for hole in holes {
        if let Some(note) = hole.warning() {
            outcome.notes.push(note);
            continue;
        }
        sizes.add(hole.row.parts.diameter, hole.count);
        model
            .replace_joint(hole.id, JointParams::Fastener(Box::new(hole.row)))
            .map_err(model_error)?;
        filled.push(hole.id.0);
    }
    sizes.say(&mut outcome.notes, true, asked);
    Ok(filled)
}

pub(crate) fn fill_wall(
    model: &mut Model,
    ids: &BTreeSet<JointId>,
    asked: f64,
    outcome: &mut Outcome,
) -> Result<(), CommandError> {
    let groups = model.fasteners();
    let mut held = BTreeSet::new();
    let mut kept = Sizes::default();
    for group in &groups {
        for shaft in &group.shafts {
            if shaft.kind == FastenerKind::Peg
                && let Some(id) = shaft.tenon.filter(|id| ids.contains(id))
            {
                held.insert(id);
                if !ids.contains(&group.joint) {
                    kept.add(shaft.diameter, 1);
                }
            }
        }
    }
    kept.say(&mut outcome.notes, false, Some(asked));
    let holes = empty_holes(model, &groups)
        .into_iter()
        .filter(|(tenon, _)| ids.contains(tenon) && !held.contains(tenon))
        .flat_map(|(_, holes)| holes)
        .collect();
    fill(model, holes, Some(asked), outcome)?;
    Ok(())
}

/// Switching tenons off can replace one by a trim under the very same number.
fn tenon_gone(before: &Model, model: &Model, id: JointId) -> bool {
    if matches!(
        model.joint(id).map(|j| &j.params),
        Some(JointParams::Tenon(_))
    ) {
        return false;
    }
    let Some(joint) = before.joint(id) else {
        return false;
    };
    let JointParams::Tenon(old) = &joint.params else {
        return false;
    };
    if model.element(old.guest).is_none() || model.element(old.host).is_none() {
        return true;
    }
    if model
        .joints()
        .any(|j| j.enabled && model.same_tenon(joint, j))
    {
        return false;
    }
    // Ripping a post can dissolve the joint into its individual cuts.
    // Compare the new recess with the old mortise, as the saw made it.
    let kept: Vec<_> = model
        .joints()
        .filter(|j| {
            matches!(&j.params, JointParams::Recess(r) if r.element == old.host)
                && j.enabled
                && before.joint(j.id).is_none()
        })
        .collect();
    if kept.is_empty() {
        return true;
    }
    let Ok(part) = before.part(old.host) else {
        return false;
    };
    let mut cuts = crate::splitting::cuts_of(&part, id)
        .filter_map(|cut| crate::taking::own_cut(&cut, old.host));
    !cuts.any(|cut| kept.iter().any(|j| j.params == cut))
}

/// The old shafts decide: after a rebuild the joint can be gone before the brace,
/// and even a single remaining purlin would still take the entire row.
fn goes_with_tenons(row: &FastenerGroup, before: &Model, model: &Model) -> bool {
    !row.shafts.is_empty()
        && row.shafts.iter().all(|shaft| {
            matches!(shaft.kind, FastenerKind::Peg | FastenerKind::Bore)
                && shaft.tenon.is_some_and(|id| tenon_gone(before, model, id))
        })
}

pub(crate) fn release(
    before: &Model,
    model: &mut Model,
    notes: &mut Vec<Message>,
    receipts: &mut crate::commands::Receipts,
) -> Result<(), CommandError> {
    if !before
        .joints()
        .any(|j| matches!(j.params, JointParams::Tenon(_)) && tenon_gone(before, model, j.id))
    {
        return Ok(());
    }
    let (mut count, mut empty) = (0, 0);
    for row in before.fasteners() {
        if !goes_with_tenons(&row, before, model) {
            continue;
        }
        if model.joint(row.joint).is_some() {
            // A rebuild can replace a tenon with an equivalent one under a new number.
            if model
                .fastener_group(row.joint)
                .is_some_and(|now| now.shafts.iter().any(|s| s.tenon.is_some()))
            {
                continue;
            }
            model.remove_joint(row.joint).map_err(model_error)?;
            receipts.retire(row.joint);
        }
        if row
            .shafts
            .first()
            .is_some_and(|s| s.kind == FastenerKind::Bore)
        {
            empty += row.shafts.len();
        } else {
            count += row.shafts.len();
        }
    }
    if empty > 0 {
        notes.push(Message::new(
            format!(
                "{empty} {} removed with the tenons.",
                plural(empty, "empty peg hole", "empty peg holes")
            ),
            format!(
                "{empty} {} mit den Zapfen entfernt.",
                plural(empty, "leere Holznagelbohrung", "leere Holznagelbohrungen")
            ),
        ));
    }
    if count > 0 {
        notes.push(Message::new(
            format!(
                "{count} {} removed with the tenons.",
                plural(count, "wooden peg", "wooden pegs")
            ),
            format!(
                "{count} {} mit den Zapfen entfernt.",
                plural(count, "Holznagel", "Holznägel")
            ),
        ));
    }
    Ok(())
}

/// As at crossings, compare timbers doing the same work, not the numbers of their bays.
/// A brace in a post and a post in a plate need not be pegged alike.
fn pair<'a>(model: &'a Model, joint: &Joint) -> Option<(&'a str, &'a str)> {
    let JointParams::Tenon(t) = &joint.params else {
        return None;
    };
    let name = |id| model.element(id).map(|part| part.attributes.name.as_str());
    Some((name(t.guest)?, name(t.host)?))
}

/// Changing the number of bays can give the last rail a new number at the
/// very same mortise. Identify that seat in the post's frame, not in the world.
fn seat(model: &Model, joint: &Joint) -> Option<(ElementId, u8, [i64; 3])> {
    let JointParams::Tenon(t) = &joint.params else {
        return None;
    };
    let foot = model.tenon_place(t)?.foot;
    let world = model.element(t.guest)?.frame.point_to_world(foot);
    let at = model.element(t.host)?.frame.point_to_local(world);
    Some((
        t.host,
        t.host_face as u8,
        at.to_array().map(|mm| (mm * 100.0).round() as i64),
    ))
}

/// A regular row, not a field, a damaged row or several different fasteners.
fn pattern(model: &Model, group: &FastenerGroup) -> Option<Wanted> {
    let first = group.shafts.first()?;
    let JointParams::Fastener(row) = &model.joint(group.joint)?.params else {
        return None;
    };
    let count = row.axes.count;
    if row.axes.rows != 1
        || usize::try_from(count).ok()? != group.shafts.len()
        || !group
            .shafts
            .iter()
            .all(|shaft| shaft.kind == FastenerKind::Peg && shaft.tenon == first.tenon)
    {
        return None;
    }
    Some(Wanted {
        parts: FastenerParts {
            length: row.parts.length,
            ..FastenerParts::new(FastenerKind::Peg, first.diameter)
        },
        count,
        spacing: (count > 1).then(|| row.axes.step.length()),
    })
}

fn same(a: &Wanted, b: &Wanted) -> bool {
    a.count == b.count
        && a.parts.diameter == b.parts.diameter
        && a.parts.length == b.parts.length
        && (a.spacing.unwrap_or_default() - b.spacing.unwrap_or_default()).abs() < EPS
}

/// Only new tenons can inherit a row. A missing row on an old tenon is a decision, not a gap to mend.
pub(crate) fn peg_new<'a>(
    was: &Model,
    before: impl Iterator<Item = &'a Construction>,
    doc: &mut Doc,
    notes: &mut Vec<Message>,
) -> Result<(), CommandError> {
    let mut fresh = Vec::new();
    for old in before {
        if !matches!(
            old.recipe,
            Recipe::Canopy(_) | Recipe::Timberwall(_) | Recipe::Floor(_)
        ) {
            continue;
        }
        let Some(now) = doc.constructions.iter().find(|c| c.id == old.id) else {
            continue;
        };
        let ids = now
            .joints()
            .filter(|id| {
                let is_tenon = |j: &Joint| j.enabled && matches!(j.params, JointParams::Tenon(_));
                doc.model.joint(*id).is_some_and(is_tenon) && !was.joint(*id).is_some_and(is_tenon)
            })
            .collect::<Vec<_>>();
        if !ids.is_empty() {
            fresh.push((old, ids));
        }
    }
    if fresh.is_empty() {
        return Ok(());
    }

    // A wall's own pins follow its recipe, including a change to pins=0.
    // Only a row put in by hand is a pattern to copy beyond what the recipe makes.
    let made: BTreeSet<_> = fresh.iter().flat_map(|(old, _)| old.joints()).collect();
    let mut rows = BTreeMap::new();
    let mut leaving = BTreeSet::new();
    for group in was.fasteners() {
        if goes_with_tenons(&group, was, &doc.model) {
            leaving.insert(group.joint);
        }
        if made.contains(&group.joint) {
            continue;
        }
        let Some(id) = group.shafts.first().and_then(|shaft| shaft.tenon) else {
            continue;
        };
        rows.entry(id)
            .and_modify(|row| *row = None)
            .or_insert_with(|| pattern(was, &group));
    }
    let model = doc.model_with_roles();
    let groups = model.fasteners();
    let shafts = groups
        .iter()
        .filter(|g| !leaving.contains(&g.joint) || g.shafts.iter().any(|s| s.tenon.is_some()))
        .flat_map(|group| &group.shafts);
    let mut there: BTreeMap<JointId, usize> = BTreeMap::new();
    for shaft in shafts.clone() {
        if let Some(id) = shaft.tenon {
            *there.entry(id).or_default() += usize::from(shaft.kind == FastenerKind::Peg);
        }
    }
    let mut pins: Vec<Pin> = shafts.map(Pin::from).collect();
    let mut total = 0_usize;
    let mut bare = Vec::new();
    for (old, ids) in fresh {
        let mut rules = BTreeMap::new();
        let mut seats = BTreeMap::new();
        for joint in old
            .joints()
            .filter_map(|id| was.joint(id))
            .filter(|j| j.enabled)
        {
            let Some(key) = pair(was, joint) else {
                continue;
            };
            let row = rows.get(&joint.id).and_then(Option::as_ref);
            if matches!(old.recipe, Recipe::Timberwall(_))
                && tenon_gone(was, &model, joint.id)
                && let Some(place) = seat(was, joint)
            {
                seats.insert((key, place), row);
            }
            let rule = rules.entry(key).or_insert(row);
            if !rule.zip(row).is_some_and(|(a, b)| same(a, b)) {
                *rule = None;
            }
        }
        for joint in ids.iter().filter_map(|id| model.joint(*id)) {
            if let Some(count) = there.get(&joint.id) {
                if *count > 0 {
                    total += *count;
                } else {
                    bare.push(names(&model, &joint.elements()));
                }
                continue;
            }
            let Some(key) = pair(&model, joint) else {
                continue;
            };
            // A replacement in the same mortise follows its own predecessor.
            // A genuinely new mortise needs a uniform pattern throughout.
            let previous = (!seats.is_empty())
                .then(|| seat(&model, joint))
                .flatten()
                .and_then(|place| seats.remove(&(key, place)));
            let Some(wanted) = previous.or_else(|| rules.get(&key).copied()).flatten() else {
                bare.push(names(&model, &joint.elements()));
                continue;
            };
            match pegged(&model, joint, wanted, &pins) {
                Ok((row, own)) => {
                    doc.model
                        .add_joint(JointParams::Fastener(Box::new(row)))
                        .map_err(model_error)?;
                    total += own.len();
                    pins.extend(own);
                }
                Err(why) => {
                    bare.push(names(&model, &joint.elements()));
                    notes.extend(reasons(&model, &[(why, joint.elements())], wanted));
                }
            }
        }
    }
    if !bare.is_empty() {
        let n = bare.len();
        notes.push(Message::new(
            format!(
                "{n} new {} without wooden pegs: {}. Select the timbers and use `joint.pegs`.",
                plural(n, "tenon", "tenons"),
                listed(&bare, "more")
            ),
            format!(
                "{n} {} ohne Holznägel: {}. Hölzer wählen und „vernageln“ (joint.pegs).",
                plural(n, "neuer Zapfen", "neue Zapfen"),
                listed(&bare, "weitere")
            ),
        ));
    }
    if total > 0 {
        notes.push(Message::new(
            format!(
                "{total} {} in the new tenons.",
                plural(total, "wooden peg", "wooden pegs")
            ),
            format!(
                "{total} {} in den neuen Zapfen.",
                plural(total, "Holznagel", "Holznägel")
            ),
        ));
    }
    Ok(())
}

impl Session {
    fn joint_pegs(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let mut ids = need(args.elements("elements"), "elements")?.to_vec();
        ids.sort();
        ids.dedup();
        let kind = match args.choice("kind") {
            Some("bore") => FastenerKind::Bore,
            _ => FastenerKind::Peg,
        };
        let count = args.count("count").unwrap_or(1);
        let of_size = |size| Wanted {
            count: u32::try_from(count).unwrap_or(u32::MAX),
            spacing: args.number("spacing"),
            parts: FastenerParts::new(kind, size),
        };
        let named = args.number("diameter");
        let usual = self.usual::<crate::UsualTenons>().diameter;
        let first = of_size(named.unwrap_or(usual));
        let thinner = (named.is_none() && usual == PEG).then(|| of_size(THINNER_PEG));
        // What is refused is refused for the thinnest.
        let wanted = thinner.as_ref().unwrap_or(&first).clone();
        let least = LEAST_APART * wanted.parts.diameter;
        if wanted.count > 1 && wanted.spacing.is_some_and(|spacing| spacing < least - EPS) {
            return Err(CommandError::Refused(Message::new(
                format!(
                    "pegs like that need a `spacing` of at least {} mm from middle to middle",
                    mm(least, Language::English)
                ),
                format!(
                    "Solche Nägel brauchen von Mitte zu Mitte mindestens {} mm („spacing“)",
                    mm(least, Language::German)
                ),
            )));
        }
        self.edit(
            Message::new("Peg the tenons", "Zapfen vernageln"),
            None,
            move |doc, outcome| {
                let model = doc.model_with_roles();
                let groups = model.fasteners();
                let shafts = groups.iter().flat_map(|group| &group.shafts);
                let there: Vec<&Vec<ElementId>> =
                    shafts.clone().map(|shaft| &shaft.elements).collect();
                let mut pins: Vec<Pin> = shafts.map(Pin::from).collect();
                let mut holes = empty_holes(&model, &groups);
                let mut to_fill = Vec::new();
                let mut unfilled = 0;
                let mut set = Vec::new();
                let mut left_out = Vec::new();
                let mut in_thinner = 0;
                for joint in tenons(&model, &ids) {
                    if kind == FastenerKind::Peg && let Some(empty) = holes.remove(&joint.id) {
                        if empty.iter().all(|hole| hole.partial || hole.row.parts.diameter > PEG) {
                            unfilled += 1;
                        }
                        to_fill.extend(empty);
                        continue;
                    }
                    let own = joint.elements();
                    let has_one = |timbers: &&Vec<ElementId>| {
                        own.iter().filter(|id| timbers.contains(id)).count() > 1
                    };
                    let found = if there.iter().any(has_one) {
                        Err(Without::Pegged)
                    } else {
                        let found = pegged(&model, joint, &first, &pins);
                        match (&found, &thinner) {
                            (Err(Without::Narrow(..) | Without::Room), Some(thinner)) => {
                                let found = pegged(&model, joint, thinner, &pins);
                                in_thinner += usize::from(found.is_ok());
                                found
                            }
                            _ => found,
                        }
                    };
                    match found {
                        Ok((fastener, own)) => {
                            pins.extend(own);
                            set.push(fastener);
                        }
                        Err(why) => left_out.push((why, own)),
                    }
                }
                let mut joints = fill(&mut doc.model, to_fill, named, outcome)?;
                if set.is_empty() && left_out.is_empty() && joints.is_empty() && outcome.notes.is_empty() {
                    return Err(refused(
                        "There is no tenon between these timbers. `joint.tenon` makes one; where timbers cross, `fastener.crossings` sets pegs.",
                        "Zwischen diesen Hölzern ist kein Zapfen. „zapfen“ macht einen; wo sich Hölzer kreuzen, setzt „verschrauben“ Holznägel.",
                    ));
                }
                let reasons = reasons(&model, &left_out, &wanted);
                if set.is_empty() && joints.is_empty() {
                    let list = |pick: fn(&Message) -> &String| {
                        let all: Vec<&str> = outcome.notes.iter().chain(&reasons).map(|m| pick(m).as_str()).collect();
                        all.join(". ")
                    };
                    return Err(refused(list(|m| &m.en), list(|m| &m.de)));
                }
                let n = set.len();
                let pegs = n * usize::try_from(wanted.count).unwrap_or(1);
                let [what_en, what_de] = match kind {
                    FastenerKind::Bore => [
                        plural(pegs, "hole", "holes"),
                        plural(pegs, "Bohrung", "Bohrungen"),
                    ],
                    _ => [
                        plural(pegs, "peg", "pegs"),
                        plural(pegs, "Holznagel", "Holznägel"),
                    ],
                };
                if n > 0 {
                    outcome.notes.push(Message::new(
                        format!(
                            "{pegs} {what_en} in {n} {}",
                            plural(n, "tenon", "tenons")
                        ),
                        format!("{pegs} {what_de} in {n} Zapfen"),
                    ));
                }
                if in_thinner > 0 {
                    outcome.notes.push(thinner_note(in_thinner));
                }
                outcome.notes.extend(reasons);
                for fastener in set {
                    let params = JointParams::Fastener(Box::new(fastener));
                    joints.push(doc.model.add_joint(params).map_err(model_error)?.0);
                }
                outcome.value = json!({"joints": joints, "left_out": left_out.len() + unfilled});
                Ok(())
            },
        )
    }
}
