//! Plans under the model ("Pläne"): an architect's DXF plan is read, laid in a plane under the
//! model, shown, snapped to, moved and turned. Beams, plates and panels are drawn on it with the
//! points it gives. The behaviour is in `docs/specs/plans-underlay.md`.
//!
//! The plan is part of the document, behind an `Arc`, so that an undo step costs nothing; the
//! points are an entry of their own in the `.frato` file (see `plan_data.rs`).

use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use frato_command::{
    CommandError, CommandGroup, CommandSpec, Fallback, Message, Outcome, ParamKind, PlanLayerView,
    PlanView, plural,
};
use frato_geom::{DVec2, DVec3};
use frato_io_dxf::{
    Anchor, Encoding, Options, OriginChoice, Polyline, Shape, Unit, UnitChoice, Vertex,
    outlines_from, read_dxf_file,
};
use serde_json::{Value, json};

use crate::commands::{not_available, refused};
use crate::doc::{Doc, Opened};
use crate::modules::Module;
use crate::params::{Args, bad, need};
use crate::plan_data::{
    Group, LayerInfo, MAX_GROUPS, MAX_PLAN_POINTS, MAX_PLANS, MAX_TEXTS, MAX_TOTAL_POINTS,
    Placement, PlanData, PlanItem, PlanText, Plans, UNIT,
};
use crate::plan_place::Around;
use crate::scene::ScenePlan;
use crate::session::Session;
use crate::specs::{choice, p, spec, t};

pub(crate) static MODULE: Module = Module {
    specs: SPECS,
    run: |session, id, args| match id {
        "file.import_dxf" => session.import_dxf(args),
        "plan.move" => session.plan_move(args),
        "plan.edit" => session.plan_edit(args),
        "plan.delete" => session.plan_delete(args),
        "plan.outline" => session.plan_outline(args),
        _ => Err(CommandError::Unknown(id.to_owned())),
    },
    available: |session, id, _| match id {
        "plan.move" | "plan.edit" | "plan.delete" | "plan.outline"
            if session.history.state().plans.items.is_empty() =>
        {
            Err(not_available(
                "There is no plan yet. Read a DXF file first.",
                "Es gibt noch keinen Plan. Erst eine DXF-Datei einlesen.",
            ))
        }
        _ => Ok(()),
    },
};

static UNITS: [frato_command::Choice; 7] = [
    choice(
        "auto",
        "Automatic (the file's proposal)",
        "Automatisch (Vorschlag der Datei)",
    ),
    choice("mm", "Millimetre", "Millimeter"),
    choice("cm", "Centimetre", "Zentimeter"),
    choice("dm", "Decimetre", "Dezimeter"),
    choice("m", "Metre", "Meter"),
    choice("in", "Inch", "Zoll"),
    choice("ft", "Foot", "Fuß"),
];

static ORIGINS: [frato_command::Choice; 2] = [
    choice(
        "auto",
        "Automatic (plans far away go beside the parts or to the origin)",
        "Automatisch (weit entfernte Pläne neben die Bauteile oder an den Nullpunkt)",
    ),
    choice("keep", "Do not move", "Nicht verschieben"),
];

static PLANES: [frato_command::Choice; 2] = [
    choice(
        "ground",
        "Ground (level, at the height)",
        "Grundriss (waagerecht, auf der Höhe)",
    ),
    choice(
        "wall",
        "Wall plane (origin, x and y given)",
        "Wandebene (Ursprung, x und y angegeben)",
    ),
];

static ENCODINGS: [frato_command::Choice; 6] = [
    choice("auto", "Automatic", "Automatisch"),
    choice("windows1252", "Windows 1252", "Windows 1252"),
    choice("windows1250", "Windows 1250", "Windows 1250"),
    choice("dos850", "DOS 850", "DOS 850"),
    choice("dos437", "DOS 437", "DOS 437"),
    choice("latin1", "ISO 8859-1", "ISO 8859-1"),
];

const PLAN: frato_command::ParamSpec =
    p("plan", "Plan", "Plan", ParamKind::Count, Fallback::Optional);

