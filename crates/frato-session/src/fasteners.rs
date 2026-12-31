//! Bolts, screws, dowels, threaded rods and bores: the command that makes them and their values for
//! `joint.edit`. The behaviour is in `docs/specs/fasteners.md`.

use std::collections::BTreeSet;

use frato_command::{
    Choice, CommandError, CommandGroup, CommandSpec, Fallback, Language, Message, Outcome,
    ParamKind, ParamSpec, Text, number,
};
use frato_geom::Frame;
use frato_timber::fastener::{place, place_anew, refit, refit_with_shafts};
use frato_timber::{
    Axes, ElementId, Fastener, FastenerKind, FastenerParts, JointId, JointParams, Model,
    ModelError, Placement, Plate, ScrewHead, Shaft, Sink, Slot, SlotIn, Washers,
};
use serde_json::{Map, Value, json};

use crate::commands::{model_error, nothing_selected};
use crate::fit::names;
use crate::joints::{Described, changed_number, said};
use crate::modules::Module;
use crate::params::{Args, bad, need};
use crate::references::{TIED, Ties};
use crate::session::Session;
use crate::specs::{PRESET, choice, p, spec, t};

pub(crate) static MODULE: Module = Module {
    specs: SPECS,
    run: |session, id, args| match id {
        "fastener.create" => session.fastener_create(args),
        "list.hardware" => session.list_hardware(args),
        _ => Err(CommandError::Unknown(id.to_owned())),
    },
    available: |session, _, _| session.need_elements(),
};

pub(crate) static KINDS: [Choice; 6] = [
    choice("bolt", "Bolt with nut", "Bolzen mit Mutter"),
    Choice {
        also: &["Screw", "Schraube"],
        ..choice("screw", "Timber screw", "Holzschraube")
    },
    choice("dowel", "Dowel", "Stabdübel"),
    choice("peg", "Wooden peg", "Holznagel"),
    choice("rod", "Threaded rod", "Gewindestange"),
    choice("bore", "Only the hole", "Nur die Bohrung"),
];

pub(crate) static SCREW_HEADS: [Choice; 2] = [
    choice("countersunk", "Countersunk head", "Senkkopf"),
    choice("flange", "Wide flange head", "Tellerkopf"),
];

pub(crate) static WASHERS: [Choice; 4] = [
    choice("both", "On both sides", "Auf beiden Seiten"),
    choice("head", "Below the head", "Unter dem Kopf"),
    choice("nut", "Below the nut", "Unter der Mutter"),
    choice("none", "None", "Keine"),
];

static SLOTTED: [Choice; 4] = [
    choice("all", "In every timber", "In jedem Holz"),
    choice(
        "head",
        "In the first timber, at the head",
        "Im ersten Holz, am Kopf",
    ),
    choice(
        "nut",
        "In the last timber, at the nut",
        "Im letzten Holz, an der Mutter",
    ),
    choice(
        "middle",
        "In the timbers between",
        "In den Hölzern dazwischen",
    ),
];

/// A length that follows by itself if it is left out.
pub(crate) const fn length(name: &'static str, en: &'static str, de: &'static str) -> ParamSpec {
    p(name, en, de, ParamKind::Length, Fallback::Optional)
}

pub(crate) const fn depth(name: &'static str, en: &'static str, de: &'static str) -> ParamSpec {
    p(name, en, de, ParamKind::Length, Fallback::Number(0.0))
}

const fn count(name: &'static str, en: &'static str, de: &'static str) -> ParamSpec {
    p(name, en, de, ParamKind::Count, Fallback::Number(1.0))
}