static SPECS: &[CommandSpec] = &[
    spec(
        "file.import_dxf",
        t("dxf", "dxf"),
        t("Lay DXF plan under the model", "DXF-Plan unterlegen"),
        t(
            "Reads a DXF plan and lays it under the model, on the ground at a height or in a wall plane. The beams, plates and panels drawn afterwards snap to its lines. The plan is part of the drawing.",
            "Liest einen DXF-Plan ein und legt ihn unter das Modell, auf den Boden in einer Höhe oder in eine Wandebene. Balken, Platten und Tafeln rasten danach an seinen Linien ein. Der Plan gehört zur Zeichnung.",
        ),
        CommandGroup::File,
        None,
        &[
            p(
                "path",
                "DXF file",
                "DXF-Datei",
                ParamKind::Path,
                Fallback::Required,
            ),
            p(
                "unit",
                "Unit of the numbers",
                "Einheit der Zahlen",
                ParamKind::Choice(&UNITS),
                Fallback::Text("auto"),
            ),
            p(
                "origin",
                "Origin",
                "Nullpunkt",
                ParamKind::Choice(&ORIGINS),
                Fallback::Text("auto"),
            ),
            p(
                "layers",
                "Layers (names with semicolons; none: all that are switched on)",
                "Ebenen (Namen mit Semikolon; ohne Angabe: alle eingeschalteten)",
                ParamKind::Text,
                Fallback::Optional,
            ),
            p(
                "hidden",
                "Also take switched-off layers",
                "Ausgeschaltete und eingefrorene Ebenen mitnehmen",
                ParamKind::Flag,
                Fallback::Flag(false),
            ),
            p(
                "texts",
                "Take texts and dimensions",
                "Texte und Maße übernehmen",
                ParamKind::Flag,
                Fallback::Flag(true),
            ),
            p(
                "height",
                "Height of the plan (Z, for the ground)",
                "Höhe des Plans (Z, beim Grundriss)",
                ParamKind::Length,
                Fallback::Number(0.0),
            ),
            p(
                "plane",
                "Plane",
                "Ebene",
                ParamKind::Choice(&PLANES),
                Fallback::Text("ground"),
            ),
            p(
                "plane_origin",
                "Origin of the wall plane",
                "Ursprung der Wandebene",
                ParamKind::Point,
                Fallback::Optional,
            ),
            p(
                "plane_x",
                "Direction of the plan's x axis in the wall plane",
                "Richtung der x-Achse des Plans in der Wandebene",
                ParamKind::Direction,
                Fallback::Optional,
            ),
            p(
                "plane_y",
                "Direction of the plan's y axis in the wall plane",
                "Richtung der y-Achse des Plans in der Wandebene",
                ParamKind::Direction,
                Fallback::Optional,
            ),
            p("name", "Name", "Name", ParamKind::Text, Fallback::Optional),
            p(
                "encoding",
                "Code page (only for wrong umlauts)",
                "Zeichensatz (nur bei falschen Umlauten)",
                ParamKind::Choice(&ENCODINGS),
                Fallback::Text("auto"),
            ),
            p(
                "curve_tolerance",
                "Accuracy of curves (mm)",
                "Genauigkeit der Kurven (mm)",
                ParamKind::Length,
                Fallback::Number(0.5),
            ),
        ],
    ),
    spec(
        "plan.move",
        t("planmove", "planschieben"),
        t("Move and turn plan", "Plan verschieben und drehen"),
        t(
            "Brings the point `from` of the plan to the point `to` and turns the plan about `to` by `turn`. Only inside the plane of the plan; the height does not change.",
            "Bringt den Punkt „from“ des Plans auf den Punkt „to“ und dreht den Plan um „to“ um „turn“. Nur innerhalb der Ebene des Plans; die Höhe ändert sich nicht.",
        ),
        CommandGroup::Modify,
        None,
        &[
            PLAN,
            p("from", "From", "Von", ParamKind::Point, Fallback::Required),
            p("to", "To", "Nach", ParamKind::Point, Fallback::Required),
            p(
                "turn",
                "Turn",
                "Drehung",
                ParamKind::Angle,
                Fallback::Number(0.0),
            ),
        ],
    ),
    spec(
        "plan.edit",
        t("planedit", "planändern"),
        t("Change plan", "Plan ändern"),
        t(
            "Shows or hides a plan or some of its layers, changes its height or its name.",
            "Zeigt oder verbirgt einen Plan oder einzelne Ebenen, ändert seine Höhe oder seinen Namen.",
        ),
        CommandGroup::Edit,
        None,
        &[
            PLAN,
            p(
                "visible",
                "Visible",
                "Sichtbar",
                ParamKind::Flag,
                Fallback::Optional,
            ),
            p(
                "layers",
                "Layers shown (names with semicolons, `*` for all)",
                "Gezeigte Ebenen (Namen mit Semikolon, „*“ für alle)",
                ParamKind::Text,
                Fallback::Optional,
            ),
            p(
                "height",
                "Height of the plan (Z)",
                "Höhe des Plans (Z)",
                ParamKind::Length,
                Fallback::Optional,
            ),
            p("name", "Name", "Name", ParamKind::Text, Fallback::Optional),
        ],
    ),
    spec(
        "plan.delete",
        t("plandelete", "planlöschen"),
        t("Delete plan", "Plan löschen"),
        t(
            "Takes a plan out of the drawing.",
            "Nimmt einen Plan aus der Zeichnung.",
        ),
        CommandGroup::Edit,
        None,
        &[PLAN],
    ),
    spec(
        "plan.outline",
        t("planoutline", "planumriss"),
        t("Panel from plan outline", "Platte aus Planumriss"),
        t(
            "Makes a panel from a closed outline of the plan, with the outlines inside it as holes. The outline is the closed one around the point `at`, or the largest one; lines whose ends lie within the tolerance of each other are joined.",
            "Legt eine Platte nach einem geschlossenen Umriss des Plans an, mit den Umrissen darin als Aussparungen. Es ist der geschlossene Umriss um den Punkt „at“, sonst der größte; Linien, deren Enden innerhalb der Toleranz zusammenliegen, werden verbunden.",
        ),
        CommandGroup::Create,
        None,
        &[
            PLAN,
            p(
                "layer",
                "Layer (none: all shown)",
                "Ebene (ohne Angabe: alle gezeigten)",
                ParamKind::Text,
                Fallback::Optional,
            ),
            p(
                "at",
                "Point inside the outline",
                "Punkt im Umriss",
                ParamKind::Point,
                Fallback::Optional,
            ),
            p(
                "thickness",
                "Thickness",
                "Dicke",
                ParamKind::Length,
                Fallback::Number(crate::UsualPanels::THICKNESS),
            ),
            p(
                "join_tolerance",
                "Close gaps up to (mm)",
                "Lücken schließen bis (mm)",
                ParamKind::Length,
                Fallback::Number(1.0),
            ),
            p("name", "Name", "Name", ParamKind::Text, Fallback::Optional),
            p(
                "material",
                "Material",
                "Material",
                ParamKind::Text,
                Fallback::Optional,
            ),
        ],
    ),
];

/// Whether the path names a DXF file.
pub(crate) fn is_dxf(path: &Path) -> bool {
    path.extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("dxf"))
}

/// Whether the path names a cadwork 2D plan.
pub(crate) fn is_cadwork_plan(path: &Path) -> bool {
    path.extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("2d"))
}

fn note(note: frato_io_dxf::Note) -> Message {
    Message::new(note.en, note.de)
}

/// The value, an object, with more keys.
fn with<const N: usize>(mut value: Value, more: [(&str, Value); N]) -> Value {
    if let Some(map) = value.as_object_mut() {
        for (key, entry) in more {
            map.insert(key.to_owned(), entry);
        }
    }
    value
}

pub(crate) fn names_of(text: &str) -> Vec<String> {
    text.split(';')
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map(str::to_owned)
        .collect()
}

/// Puts names together again that hold a semicolon themselves: the longest run of pieces that is
/// one of the known names is that name.
pub(crate) fn whole_names<'a>(
    pieces: &[String],
    known: impl Iterator<Item = &'a str>,
) -> Vec<String> {
    let split: Vec<(&str, Vec<String>)> = known
        .filter(|name| name.contains(';'))
        .map(|name| (name, names_of(name)))
        .collect();
    let same = |a: &[String], b: &[String]| {
        a.len() == b.len() && a.iter().zip(b).all(|(a, b)| a.eq_ignore_ascii_case(b))
    };
    let mut names = Vec::new();
    let mut rest = pieces;
    while let Some((first, others)) = rest.split_first() {
        let longest = split
            .iter()
            .filter(|(_, parts)| {
                !parts.is_empty() && rest.get(..parts.len()).is_some_and(|run| same(run, parts))
            })
            .max_by_key(|(_, parts)| parts.len());
        if let Some((name, parts)) = longest {
            names.push((*name).to_owned());
            rest = rest.get(parts.len()..).unwrap_or_default();
        } else {
            names.push(first.clone());
            rest = others;
        }
    }
    names
}

fn clean(text: &str, most: usize) -> String {
    text.chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .take(most)
        .collect::<String>()
        .trim()
        .to_owned()
}

fn quantise(value: f64) -> Option<i32> {
    let units = (value / UNIT).round();
    (units.is_finite() && units.abs() <= f64::from(i32::MAX)).then_some(units as i32)
}

/// How a read of a DXF file is asked for.
struct Reading {
    unit: UnitChoice,
    origin: OriginChoice,
    encoding: Option<Encoding>,
    layers: Vec<String>,
    hidden: bool,
    texts: bool,
    tolerance: f64,
}

impl Reading {
    fn of(args: &Args) -> Self {
        Self {
            unit: match args.choice("unit") {
                Some("mm") => UnitChoice::Fixed(Unit::Millimetre),
                Some("cm") => UnitChoice::Fixed(Unit::Centimetre),
                Some("dm") => UnitChoice::Fixed(Unit::Decimetre),
                Some("m") => UnitChoice::Fixed(Unit::Metre),
                Some("in") => UnitChoice::Fixed(Unit::Inch),
                Some("ft") => UnitChoice::Fixed(Unit::Foot),
                _ => UnitChoice::Auto,
            },
            origin: match args.choice("origin") {
                Some("keep") => OriginChoice::Keep,
                _ => OriginChoice::Auto,
            },
            encoding: match args.choice("encoding") {
                Some("windows1252") => Some(Encoding::Windows1252),
                Some("windows1250") => Some(Encoding::Windows1250),
                Some("dos850") => Some(Encoding::Dos850),
                Some("dos437") => Some(Encoding::Dos437),
                Some("latin1") => Some(Encoding::Latin1),
                _ => None,
            },
            layers: args.text("layers").map(names_of).unwrap_or_default(),
            hidden: args.flag("hidden") == Some(true),
            texts: args.flag("texts") != Some(false),
            tolerance: args.number("curve_tolerance").unwrap_or(0.5),
        }
    }

    /// Opening a file as a drawing takes everything as the file proposes.
    fn plain() -> Self {
        Self {
            unit: UnitChoice::Auto,
            origin: OriginChoice::Auto,
            encoding: None,
            layers: Vec::new(),
            hidden: false,
            texts: true,
            tolerance: 0.5,
        }
    }
}

/// A plan read from a file, ready to be put into a drawing.
struct Read {
    data: PlanData,
    /// Layers that are switched off at first.
    hidden: Vec<u32>,
    /// See [`PlanItem::offsets`].
    offsets: Vec<[f64; 2]>,
    /// The views of a cadwork plan, which lie side by side on paper and not in the building.
    sheet: bool,
    /// At most three.
    notes: Vec<Message>,
    details: Vec<Message>,
    /// For the answer of the command.
    facts: Value,
}

fn unit_key(unit: Unit) -> &'static str {
    match unit {
        Unit::Millimetre => "mm",
        Unit::Centimetre => "cm",
        Unit::Decimetre => "dm",
        Unit::Metre => "m",
        Unit::Inch => "in",
        Unit::Foot => "ft",
        _ => "other",
    }
}

/// Says in plain words what was taken for the unit and what the other choices would give, if the
/// file was not sure.
fn unit_note(report: &frato_io_dxf::UnitReport) -> Option<Message> {
    let width = report.extent_units?;
    report.warning.as_ref()?;
    let shown = |mm: f64| {
        if mm >= 1000.0 {
            let metres = format!("{:.1}", mm / 1000.0);
            (
                format!("{metres} m"),
                format!("{} m", metres.replace('.', ",")),
            )
        } else {
            (format!("{mm:.0} mm"), format!("{mm:.0} mm"))
        }
    };
    let (took_en, took_de) = shown(width * report.used.millimetres());
    let others: Vec<Unit> = [Unit::Millimetre, Unit::Centimetre, Unit::Metre]
        .into_iter()
        .filter(|unit| *unit != report.used)
        .collect();
    let en: Vec<String> = others
        .iter()
        .map(|u| format!("{}: {} wide", u.name_en(), shown(width * u.millimetres()).0))
        .collect();
    let de: Vec<String> = others
        .iter()
        .map(|u| {
            format!(
                "{}: {} breit",
                u.name_de(),
                shown(width * u.millimetres()).1
            )
        })
        .collect();
    Some(Message::new(
        format!(
            "Unit taken: {}, the plan is {took_en} wide. With another unit it would be {}. If that is wrong, read the file again with the unit given.",
            report.used.name_en(),
            en.join("; ")
        ),
        format!(
            "Einheit angenommen: {}, der Plan ist {took_de} breit. Mit einer anderen Einheit wäre er {}. Falls das nicht stimmt, die Datei noch einmal mit angegebener Einheit einlesen.",
            report.used.name_de(),
            de.join("; ")
        ),
    ))
}

fn read_plan(path: &Path, reading: &Reading) -> Result<Read, CommandError> {
    let failed = |note: frato_io_dxf::Note| refused(note.en, note.de);
    if is_cadwork_plan(path) {
        let options = frato_io_cadwork2d::Options {
            origin: reading.origin,
            ..Default::default()
        };
        let plan = frato_io_cadwork2d::read_plan_file(path, &options)
            .map_err(|error| failed(error.localized()))?;
        let mut read = take_plan(&plan.drawing, reading)?;
        read.sheet = true;
        show_one_view(&mut read);
        return Ok(read);
    }
    let options = Options {
        unit: reading.unit,
        origin: reading.origin,
        encoding: reading.encoding,
        ..Options::default()
    };
    let drawing = read_dxf_file(path, &options).map_err(|error| failed(error.localized()))?;
    take_plan(&drawing, reading)
}