static SPECS: &[CommandSpec] = &[
    spec(
        "fastener.create",
        t("fastener", "bolzen"),
        t("Bolt, screw, dowel", "Bolzen, Schraube, Stabdübel"),
        t(
            "Puts a bolt, screw, dowel, wooden peg, threaded rod or only a hole through every timber on a line, or a whole row of them.",
            "Setzt Bolzen, Schraube, Stabdübel, Holznagel, Gewindestange oder nur eine Bohrung durch alle Hölzer auf einer Linie, auch als ganze Reihe.",
        ),
        CommandGroup::Joint,
        None,
        &[
            p(
                "start",
                "First point, on the side of the head",
                "Erster Punkt, auf der Kopfseite",
                ParamKind::Point,
                Fallback::Required,
            ),
            p(
                "end",
                "Second point (or give a direction)",
                "Zweiter Punkt (oder eine Richtung angeben)",
                ParamKind::Point,
                Fallback::Optional,
            ),
            p(
                "direction",
                "Direction (instead of the second point)",
                "Richtung (statt des zweiten Punkts)",
                ParamKind::Direction,
                Fallback::Optional,
            ),
            p(
                "kind",
                "Kind",
                "Art",
                ParamKind::Choice(&KINDS),
                Fallback::Text("bolt"),
            ),
            length(
                "diameter",
                "Diameter (usual one if left out)",
                "Durchmesser (ohne Angabe der übliche)",
            ),
            length(
                "length",
                "Length (fits the timbers if left out)",
                "Länge (ohne Angabe passend zu den Hölzern)",
            ),
            count("count", "Number in a row", "Anzahl in der Reihe"),
            length("spacing", "Distance in the row", "Abstand in der Reihe"),
            count("rows", "Number of rows", "Anzahl der Reihen"),
            length("row_spacing", "Distance of the rows", "Abstand der Reihen"),
            p(
                "along",
                "Direction of the row (along the first timber if left out)",
                "Richtung der Reihe (ohne Angabe längs des ersten Holzes)",
                ParamKind::Direction,
                Fallback::Optional,
            ),
            length(
                "hole",
                "Diameter of the hole, 0 for none",
                "Durchmesser der Bohrung, 0 für keine",
            ),
            length(
                "thread_hole",
                "Diameter of the hole for the thread, 0 for none",
                "Durchmesser der Bohrung fürs Gewinde, 0 für keine",
            ),
            p(
                "washers",
                "Washers",
                "Unterlegscheiben",
                ParamKind::Choice(&WASHERS),
                Fallback::Optional,
            ),
            depth(
                "head_depth",
                "Depth of the countersink for the head",
                "Tiefe der Senkung für den Kopf",
            ),
            length(
                "head_diameter",
                "Diameter of the countersink for the head",
                "Durchmesser der Senkung für den Kopf",
            ),
            depth(
                "nut_depth",
                "Depth of the countersink for the nut",
                "Tiefe der Senkung für die Mutter",
            ),
            length(
                "nut_diameter",
                "Diameter of the countersink for the nut",
                "Durchmesser der Senkung für die Mutter",
            ),
            length(
                "plate",
                "Thickness of a steel plate in a slot",
                "Dicke eines eingeschlitzten Stahlblechs",
            ),
            length("plate_width", "Width of the plate", "Breite des Blechs"),
            length(
                "plate_depth",
                "Depth of the plate, or its length across several timbers",
                "Einbindetiefe des Blechs, über mehrere Hölzer seine Länge",
            ),
            length(
                "plate_at",
                "Middle of the plate from the timber face at the head (none: middle of the timbers)",
                "Mitte des Blechs ab der Holzseite am Kopf (ohne Angabe: Mitte der Hölzer)",
            ),
            length(
                "slot_length",
                "Slotted hole (its length in all; round if left out)",
                "Langloch (seine Länge insgesamt; ohne Angabe rund)",
            ),
            p(
                "slot_in",
                "Slotted in (all timbers if left out)",
                "Langloch in (ohne Angabe in allen Hölzern)",
                ParamKind::Choice(&SLOTTED),
                Fallback::Optional,
            ),
            p(
                "slot_along",
                "Slotted along (the row if left out)",
                "Langloch entlang (ohne Angabe der Reihe)",
                ParamKind::Direction,
                Fallback::Optional,
            ),
            p(
                "screw_head",
                "Head of a screw (part of its name in the lists)",
                "Kopf einer Schraube (steht in den Listen beim Namen)",
                ParamKind::Choice(&SCREW_HEADS),
                Fallback::Optional,
            ),
            p(
                "only_selected",
                "Only through the selected timbers",
                "Nur durch die ausgewählten Hölzer",
                ParamKind::Flag,
                Fallback::Flag(false),
            ),
            TIED,
            PRESET,
        ],
    ),
    spec(
        "list.hardware",
        t("hardware", "eisen"),
        t("Export hardware list", "Eisenteilliste ausgeben"),
        t(
            "Lists wooden pegs and other fasteners by size and bought parts by name, size and element number. Writes CSV, Excel (.xlsx) or print (.pdf).",
            "Listet Holznägel und andere Verbindungsmittel nach Größe und Kaufteile mit Name, Maß und Bauteilnummer. Ausgabe als CSV, Excel (.xlsx) oder zum Drucken (.pdf).",
        ),
        CommandGroup::List,
        None,
        &[p(
            "path",
            "File",
            "Datei",
            ParamKind::Path,
            Fallback::Optional,
        )],
    ),
];