/// The views of a cadwork plan are its layers. They lie over each other, so only the first one with
/// lines is switched on, but not a picture or a logo whose scale makes it larger than any building.
fn show_one_view(read: &mut Read) {
    /// In millimetres.
    const LARGEST_BUILDING: f64 = 1.0e6;
    let layers = &read.data.layers;
    let drawn: BTreeSet<u32> = read.data.groups.iter().map(|group| group.layer).collect();
    let is_building = |view: &&u32| {
        let extent = read.data.usual_extent(|layer| layer == **view);
        extent
            .is_some_and(|(low, high)| (high[0] - low[0]).max(high[1] - low[1]) <= LARGEST_BUILDING)
    };
    let first = drawn.iter().take(100).find(is_building);
    let shown = first.or(drawn.first()).copied().unwrap_or(0);
    let views = (0_u32..).zip(layers);
    let (on, off): (Vec<_>, Vec<_>) = views.partition(|(at, _)| *at == shown);
    if let ([(_, view)], false) = (on.as_slice(), off.is_empty()) {
        let (name, count) = (&view.name, layers.len());
        let others = plural(off.len(), "die andere", "die anderen");
        read.notes.insert(0, Message::new(
            format!("The plan has {count} views. Shown is {name}; “Change plan” switches on the {}.", plural(off.len(), "other", "others")),
            format!("Der Plan hat {count} Ansichten. Zu sehen ist {name}; „Plan ändern“ schaltet {others} ein."),
        ));
        let names: Vec<&str> = off.iter().map(|(_, l)| l.name.as_str()).take(30).collect();
        let more = if off.len() > names.len() { ", …" } else { "" };
        let names = names.join(", ");
        read.details.push(Message::new(
            format!("Views that are switched off, as layers of the plan: {names}{more}."),
            format!("Ausgeschaltete Ansichten, als Ebenen des Plans: {names}{more}."),
        ));
    }
    read.hidden = off.into_iter().map(|(at, _)| at).collect();
}

/// So many remarks of the reader stand in a refusal.
const MAX_REASONS: usize = 5;

/// The chosen layers of a drawing, as a plan of ours.
fn take_plan(drawing: &frato_io_dxf::Drawing, reading: &Reading) -> Result<Read, CommandError> {
    // Which layers are taken.
    let mut chosen = vec![false; drawing.layers.len()];
    if reading.layers.is_empty() {
        for (flag, layer) in chosen.iter_mut().zip(&drawing.layers) {
            *flag = layer.visible || reading.hidden;
        }
    } else {
        let mut unknown = Vec::new();
        let known = drawing.layers.iter().map(|l| l.name.as_str());
        for name in &whole_names(&reading.layers, known) {
            match drawing.layer_index(name).and_then(|at| chosen.get_mut(at)) {
                Some(flag) => *flag = true,
                None => unknown.push(name.clone()),
            }
        }
        if !unknown.is_empty() {
            let known: Vec<&str> = drawing
                .layers
                .iter()
                .map(|l| l.name.as_str())
                .take(50)
                .collect();
            return Err(bad(
                "layers",
                format!(
                    "the file has no layer {}; its layers are: {}",
                    unknown.join(", "),
                    known.join("; ")
                ),
                format!(
                    "die Datei hat keine Ebene {}; ihre Ebenen sind: {}",
                    unknown.join(", "),
                    known.join("; ")
                ),
            ));
        }
    }
    // The layers that are kept, with new numbers.
    let mut layers = Vec::new();
    let mut offsets = Vec::new();
    let mut renumbered = vec![None; chosen.len()];
    for (at, (layer, on)) in drawing.layers.iter().zip(&chosen).enumerate() {
        if *on && layer.count > 0 && layers.len() < crate::plan_data::MAX_LAYERS {
            if let Some(slot) = renumbered.get_mut(at) {
                *slot = u32::try_from(layers.len()).ok();
            }
            layers.push(LayerInfo {
                name: clean(&layer.name, 200),
                colour: [layer.color.r, layer.color.g, layer.color.b],
            });
            offsets.push([layer.offset.x, layer.offset.y]);
        }
    }
    let mut groups: Vec<Group> = Vec::new();
    let mut by_key: HashMap<(u32, [u8; 3]), usize> = HashMap::new();
    let mut texts = Vec::new();
    let (mut points, mut lost, mut texts_lost) = (0_usize, 0_usize, 0_usize);
    for entity in &drawing.entities {
        let Some(layer) = renumbered.get(entity.layer).copied().flatten() else {
            continue;
        };
        let colour = [entity.color.r, entity.color.g, entity.color.b];
        match &entity.shape {
            Shape::Text(text) => {
                if !reading.texts {
                    continue;
                }
                let at = [quantise(text.position.x), quantise(text.position.y)];
                let height = quantise(text.height).and_then(|h| u32::try_from(h).ok());
                match (at, height) {
                    ([Some(x), Some(y)], Some(height)) if texts.len() < MAX_TEXTS => {
                        texts.push(PlanText {
                            layer,
                            at: [x, y],
                            height,
                            rotation: if text.rotation.is_finite() {
                                text.rotation
                            } else {
                                0.0
                            },
                            anchor: anchor_code(text.anchor),
                            text: clean(&text.content, 500),
                        });
                    }
                    _ => texts_lost += 1,
                }
            }
            Shape::Point(_) => {}
            shape => {
                for path in shape.to_paths(reading.tolerance) {
                    let mut chain: Vec<[i32; 2]> = Vec::with_capacity(path.points.len());
                    let mut out_of_reach = false;
                    for point in &path.points {
                        match (quantise(point.x), quantise(point.y)) {
                            (Some(x), Some(y)) => {
                                if chain.last() != Some(&[x, y]) {
                                    chain.push([x, y]);
                                }
                            }
                            _ => out_of_reach = true,
                        }
                    }
                    let mut closed = path.closed;
                    if closed && chain.len() > 1 && chain.first() == chain.last() {
                        chain.pop();
                    }
                    if closed && chain.len() < 3 {
                        closed = false;
                    }
                    if out_of_reach || chain.len() < 2 {
                        lost += usize::from(out_of_reach);
                        continue;
                    }
                    points += chain.len();
                    if points > MAX_PLAN_POINTS {
                        return Err(refused(
                            format!(
                                "This plan has more than {MAX_PLAN_POINTS} points. Take fewer layers or a plan with less detail."
                            ),
                            format!(
                                "Dieser Plan hat mehr als {MAX_PLAN_POINTS} Punkte. Weniger Ebenen nehmen oder einen Plan mit weniger Einzelheiten."
                            ),
                        ));
                    }
                    let key = (layer, colour);
                    let index = match by_key.get(&key) {
                        Some(index) => *index,
                        None if groups.len() < MAX_GROUPS => {
                            groups.push(Group {
                                layer,
                                colour,
                                ..Group::default()
                            });
                            by_key.insert(key, groups.len() - 1);
                            groups.len() - 1
                        }
                        None => groups.len() - 1,
                    };
                    if let Some(group) = groups.get_mut(index) {
                        group.points.extend_from_slice(&chain);
                        group
                            .ends
                            .push(u32::try_from(group.points.len()).unwrap_or(u32::MAX));
                        group.closed.push(closed);
                    }
                }
            }
        }
    }
    let data = PlanData::new(layers, groups, texts);
    if data.chain_count() == 0 && data.texts.is_empty() {
        let is_choice = !reading.layers.is_empty() || !chosen.iter().all(|chosen| *chosen);
        // What the reader left out may be all there was.
        let nothing = |en: &str, de: &str| {
            let of_unit = drawing.units.warning.as_ref();
            let notes = drawing.notes.iter().filter(|note| Some(*note) != of_unit);
            let (mut en, mut de) = (en.to_owned(), de.to_owned());
            for note in notes.take(MAX_REASONS) {
                en = format!("{en} {}", note.en);
                de = format!("{de} {}", note.de);
            }
            refused(en, de)
        };
        return Err(if lost + texts_lost > 0 {
            refused(
                "Everything in this file lies too far from the origin.",
                "Alles in dieser Datei liegt zu weit vom Nullpunkt entfernt.",
            )
        } else if is_choice {
            nothing(
                "There is nothing to show in the chosen layers of this file.",
                "In den gewählten Ebenen dieser Datei gibt es nichts zu zeigen.",
            )
        } else {
            nothing(
                "There is nothing to show in this file.",
                "In dieser Datei gibt es nichts zu zeigen.",
            )
        });
    }
    // The reader's remark about the unit is said once, in words that name the other choices if
    // there is a width to name them with.
    let warning = drawing.units.warning.as_ref();
    let unit = unit_note(&drawing.units).or_else(|| warning.cloned().map(note));
    let others = drawing.notes.iter().filter(|note| Some(*note) != warning);
    let mut details: Vec<Message> = others.cloned().map(note).collect();
    if lost > 0 {
        details.push(Message::new(
            format!(
                "{lost} {} too far from the origin and {} left out.",
                plural(lost, "line lies", "lines lie"),
                plural(lost, "was", "were")
            ),
            format!(
                "{lost} {} zu weit vom Nullpunkt entfernt und {} weggelassen.",
                plural(lost, "Linie liegt", "Linien liegen"),
                plural(lost, "wurde", "wurden")
            ),
        ));
    }
    if texts_lost > 0 {
        details.push(Message::new(
            format!(
                "{texts_lost} {} left out (too many or out of reach).",
                plural(texts_lost, "text was", "texts were")
            ),
            format!(
                "{texts_lost} {} weggelassen (zu viele oder zu weit entfernt).",
                plural(texts_lost, "Text wurde", "Texte wurden")
            ),
        ));
    }
    let lacking = match details.as_slice() {
        [] => None,
        [only] => Some(only.clone()),
        _ => Some(Message::new(
            "What of the plan is missing or not sure is among the messages.",
            "Was vom Plan fehlt oder unsicher ist, steht in den Meldungen.",
        )),
    };
    if details.len() == 1 {
        details.clear();
    }
    let facts = json!({
        "unit": unit_key(drawing.units.used),
        "layers": data.layers.iter().map(|l| l.name.clone()).collect::<Vec<_>>(),
        "chains": data.chain_count(),
        "points": data.point_count(),
        "texts": data.texts.len(),
    });
    if offsets.iter().all(|offset| *offset == [0.0, 0.0]) {
        offsets.clear();
    }
    Ok(Read {
        data,
        hidden: Vec::new(),
        offsets,
        sheet: false,
        notes: unit.into_iter().chain(lacking).collect(),
        details,
        facts,
    })
}