fn kind_of(key: &str) -> FastenerKind {
    match key {
        "screw" => FastenerKind::Screw,
        "dowel" => FastenerKind::Dowel,
        "peg" => FastenerKind::Peg,
        "rod" => FastenerKind::Rod,
        "bore" => FastenerKind::Bore,
        _ => FastenerKind::Bolt,
    }
}

pub(crate) fn kind_key(kind: FastenerKind) -> &'static str {
    match kind {
        FastenerKind::Bolt => "bolt",
        FastenerKind::Screw => "screw",
        FastenerKind::Dowel => "dowel",
        FastenerKind::Peg => "peg",
        FastenerKind::Rod => "rod",
        FastenerKind::Bore => "bore",
    }
}

/// The name of one fastener.
pub(crate) fn kind_name(kind: FastenerKind) -> Text {
    match kind {
        FastenerKind::Bolt => t("Bolt", "Bolzen"),
        FastenerKind::Screw => t("Timber screw", "Holzschraube"),
        FastenerKind::Dowel => t("Dowel", "Stabdübel"),
        FastenerKind::Peg => t("Wooden peg", "Holznagel"),
        FastenerKind::Rod => t("Threaded rod", "Gewindestange"),
        FastenerKind::Bore => t("Bore", "Bohrung"),
    }
}

pub(crate) fn screw_head_of(key: &str) -> ScrewHead {
    match key {
        "flange" => ScrewHead::Flange,
        _ => ScrewHead::Countersunk,
    }
}

pub(crate) fn screw_head_key(head: ScrewHead) -> &'static str {
    match head {
        ScrewHead::Countersunk => "countersunk",
        ScrewHead::Flange => "flange",
    }
}

fn washers_of(key: &str) -> Washers {
    match key {
        "head" => Washers::Head,
        "nut" => Washers::Nut,
        "none" => Washers::None,
        _ => Washers::Both,
    }
}

fn washers_key(washers: Washers) -> &'static str {
    match washers {
        Washers::Both => "both",
        Washers::Head => "head",
        Washers::Nut => "nut",
        Washers::None => "none",
    }
}

fn slot_in(key: &str) -> SlotIn {
    match key {
        "head" => SlotIn::Head,
        "nut" => SlotIn::Nut,
        "middle" => SlotIn::Middle,
        _ => SlotIn::All,
    }
}

fn slot_key(timbers: SlotIn) -> &'static str {
    match timbers {
        SlotIn::All => "all",
        SlotIn::Head => "head",
        SlotIn::Nut => "nut",
        SlotIn::Middle => "middle",
    }
}

/// The diameter that is taken if neither the command nor the settings name one.
pub(crate) fn usual_diameter(kind: FastenerKind) -> f64 {
    match kind {
        FastenerKind::Bolt | FastenerKind::Rod | FastenerKind::Bore => 16.0,
        FastenerKind::Dowel => 12.0,
        FastenerKind::Peg => crate::pegs::PEG,
        FastenerKind::Screw => 8.0,
    }
}

/// The parts that the values describe; what they do not name is as in `old`.
pub(crate) fn parts_of(
    args: &Args,
    old: Option<&FastenerParts>,
) -> Result<FastenerParts, CommandError> {
    let number = |name: &str, from: fn(&FastenerParts) -> Option<f64>| {
        changed_number(args, name, old.and_then(from))
    };
    let kind = args.choice("kind").map(kind_of);
    let kind = kind.or(old.map(|o| o.kind)).unwrap_or(FastenerKind::Bolt);
    let of_plate = ["plate_width", "plate_depth", "plate_at"];
    let plate = number("plate", |o| Some(o.plate?.thickness)).map(|thickness| Plate {
        thickness,
        width: number("plate_width", |o| o.plate?.width),
        depth: number("plate_depth", |o| o.plate?.depth),
        at: number("plate_at", |o| o.plate?.at),
        // Whoever sets or changes a joint gets one plate for all of its timbers.
        is_shared: true,
    });
    if plate.is_none() && of_plate.iter().any(|name| args.number(name).is_some()) {
        return Err(bad(
            "plate",
            "the other values of the plate need its thickness",
            "Die übrigen Angaben zum Blech brauchen seine Dicke",
        ));
    }
    let slot = number("slot_length", |o| Some(o.slot?.length)).map(|length| Slot {
        length,
        timbers: match args.choice("slot_in") {
            Some(key) => slot_in(key),
            None if args.is_clear("slot_in") => SlotIn::All,
            None => (old.and_then(|o| o.slot)).map_or(SlotIn::All, |slot| slot.timbers),
        },
    });
    if slot.is_none()
        && ["slot_in", "slot_along"]
            .iter()
            .any(|name| args.given(name))
    {
        return Err(bad(
            "slot_length",
            "the other values of the slotted hole need its length",
            "Die übrigen Angaben zum Langloch brauchen seine Länge",
        ));
    }
    let screw_head = match args.choice("screw_head").map(screw_head_of) {
        Some(_) if kind != FastenerKind::Screw => {
            return Err(bad(
                "screw_head",
                "only a screw has a head of its own",
                "Einen eigenen Kopf hat nur eine Schraube (kind=screw)",
            ));
        }
        None if !args.is_clear("screw_head") => old.and_then(|o| o.screw_head),
        named => named,
    };
    Ok(FastenerParts {
        kind,
        diameter: number("diameter", |o| Some(o.diameter)).unwrap_or(usual_diameter(kind)),
        length: number("length", |o| o.length),
        hole: number("hole", |o| o.hole),
        thread_hole: number("thread_hole", |o| o.thread_hole),
        washers: match args.choice("washers") {
            Some(key) => Some(washers_of(key)),
            None if args.is_clear("washers") => None,
            None => old.and_then(|o| o.washers),
        },
        head: Sink {
            depth: number("head_depth", |o| Some(o.head.depth)).unwrap_or(0.0),
            diameter: number("head_diameter", |o| o.head.diameter),
        },
        nut: Sink {
            depth: number("nut_depth", |o| Some(o.nut.depth)).unwrap_or(0.0),
            diameter: number("nut_diameter", |o| o.nut.diameter),
        },
        plate,
        slot,
        screw_head: screw_head.filter(|_| kind == FastenerKind::Screw),
    })
}

/// Where the values say the fasteners go; what they do not name is as in `old`.
fn placement_of(args: &Args, old: Option<&Placement>) -> Result<Placement, CommandError> {
    let old_end = old.and_then(|o| Some(o.start + o.direction * o.reach?));
    // Without a height a point lies as high as the one that was there.
    let height = old.map_or(0.0, |o| o.start.z);
    let start = args.point_at("start", height).or(old.map(|o| o.start));
    let start = need(start, "start")?;
    let height = old_end.map_or(start.z, |end| end.z);
    let (end, direction) = (args.point_at("end", height), args.vector("direction"));
    if end.is_some() && direction.is_some() {
        return Err(bad(
            "direction",
            "give either `end` or `direction`, not both",
            "Entweder „end“ oder „direction“, nicht beides",
        ));
    }
    let keeps_end = direction.is_none() && !args.is_clear("end");
    let end = end.or(old_end.filter(|_| keeps_end));
    let (direction, reach) = match end {
        Some(end) => (end - start, Some((end - start).length())),
        None => {
            let direction = direction.or(old.map(|o| o.direction));
            let direction = direction.ok_or_else(|| {
                bad(
                    "end",
                    "give a second point as `end`, or a `direction`",
                    "Es fehlt ein zweiter Punkt („end“) oder eine Richtung („direction“)",
                )
            })?;
            (direction, None)
        }
    };
    if direction.length() < 1e-6 && reach.is_some() {
        return Err(bad(
            "end",
            "must not be the same point as `start`",
            "Der zweite Punkt darf nicht auf dem ersten liegen",
        ));
    }
    let keeps_along = !args.is_clear("along");
    let old_along = old.and_then(|o| o.along).filter(|_| keeps_along);
    let count = |name: &str, old: Option<u32>| {
        let given = args.count(name);
        let given = given.map(|count| u32::try_from(count).unwrap_or(u32::MAX));
        given.or(old).unwrap_or(1)
    };
    Ok(Placement {
        start,
        direction: direction.normalize_or_zero(),
        reach,
        along: args.vector("along").or(old_along),
        across: None,
        count: count("count", old.map(|o| o.count)),
        spacing: changed_number(args, "spacing", old.and_then(|o| o.spacing)),
        rows: count("rows", old.map(|o| o.rows)),
        row_spacing: changed_number(args, "row_spacing", old.and_then(|o| o.row_spacing)),
        slot: (args.vector("slot_along")).or(old
            .and_then(|o| o.slot)
            .filter(|_| !args.is_clear("slot_along"))),
    })
}