fn too_many(plans: &Plans, adding: usize) -> Option<CommandError> {
    if plans.items.len() >= MAX_PLANS {
        return Some(refused(
            format!("A drawing may hold {MAX_PLANS} plans at most."),
            format!("Eine Zeichnung kann höchstens {MAX_PLANS} Pläne enthalten."),
        ));
    }
    if plans.total_points() + adding > MAX_TOTAL_POINTS {
        return Some(refused(
            "The plans of this drawing would have too many points together. Delete a plan first.",
            "Die Pläne dieser Zeichnung hätten zusammen zu viele Punkte. Erst einen Plan löschen.",
        ));
    }
    None
}

fn stem(path: &Path) -> String {
    path.file_stem()
        .map(|s| clean(&s.to_string_lossy(), 200))
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "Plan".to_owned())
}

/// The plan with what the command says about it. It goes where it fits what is `around`, or stays at
/// `placement` if that is not given.
fn placed(
    id: u64,
    name: String,
    placement: Placement,
    read: Read,
    around: Option<Around<'_>>,
) -> (PlanItem, Outcome) {
    let mut item = PlanItem::new(id, name, placement, read.data);
    item.hidden = read.hidden;
    item.offsets = read.offsets;
    let (mut notes, mut details) = (read.notes, read.details);
    let mut place = "given";
    if let Some(around) = around {
        let laid = around.place(&item, read.sheet);
        item.placement = laid.placement;
        place = laid.place;
        notes.splice(0..0, laid.note);
        details.extend(notes.drain(3.min(notes.len())..));
    }
    let width = item
        .shown_extent()
        .map(|(low, high)| (high[0] - low[0]).max(high[1] - low[1]));
    let facts = [
        ("plan", json!(id)),
        ("width", json!(width)),
        ("offset", json!(item.offset())),
        ("place", json!(place)),
        ("shift", json!(item.placement.shift)),
    ];
    let said = Outcome {
        notes,
        details,
        value: with(read.facts, facts),
        ..Outcome::default()
    };
    (item, said)
}

impl Session {
    fn import_dxf(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let path = PathBuf::from(need(args.text("path"), "path")?);
        let placement = placement_of(args)?;
        // A wall plane was chosen for this plan, and who keeps the origin wants it nowhere else.
        let fixed = !placement.is_ground() || args.choice("origin") == Some("keep");
        let read = read_plan(&path, &Reading::of(args))?;
        let name = match args.text("name") {
            Some(name) if !clean(name, 200).is_empty() => clean(name, 200),
            _ => stem(&path),
        };
        self.lay_plan(name, placement, read, fixed)
    }

    /// `file.import_cadwork` of a 2D plan: on the ground under the model.
    pub(crate) fn import_cadwork_plan(&mut self, path: &Path) -> Result<Outcome, CommandError> {
        let read = read_plan(path, &Reading::plain())?;
        self.lay_plan(stem(path), Placement::ground(0.0), read, false)
    }