/// The place of existing fasteners, as the values would name it.
pub(crate) fn placement_now(model: &Model, fastener: &Fastener) -> Placement {
    let axes = fastener.world_axes(model).unwrap_or(fastener.axes);
    let has_field = axes.count > 1 || axes.rows > 1;
    Placement {
        start: axes.start,
        direction: axes.direction.normalize_or_zero(),
        reach: axes.reach,
        along: has_field.then(|| axes.step.normalize_or_zero()),
        across: has_field.then(|| axes.row_step.normalize_or_zero()),
        count: axes.count,
        spacing: (axes.count > 1).then(|| axes.step.length()),
        rows: axes.rows,
        row_spacing: (axes.rows > 1).then(|| axes.row_step.length()),
        slot: axes.slot,
    }
}

/// Editing just one endpoint must keep the other point the inspector shows.
fn shown_placement(model: &Model, fastener: &Fastener) -> Placement {
    let mut at = placement_now(model, fastener);
    if let Some((start, end)) = fastener.corrected_segment(model) {
        at.start = start;
        at.reach = Some(start.distance(end));
    }
    at
}

/// The values of a joint in the form of `fastener.create`. What follows by itself is left out.
pub(crate) fn describe(model: &Model, fastener: &Fastener) -> Described {
    let at = shown_placement(model, fastener);
    let parts = &fastener.parts;
    let mut params = Map::new();
    let mut put = |name: &str, value: Option<Value>| {
        if let Some(value) = value {
            params.insert(name.to_owned(), value);
        }
    };
    put("start", Some(json!(at.start.to_array())));
    match at.reach.map(|reach| at.start + at.direction * reach) {
        Some(end) => put("end", Some(json!(end.to_array()))),
        None => put("direction", Some(json!(at.direction.to_array()))),
    }
    put("kind", Some(json!(kind_key(parts.kind))));
    put("diameter", Some(json!(parts.diameter)));
    put("length", parts.length.map(Value::from));
    put("count", Some(json!(at.count)));
    put("spacing", at.spacing.map(Value::from));
    put("rows", Some(json!(at.rows)));
    put("row_spacing", at.row_spacing.map(Value::from));
    put("along", at.along.map(|v| json!(v.to_array())));
    put("hole", parts.hole.map(Value::from));
    put("thread_hole", parts.thread_hole.map(Value::from));
    put("washers", parts.washers.map(|w| json!(washers_key(w))));
    put("head_depth", Some(json!(parts.head.depth)));
    put("head_diameter", parts.head.diameter.map(Value::from));
    put("nut_depth", Some(json!(parts.nut.depth)));
    put("nut_diameter", parts.nut.diameter.map(Value::from));
    put(
        "screw_head",
        parts.screw_head.map(|head| json!(screw_head_key(head))),
    );
    if let Some(plate) = &parts.plate {
        put("plate", Some(json!(plate.thickness)));
        put("plate_width", plate.width.map(Value::from));
        put("plate_depth", plate.depth.map(Value::from));
        put("plate_at", plate.at.map(Value::from));
    }
    if let Some(slot) = &parts.slot {
        put("slot_length", Some(json!(slot.length)));
        put("slot_in", Some(json!(slot_key(slot.timbers))));
        put("slot_along", at.slot.map(|v| json!(v.to_array())));
    }
    put("only_selected", Some(json!(fastener.limited)));
    Described {
        label: kind_name(parts.kind),
        command: "fastener.create",
        params: Value::Object(params),
    }
}

/// The fastener with some values changed. A place, even the same one given again, a kind or a length looks
/// for the timbers again;
/// if there are none, the old ones stay, and the joint says what it misses.
pub(crate) fn edit(
    model: &Model,
    old: &Fastener,
    patch: &Args,
    selection: &BTreeSet<ElementId>,
) -> Result<Fastener, CommandError> {
    if patch.names().is_empty() {
        // Only suspended or made active again.
        return Ok(old.clone());
    }
    let lies = FastenerParts {
        plate: model.plate_taken_over(old),
        ..old.parts.clone()
    };
    let parts = parts_of(patch, Some(&lies))?;
    let mut now = if patch.given("start") || patch.given("end") || patch.given("direction") {
        shown_placement(model, old)
    } else {
        placement_now(model, old)
    };
    // A single peg hides the step in the editor, but the axes still store it.
    // Restore both length and direction when the row is extended again.
    if let Some(axes) = old.world_axes(model) {
        if now.count == 1
            && patch.count("count").is_some_and(|n| n > 1)
            && let Some(along) = axes.step.try_normalize()
        {
            now.along = Some(along);
            now.spacing = Some(axes.step.length());
        }
        if now.rows == 1
            && patch.count("rows").is_some_and(|n| n > 1)
            && let Some(across) = axes.row_step.try_normalize()
        {
            now.across = Some(across);
            now.row_spacing = Some(axes.row_step.length());
        }
    }
    let mut at = placement_of(patch, Some(&now))?;
    at.across = now.across;
    // Without a slotted hole its direction means nothing.
    at.slot = at.slot.filter(|_| parts.slot.is_some());
    let same_slot = at.slot == now.slot;
    let same_place = Placement {
        slot: now.slot,
        ..at
    } == now;
    let limited = patch.flag("only_selected").unwrap_or(old.limited);
    let is_named = |name: &str| patch.given(name) || patch.is_clear(name);
    let changed = Fastener {
        parts,
        limited,
        ..old.clone()
    };
    let keeps_all = same_place && limited == old.limited;
    let searched = ["kind", "length", "slot_length", "slot_in", "slot_along"];
    let keeps_all = keeps_all && !searched.into_iter().any(is_named);
    if keeps_all && !patch.given("start") {
        return Ok(changed);
    }
    if let (false, Some(across), Some(before)) = (same_place, now.across, now.along) {
        // The rows stay on their side of the first one, which is the other one in a mirrored copy.
        let side = now.direction.cross(before).dot(across).signum();
        let along = at.along.unwrap_or(before);
        at.across = Some(at.direction.cross(along) * side);
    }
    let among: Option<Vec<ElementId>> = match (limited, old.limited) {
        (false, _) => None,
        (true, true) => Some(old.elements.clone()),
        (true, false) if selection.is_empty() => return Err(nothing_selected()),
        (true, false) => Some(selection.iter().copied().collect()),
    };
    match place_anew(model, &changed.parts, &at, among.as_deref()) {
        // Values given back as they were shown must not shift anything, not even in the last digit.
        Ok(found) if same_place && found.elements.first() == old.elements.first() => Ok(Fastener {
            axes: Axes {
                slot: if same_slot {
                    old.axes.slot
                } else {
                    found.axes.slot
                },
                ..old.axes
            },
            ..found
        }),
        Ok(found) => Ok(found),
        Err(ModelError::Unfit(_)) if keeps_all => Ok(changed),
        Err(ModelError::Unfit(_)) => {
            let carrier = old.elements.first().and_then(|id| model.element(*id));
            let frame = carrier.map_or(Frame::WORLD, |carrier| carrier.frame);
            let axes = at.axes(&changed.parts, &frame);
            Ok(refit(model, &changed, &axes, &old.elements))
        }
        Err(error) => Err(model_error(error)),
    }
}