    fn lay_plan(
        &mut self,
        name: String,
        placement: Placement,
        read: Read,
        fixed: bool,
    ) -> Result<Outcome, CommandError> {
        let plans = &self.history.state().plans;
        if let Some(error) = too_many(plans, read.data.point_count()) {
            return Err(error);
        }
        let id = plans
            .free_id()
            .ok_or_else(|| refused("No number is free.", "Keine Nummer ist frei."))?;
        let around = (!fixed).then(|| Around {
            parts: self.ground_of_parts(),
            plans: &plans.items,
        });
        let (item, said) = placed(id, name, placement, read, around);
        let mut outcome = self.edit(
            Message::new("Lay plan under the model", "Plan unterlegen"),
            None,
            move |doc, outcome| {
                doc.plans.items.push(Arc::new(item));
                outcome.value = said.value;
                Ok(())
            },
        )?;
        outcome.notes.extend(said.notes);
        outcome.details.extend(said.details);
        Ok(outcome)
    }

    /// `file.open` of a DXF file or a cadwork 2D plan: a new drawing with the plan under it.
    pub(crate) fn open_plan(&mut self, path: &Path) -> Result<Outcome, CommandError> {
        let read = read_plan(path, &Reading::plain())?;
        let empty = Around::default();
        let (item, said) = placed(1, stem(path), Placement::ground(0.0), read, Some(empty));
        let mut doc = Doc::default();
        doc.plans.items.push(Arc::new(item));
        let opened = Opened {
            doc,
            ..Opened::default()
        };
        self.start_with(opened, false, None);
        Ok(said)
    }

    fn plan_id(&self, args: &Args) -> Result<u64, CommandError> {
        let plans = &self.history.state().plans;
        match args.count("plan") {
            Some(id) => {
                let id = id as u64;
                plans.get(id).map(|_| id).ok_or_else(|| {
                    bad(
                        "plan",
                        format!("there is no plan {id}"),
                        format!("es gibt keinen Plan {id}"),
                    )
                })
            }
            None => match plans.items.as_slice() {
                [only] => Ok(only.id),
                _ => Err(bad(
                    "plan",
                    "name the plan, there is more than one",
                    "Der Plan muss genannt werden, es gibt mehr als einen",
                )),
            },
        }
    }

    fn plan_move(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let id = self.plan_id(args)?;
        let from = need(args.vector("from"), "from")?;
        let to = need(args.vector("to"), "to")?;
        let turn = args.number("turn").unwrap_or(0.0);
        let Some(item) = self.history.state().plans.get(id) else {
            return Err(bad("plan", "unknown plan", "unbekannter Plan"));
        };
        let place = &item.placement;
        let mut moved = place.moved(place.world_plane_of(from), place.world_plane_of(to), turn);
        moved.turn = (moved.turn + std::f64::consts::PI).rem_euclid(std::f64::consts::TAU)
            - std::f64::consts::PI;
        if !moved.is_sound() {
            return Err(refused(
                "The plan would lie too far out.",
                "Der Plan läge zu weit draußen.",
            ));
        }
        self.change_plan(
            id,
            Message::new("Move plan", "Plan verschieben"),
            move |item| item.placement = moved,
        )
    }

    fn plan_edit(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let id = self.plan_id(args)?;
        let (visible, height) = (args.flag("visible"), args.number("height"));
        let name = args.text("name").map(|n| clean(n, 200));
        let shown = args.text("layers").map(names_of);
        if visible.is_none() && height.is_none() && name.is_none() && shown.is_none() {
            return Err(bad(
                "visible",
                "nothing to change is given",
                "Es ist nichts zu ändern angegeben",
            ));
        }
        let Some(item) = self.history.state().plans.get(id) else {
            return Err(bad("plan", "unknown plan", "unbekannter Plan"));
        };
        let mut hidden = item.hidden.clone();
        if let Some(shown) = &shown {
            let layers = &item.data.layers;
            let shown = whole_names(shown, layers.iter().map(|l| l.name.as_str()));
            hidden.clear();
            if !shown.iter().any(|name| name == "*") {
                let find = |name: &String| {
                    layers
                        .iter()
                        .position(|l| l.name.eq_ignore_ascii_case(name))
                };
                let unknown: Vec<&String> = shown.iter().filter(|n| find(n).is_none()).collect();
                if !unknown.is_empty() {
                    let names: Vec<&str> =
                        layers.iter().map(|l| l.name.as_str()).take(50).collect();
                    let list = unknown
                        .iter()
                        .map(|n| n.as_str())
                        .collect::<Vec<_>>()
                        .join(", ");
                    return Err(bad(
                        "layers",
                        format!(
                            "the plan has no layer {list}; its layers are: {}",
                            names.join("; ")
                        ),
                        format!(
                            "der Plan hat keine Ebene {list}; seine Ebenen sind: {}",
                            names.join("; ")
                        ),
                    ));
                }
                for (at, _) in layers.iter().enumerate() {
                    let listed = shown.iter().any(|n| find(n) == Some(at));
                    if !listed {
                        hidden.push(at as u32);
                    }
                }
            }
        }
        self.change_plan(
            id,
            Message::new("Change plan", "Plan ändern"),
            move |item| {
                if let Some(visible) = visible {
                    item.visible = visible;
                }
                if let Some(height) = height {
                    item.placement.origin.z = height;
                }
                if let Some(name) = name {
                    item.name = name;
                }
                if shown.is_some() {
                    item.hidden = hidden;
                }
            },
        )
    }

    fn change_plan(
        &mut self,
        id: u64,
        name: Message,
        change: impl FnOnce(&mut PlanItem),
    ) -> Result<Outcome, CommandError> {
        self.edit(name, None, move |doc, outcome| {
            let slot = doc
                .plans
                .items
                .iter_mut()
                .find(|item| item.id == id)
                .ok_or_else(|| refused("The plan is gone.", "Der Plan ist weg."))?;
            let mut item = slot.changed();
            change(&mut item);
            *slot = Arc::new(item);
            outcome.value = json!({ "plan": id });
            Ok(())
        })
    }

    fn plan_delete(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let id = self.plan_id(args)?;
        self.edit(
            Message::new("Delete plan", "Plan löschen"),
            None,
            move |doc, outcome| {
                doc.plans.items.retain(|item| item.id != id);
                outcome.value = json!({ "plan": id });
                Ok(())
            },
        )
    }