fn belongs_note(model: &Model, joint: JointId, elements: &[ElementId]) -> Message {
    let names: Vec<String> = elements.iter().map(|id| model.called(*id)).collect();
    let names = names.join(", ");
    Message::new(
        format!("Joint {joint} belongs to {names} now"),
        format!("Verbindung {joint} gehört jetzt zu {names}"),
    )
}

/// A rule has placed this fastener anew after a timber was replaced: what was said of it by then gives way to what it holds in
/// the end.
pub(crate) fn belongs_in_the_end(
    before: &Model,
    model: &Model,
    joint: JointId,
    notes: &mut Vec<Message>,
) {
    let start = format!("Joint {joint} belongs to ");
    let Some(at) = notes.iter().position(|note| note.en.starts_with(&start)) else {
        return;
    };
    let elements = |model: &Model| model.joint(joint).map(|own| own.elements());
    let now = elements(model).filter(|now| elements(before).as_ref() != Some(now));
    match (now, notes.get_mut(at)) {
        (Some(now), Some(note)) => *note = belongs_note(model, joint, &now),
        _ => drop(notes.remove(at)),
    }
}

/// The fasteners that hold other timbers than before, one note for each.
pub(crate) fn refitted(before: &Model, model: &Model) -> Vec<Message> {
    let elements = |model: &Model, id: JointId| match &model.joint(id)?.params {
        JointParams::Fastener(fastener) => Some(fastener.elements.clone()),
        _ => None,
    };
    let changed = before.joints().filter_map(|joint| {
        let was = elements(before, joint.id)?;
        let now = elements(model, joint.id)?;
        (was != now).then(|| belongs_note(model, joint.id, &now))
    });
    changed.collect()
}

/// Fits the fasteners of `before` to a model in which an element was replaced by its `pieces`. They
/// keep their place in the world.
pub(crate) fn refit_all(
    before: &Model,
    model: &mut Model,
    pieces: impl Fn(ElementId) -> Vec<ElementId>,
) -> Result<Vec<Message>, CommandError> {
    let mut notes = Vec::new();
    for joint in before.joints() {
        let JointParams::Fastener(old) = &joint.params else {
            continue;
        };
        let mut among: Vec<ElementId> = Vec::new();
        for id in old.elements.iter().flat_map(|id| pieces(*id)) {
            if !among.contains(&id) {
                among.push(id);
            }
        }
        if among == old.elements {
            continue;
        }
        let axes = old.world_axes(before).unwrap_or(old.axes);
        let shafts = if old.parts.kind == FastenerKind::Screw {
            before.fastener_group(joint.id)
        } else {
            None
        };
        let mut new = refit_with_shafts(model, old, &axes, &among, shafts.as_ref());
        let carrier = |model: &Model, fastener: &Fastener| {
            let id = *fastener.elements.first()?;
            Some((id, model.element(id)?.frame))
        };
        if carrier(before, old) == carrier(model, &new) {
            new.axes = old.axes;
        }
        notes.push(belongs_note(model, joint.id, &new.elements));
        model
            .replace_joint(joint.id, JointParams::Fastener(Box::new(new)))
            .map_err(model_error)?;
    }
    Ok(notes)
}

/// More timbers in line than this are hardly fastened together by one bolt.
const MANY: usize = 5;

/// Whether there is more air than wood between the first and the last timber.
pub(crate) fn is_mostly_air(shaft: &Shaft) -> bool {
    shaft.air > (shaft.length - shaft.air).max(0.0)
}

/// A doubt about fasteners that go on through timbers that are not meant.
fn too_long(shafts: &[Shaft]) -> Option<Message> {
    let doubtful = |shaft: &&Shaft| shaft.elements.len() > MANY || is_mostly_air(shaft);
    let shaft = shafts.iter().filter(doubtful);
    let shaft = shaft.max_by(|a, b| a.length.total_cmp(&b.length))?;
    let timbers = shaft.elements.len();
    let say = |language| {
        let length = number(shaft.length, 0, language);
        (length, number(shaft.air, 0, language))
    };
    let ((en, air_en), (de, air_de)) = (say(Language::English), say(Language::German));
    Some(Message::new(
        format!(
            "This one is {en} mm long and goes through {timbers} timbers with {air_en} mm of air between them. If only the first ones are meant, give the point where it ends as well (end), or select the timbers and say only_selected."
        ),
        format!(
            "Hier sind es {de} mm Länge durch {timbers} Hölzer, mit {air_de} mm Luft dazwischen. Sind nur die ersten gemeint, auch den Punkt angeben, wo es endet (Ende), oder die Hölzer wählen und „nur gewählte“ sagen."
        ),
    ))
}

/// Names the timbers if there are more than two, for whoever meant only the first ones.
fn many(model: &Model, shafts: &[Shaft], is_limited: bool) -> Option<Message> {
    let all = &shafts.first()?.elements;
    if is_limited || all.len() < 3 {
        return None;
    }
    let (names, n) = (names(model, all), all.len());
    Some(Message::new(
        format!(
            "It goes through {n} timbers: {names}. If only some of them are meant, select them and say only_selected."
        ),
        format!(
            "Hier geht es durch {n} Hölzer: {names}. Sind nur einige davon gemeint, diese wählen und „nur gewählte“ sagen."
        ),
    ))
}

impl Session {
    /// The parts of new fasteners, with the diameter of the settings if nobody names one.
    pub(crate) fn new_fasteners(&self, args: &Args) -> Result<FastenerParts, CommandError> {
        let mut parts = parts_of(args, None)?;
        if args.number("diameter").is_none() {
            parts.diameter = if parts.kind == FastenerKind::Peg {
                self.usual::<crate::UsualTenons>().diameter
            } else {
                self.usual::<crate::UsualFasteners>().diameter(parts.kind)
            };
        }
        Ok(parts)
    }

    fn fastener_create(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let parts = self.new_fasteners(args)?;
        let at = placement_of(args, None)?;
        let ties = Ties::of(args);
        let among: Option<Vec<ElementId>> = match args.flag("only_selected") {
            Some(true) if self.selection.is_empty() => return Err(nothing_selected()),
            Some(true) => Some(self.selection.iter().copied().collect()),
            _ => None,
        };
        self.edit(
            Message::new("Set fasteners", "Verbindungsmittel setzen"),
            None,
            move |doc, outcome| {
                let model = &mut doc.model;
                let placed = place(model, &parts, &at, among.as_deref());
                let fastener = placed.map_err(|why| match why {
                    ModelError::Unfit(kind) => CommandError::Refused(said(model, &kind)),
                    why => model_error(why),
                })?;
                let elements = fastener.elements.clone();
                let id = model
                    .add_joint(JointParams::Fastener(Box::new(fastener)))
                    .map_err(model_error)?;
                // Before it is measured: what is told is what is left with its stop.
                crate::constructions::tie(doc, std::iter::once(id), None);
                ties.set(doc, id, None)?;
                let model = &doc.model;
                let group = model.fastener_group(id);
                let shafts = group.map(|group| group.shafts).unwrap_or_default();
                outcome
                    .notes
                    .extend(too_long(&shafts).or_else(|| many(model, &shafts, among.is_some())));
                if parts.kind == FastenerKind::Dowel {
                    outcome.notes.extend(as_peg(&shafts));
                }
                let length = shafts.first().map(|shaft| shaft.length);
                outcome.value = json!({
                    "joint": id.0,
                    "elements": elements.iter().map(|id| id.0).collect::<Vec<_>>(),
                    "length": length,
                });
                // Doubts about lengths and seats; what cannot work was refused above.
                let first = elements.first().map(|first| model.part(*first));
                for part in first.into_iter().flatten() {
                    let own = part.issues.iter().filter(|issue| issue.joint == id);
                    outcome
                        .notes
                        .extend(own.map(|issue| said(model, &issue.kind)));
                }
                Ok(())
            },
        )
    }
}

/// Called only when a dowel was asked for.
pub(crate) fn as_peg(shafts: &[Shaft]) -> Option<Message> {
    shafts.iter().any(|s| s.kind == FastenerKind::Peg).then(|| {
        Message::new(
            "Across a tenon a dowel counts as a wooden peg in the hardware list.",
            "Quer durch einen Zapfen zählt ein Stabdübel in der Liste als Holznagel.",
        )
    })
}