    fn plan_outline(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let id = self.plan_id(args)?;
        let Some(item) = self.history.state().plans.get(id).cloned() else {
            return Err(bad("plan", "unknown plan", "unbekannter Plan"));
        };
        let layer = args
            .text("layer")
            .map(|l| clean(l, 200))
            .filter(|l| !l.is_empty());
        let tolerance = need(args.number("join_tolerance"), "join_tolerance")?;
        let found = find_outline(&item, layer.as_deref(), args.vector("at"), tolerance)?;
        let to_json = |ring: &[DVec2]| -> Vec<Value> {
            ring.iter()
                .map(|p| json!(item.placement.world([p.x, p.y]).to_array()))
                .collect()
        };
        let mut params = serde_json::Map::new();
        params.insert("points".into(), Value::Array(to_json(&found.outer)));
        // What nobody says is left to the settings, as it is for the material.
        if let Some(thickness) = args.given_number("thickness") {
            params.insert("thickness".into(), json!(thickness));
        }
        if !found.holes.is_empty() {
            let holes = found.holes.iter().map(|h| Value::Array(to_json(h)));
            params.insert("holes".into(), Value::Array(holes.collect()));
        }
        for key in ["name", "material"] {
            if let Some(text) = args.text(key) {
                params.insert(key.into(), json!(text));
            }
        }
        let params = Value::Object(params);
        let mut outcome = self
            .run("panel.outline", &params)
            .map_err(|error| match error {
                CommandError::BadParameter { message, .. } => CommandError::Refused(message),
                other => other,
            })?;
        outcome.value = with(
            std::mem::take(&mut outcome.value),
            [
                ("plan", json!(id)),
                ("holes", json!(found.holes.len())),
                ("area", json!(found.area)),
            ],
        );
        outcome.notes.extend(found.notes);
        Ok(outcome)
    }
}

/// The plane and its placement from the parameters of an import.
fn placement_of(args: &Args) -> Result<Placement, CommandError> {
    match args.choice("plane") {
        Some("wall") => {
            let origin = need_wall(args.vector("plane_origin"), "plane_origin")?;
            let x = need_wall(args.vector("plane_x"), "plane_x")?;
            let y = need_wall(args.vector("plane_y"), "plane_y")?;
            Placement::in_plane(origin, x, y)
                .filter(Placement::is_sound)
                .ok_or_else(|| {
                    bad(
                        "plane_y",
                        "must not run along plane_x",
                        "darf nicht entlang plane_x liegen",
                    )
                })
        }
        _ => Ok(Placement::ground(need(args.number("height"), "height")?)),
    }
}

fn need_wall(value: Option<DVec3>, name: &str) -> Result<DVec3, CommandError> {
    value.ok_or_else(|| {
        bad(
            name,
            "a wall plane needs plane_origin, plane_x and plane_y",
            "Eine Wandebene braucht plane_origin, plane_x und plane_y",
        )
    })
}

struct Found {
    outer: Vec<DVec2>,
    holes: Vec<Vec<DVec2>>,
    area: f64,
    notes: Vec<Message>,
}

fn area_of(ring: &[DVec2]) -> f64 {
    let next = ring.iter().cycle().skip(1);
    0.5 * ring
        .iter()
        .zip(next)
        .map(|(a, b)| a.x * b.y - b.x * a.y)
        .sum::<f64>()
        .abs()
}

/// Even-odd test of a point against a ring.
fn contains(ring: &[DVec2], point: DVec2) -> bool {
    let next = ring.iter().cycle().skip(1);
    let mut inside = false;
    for (a, b) in ring.iter().zip(next) {
        if (a.y > point.y) != (b.y > point.y)
            && point.x < (b.x - a.x) * (point.y - a.y) / (b.y - a.y) + a.x
        {
            inside = !inside;
        }
    }
    inside
}

/// Whether the ring `inner` lies inside `outer`: some of its corners do, and it is the smaller.
fn encloses(outer: &[DVec2], outer_area: f64, inner: &[DVec2], inner_area: f64) -> bool {
    if inner_area >= outer_area {
        return false;
    }
    let probes = [inner.first(), inner.get(inner.len() / 2), inner.last()];
    probes
        .into_iter()
        .flatten()
        .all(|corner| contains(outer, *corner))
}

/// Joins the lines of the plan into closed outlines and chooses one with its holes.
fn find_outline(
    item: &PlanItem,
    layer: Option<&str>,
    at: Option<DVec3>,
    tolerance: f64,
) -> Result<Found, CommandError> {
    let wanted = match layer {
        Some(name) => {
            let found = item
                .data
                .layers
                .iter()
                .position(|l| l.name.eq_ignore_ascii_case(name));
            Some(found.ok_or_else(|| {
                let names: Vec<&str> = item
                    .data
                    .layers
                    .iter()
                    .map(|l| l.name.as_str())
                    .take(50)
                    .collect();
                bad(
                    "layer",
                    format!(
                        "the plan has no layer {name}; its layers are: {}",
                        names.join("; ")
                    ),
                    format!(
                        "der Plan hat keine Ebene {name}; seine Ebenen sind: {}",
                        names.join("; ")
                    ),
                )
            })?)
        }
        None => None,
    };
    let mut shapes = Vec::new();
    for group in &item.data.groups {
        let shown = item.layer_shown(group.layer);
        let right = wanted.is_none_or(|w| w == group.layer as usize);
        if !(shown && right) {
            continue;
        }
        for (chain, closed) in group.chains() {
            let vertices = chain
                .iter()
                .map(|p| Vertex {
                    pos: DVec3::new(f64::from(p[0]) * UNIT, f64::from(p[1]) * UNIT, 0.0),
                    bulge: 0.0,
                })
                .collect();
            shapes.push(Shape::Polyline(Polyline {
                vertices,
                closed,
                normal: DVec3::Z,
            }));
        }
    }
    let joined = outlines_from(shapes.iter(), tolerance, 0.5);
    let mut rings: Vec<Vec<DVec2>> = Vec::new();
    for outline in joined.closed.iter().take(5_000) {
        let mut ring: Vec<DVec2> = Vec::new();
        for vertex in &outline.vertices {
            let point = DVec2::new(vertex.pos.x, vertex.pos.y);
            if ring.last().is_none_or(|last| last.distance(point) > 1e-6) {
                ring.push(point);
            }
        }
        if ring.len() > 1
            && ring
                .first()
                .zip(ring.last())
                .is_some_and(|(a, b)| a.distance(*b) <= 1e-6)
        {
            ring.pop();
        }
        if ring.len() >= 3 {
            rings.push(ring);
        }
    }
    let areas: Vec<f64> = rings.iter().map(|r| area_of(r)).collect();
    let none = || {
        refused(
            format!(
                "No closed outline was found ({} open {}). Close the gaps in the plan or raise the tolerance.",
                joined.open.len(),
                plural(joined.open.len(), "chain", "chains")
            ),
            format!(
                "Es wurde kein geschlossener Umriss gefunden ({} {}). Die Lücken im Plan schließen oder die Toleranz erhöhen.",
                joined.open.len(),
                plural(joined.open.len(), "offener Linienzug", "offene Linienzüge")
            ),
        )
    };
    let mut notes = Vec::new();
    let outer = match at {
        Some(point) => {
            let plane = item.placement.world_plane_of(point);
            let here = item.placement.plan_of(plane);
            let here = DVec2::new(here[0], here[1]);
            rings
                .iter()
                .zip(&areas)
                .enumerate()
                .filter(|(_, (ring, _))| contains(ring, here))
                .min_by(|a, b| a.1.1.total_cmp(b.1.1))
                .map(|(index, _)| index)
                .ok_or_else(none)?
        }
        None => {
            // The largest of those that lie inside no other.
            let free: Vec<usize> = (0..rings.len())
                .filter(|i| {
                    !rings
                        .iter()
                        .zip(&areas)
                        .enumerate()
                        .any(|(j, (outer, outer_area))| {
                            j != *i
                                && rings.get(*i).zip(areas.get(*i)).is_some_and(
                                    |(inner, inner_area)| {
                                        encloses(outer, *outer_area, inner, *inner_area)
                                    },
                                )
                        })
                })
                .collect();
            if free.len() > 1 {
                let count = free.len();
                notes.push(Message::new(
                    format!("There are {count} separate outlines; the largest was taken. Name a point inside the one you want."),
                    format!("Es gibt {count} getrennte Umrisse; der größte wurde genommen. Ein Punkt im gewünschten Umriss wählt ihn aus."),
                ));
            }
            free.into_iter()
                .max_by(|a, b| {
                    let (a, b) = (
                        areas.get(*a).copied().unwrap_or(0.0),
                        areas.get(*b).copied().unwrap_or(0.0),
                    );
                    a.total_cmp(&b)
                })
                .ok_or_else(none)?
        }
    };
    let (Some(outer_ring), Some(outer_area)) = (rings.get(outer), areas.get(outer).copied()) else {
        return Err(none());
    };
    // Holes: the outlines inside it that lie in no other outline inside it.
    let inside: Vec<usize> = (0..rings.len())
        .filter(|i| {
            *i != outer
                && rings
                    .get(*i)
                    .zip(areas.get(*i))
                    .is_some_and(|(ring, area)| encloses(outer_ring, outer_area, ring, *area))
        })
        .collect();
    let holes: Vec<Vec<DVec2>> = inside
        .iter()
        .filter(|i| {
            !inside.iter().any(|j| {
                j != *i
                    && rings
                        .get(*j)
                        .zip(areas.get(*j))
                        .zip(rings.get(**i).zip(areas.get(**i)))
                        .is_some_and(|((outer, outer_area), (inner, inner_area))| {
                            encloses(outer, *outer_area, inner, *inner_area)
                        })
            })
        })
        .filter_map(|i| rings.get(*i).cloned())
        .collect();
    let hole_area: f64 = holes.iter().map(|h| area_of(h)).sum();
    Ok(Found {
        outer: outer_ring.clone(),
        area: outer_area - hole_area,
        holes,
        notes,
    })
}

impl Plans {
    /// For the viewport: the plans that are switched on.
    pub fn scene(&self) -> Vec<ScenePlan> {
        self.items
            .iter()
            .filter(|item| item.visible)
            .map(|item| {
                let picture = item.picture();
                ScenePlan {
                    id: item.id,
                    name: item.name.clone(),
                    groups: picture.groups,
                    texts: picture.texts,
                }
            })
            .collect()
    }

    pub fn views(&self) -> Vec<PlanView> {
        self.items
            .iter()
            .map(|item| {
                let place = &item.placement;
                let extent = item.data.extent().map(|(low, high)| {
                    let corners = [
                        [low[0], low[1]],
                        [high[0], low[1]],
                        [high[0], high[1]],
                        [low[0], high[1]],
                    ]
                    .map(|c| place.plane_of(c));
                    let from = |f: fn(f64, f64) -> f64, axis: usize| {
                        corners
                            .iter()
                            .filter_map(|c| c.get(axis).copied())
                            .reduce(f)
                            .unwrap_or(0.0)
                    };
                    (
                        [from(f64::min, 0), from(f64::min, 1)],
                        [from(f64::max, 0), from(f64::max, 1)],
                    )
                });
                let mut chains = vec![0_usize; item.data.layers.len()];
                for group in &item.data.groups {
                    if let Some(count) = chains.get_mut(group.layer as usize) {
                        *count += group.ends.len();
                    }
                }
                let layers = item
                    .data
                    .layers
                    .iter()
                    .zip(chains)
                    .enumerate()
                    .map(|(at, (layer, chains))| PlanLayerView {
                        name: layer.name.clone(),
                        colour: format!(
                            "#{:02x}{:02x}{:02x}",
                            layer.colour[0], layer.colour[1], layer.colour[2]
                        ),
                        shown: item.layer_shown(at as u32),
                        chains,
                    })
                    .collect();
                PlanView {
                    id: item.id,
                    name: item.name.clone(),
                    visible: item.visible,
                    origin: place.origin.to_array(),
                    x: place.x.to_array(),
                    y: place.y.to_array(),
                    shift: place.shift,
                    turn: place.turn,
                    extent,
                    layers,
                    points: item.data.point_count(),
                    texts: item.data.texts.len(),
                }
            })
            .collect()
    }
}

/// The code of a text's anchor as the plan keeps it: row * 3 + column.
fn anchor_code(anchor: Anchor) -> u8 {
    match anchor {
        Anchor::BaselineLeft => 0,
        Anchor::BaselineCenter => 1,
        Anchor::BaselineRight => 2,
        Anchor::BottomLeft => 3,
        Anchor::BottomCenter => 4,
        Anchor::BottomRight => 5,
        Anchor::MiddleLeft => 6,
        Anchor::MiddleCenter => 7,
        Anchor::MiddleRight => 8,
        Anchor::TopLeft => 9,
        Anchor::TopCenter => 10,
        Anchor::TopRight => 11,
    }
}
