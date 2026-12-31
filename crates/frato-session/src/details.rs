//! The commands for groups of construction details. What a group is stands in `detail_groups.rs`, what the
//! commands for walls take from one in `detail_use.rs`. Specification: `docs/specs/details.md`, section 3.

use std::collections::BTreeMap;
use std::path::PathBuf;

use frato_command::{
    Choice, CommandError, CommandGroup, CommandSpec, Fallback, Language, Message, Outcome,
    ParamKind, ParamSpec, Text, plural,
};
use frato_wall::{
    Backing, BuildUp, Chosen, Details, OpeningRules, PlateRules, RoofJointRules, Runs, ScrewRule,
    Situation, TeeRules, Wall, WallId,
};
use serde_json::{Map, Value, json};

use crate::commands::refused;
use crate::constructions::{Change, Constructions, rework};
use crate::detail_drawing::samples_follow;
use crate::detail_files;
use crate::detail_groups::{
    Group, MAX_GROUPS, fresh_id, fresh_number, is_shipped, shipped_by_id, situation_name,
    situation_of,
};
use crate::detail_use::{Users, checked_name, is_none, roofs_with, too_many, walls_with};
use crate::doc::Doc;
use crate::floor_elements::check_widest;
use crate::foot_batten_rules;
use crate::modules::Module;
use crate::naming;
use crate::params::{Args, bad, need};
use crate::recipe::{Plans, Recipe};
use crate::roof_elements::{
    OF_ROOF_JOINTS, RAFTERS_AT_JOINT, WIDEST, WIDTHS_OF_ROOF, roof_joint_values, set_roof_joint,
};
use crate::screw_rules::{self, Given};
use crate::session::Session;
use crate::sheet_rules::unusable;
use crate::specs::{ELEMENTS, choice, p, spec, t};
use crate::usual_buildings::UsualElements;
use crate::wall_layers;
use crate::walls::{
    Otherwise, count, count_from_zero, flag, length, one_of, plans_of, walls_mut, walls_of,
};
use crate::window_details;

pub(crate) static MODULE: Module = Module {
    specs: SPECS,
    run: |session, id, args| {
        // Another window may have written to it.
        session.profile.read();
        match id {
            "detail.choose" => session.detail_choose(args),
            "detail.save" => session.detail_save(args),
            "detail.rule" => session.detail_rule(args),
            "detail.delete" => session.detail_delete(args),
            "file.export_details" => session.export_details(args),
            "file.import_details" => session.import_details(args),
            _ => Err(CommandError::Unknown(id.to_owned())),
        }
    },
    available: |_, _, _| Ok(()),
};

const NAME: ParamSpec = p(
    "name",
    "Name of the group",
    "Name der Gruppe",
    ParamKind::Text,
    Fallback::Required,
);
const PATH: ParamSpec = p("path", "File", "Datei", ParamKind::Path, Fallback::Required);

const SITUATIONS: [Choice; 11] = [
    choice("end", "Free end", "Wandende"),
    choice("corner", "Corner", "Ecke"),
    choice("inner_corner", "Inner corner", "Innenecke"),
    choice("tee", "Wall at a wall", "T-Stoß"),
    choice("window", "Window", "Fenster"),
    choice("door", "Door", "Tür"),
    choice("joint", "Joint between elements", "Elementstoß"),
    choice("roof_joint", "Joint between roof elements", "Dachstoß"),
    choice("foot", "Foot", "Wandfuß"),
    choice("on_wall", "Wall on a wall", "Wand auf Wand"),
    choice("head", "Head", "Wandkopf"),
];
const RUNS: [Choice; 3] = [
    choice("first", "Drawn first", "Zuerst gezeichnete"),
    choice("longer", "Longer one", "Längere"),
    choice("shorter", "Shorter one", "Kürzere"),
];
const BASES: [Choice; 5] = [
    choice("none", "None", "Keine"),
    choice("upright", "Stud like the others", "Ständer wie die anderen"),
    Choice {
        also: &["flach"],
        ..choice("flat", "Stud lying flat", "Ständer flach")
    },
    choice("pair", "Pair of studs", "Zwei Ständer"),
    choice("noggings", "Noggings", "Riegel"),
];
const LINTELS: [Choice; 2] = [
    choice("on_edge", "On edge", "Hochkant"),
    choice("flat", "Flat", "Flach"),
];

pub(crate) const LONGEST: ParamSpec = length(
    "longest",
    "Greatest element length (0 for any)",
    "Größte Elementlänge (0 für beliebig)",
);
pub(crate) const HEAVIEST: ParamSpec = p(
    "heaviest",
    "Greatest element weight in kg (0 for any)",
    "Größtes Elementgewicht in kg (0 für beliebig)",
    ParamKind::Number,
    Fallback::Optional,
);
pub(crate) const GAP: ParamSpec = length("gap", "Distance between them", "Abstand dazwischen");
pub(crate) const SHEET_LAP: ParamSpec = length(
    "sheet_lap",
    "Outer layers lap over the joint by",
    "Überstand der äußeren Schichten am Stoß",
);
pub(crate) const SHEET_LAP_INSIDE: ParamSpec = length(
    "sheet_lap_inside",
    "Inner layers lap over the joint by",
    "Überstand der inneren Schichten am Stoß",
);
pub(crate) const PLATE_LAP: ParamSpec = length(
    "plate_lap",
    "Joints of the upper top plate beside it by",
    "Versatz der Stöße im oberen Rähm",
);

/// Whether the windows go along with an element.
pub(crate) const WINDOWS: ParamSpec = p(
    "windows",
    "Windows and doors are put in",
    "Fenster und Türen einbauen",
    ParamKind::Choice(&FITTED),
    Fallback::Optional,
);
static FITTED: [Choice; 2] = [
    choice("workshop", "In the workshop", "In der Halle"),
    choice("site", "On the building site", "Erst auf der Baustelle"),
];

pub(crate) const fn text(name: &'static str, en: &'static str, de: &'static str) -> ParamSpec {
    p(name, en, de, ParamKind::Text, Fallback::Optional)
}

static SPECS: &[CommandSpec] = &[
    spec(
        "detail.choose",
        t("detailgroup", "detailgruppe"),
        t("Choose detail group", "Detailgruppe wählen"),
        t(
            "Says with which group of construction details new walls are built: corners, tees, windows, doors, foot and head, and the build-up. New roofs are divided into elements if the group says how. Walls and roofs that are there stay as they are; `walldata` and `roofdata` give them another group. With `none`, new walls get the usual rules.",
            "Legt fest, mit welcher Gruppe von Konstruktionsdetails neue Wände gebaut werden: Ecken, T-Stöße, Fenster, Türen, Fuß und Kopf, dazu der Aufbau. Neue Dächer werden in Elemente geteilt, wenn die Gruppe sagt, wie. Wände und Dächer, die es schon gibt, bleiben, wie sie sind; `wanddaten` und `dachdaten` geben ihnen eine andere Gruppe. Mit `ohne` bekommen neue Wände die üblichen Regeln.",
        ),
        CommandGroup::Modify,
        None,
        &[NAME],
    ),
    spec(
        "detail.save",
        t("keepdetails", "detailsmerken"),
        t("Keep details", "Details merken"),
        t(
            "Makes a group of details from the rules and layers of a wall, or gives a group that is there those of the wall. With the name alone, a group of this drawing is kept for all drawings.",
            "Macht aus den Regeln und Schichten einer Wand eine Detailgruppe oder gibt sie einer Gruppe, die es schon gibt. Mit dem Namen allein wird eine Gruppe dieser Zeichnung für alle Zeichnungen aufgehoben.",
        ),
        CommandGroup::Modify,
        None,
        &[
            NAME,
            ELEMENTS,
            count("wall", "Number of the wall", "Nummer der Wand"),
            text("new_name", "New name", "Neuer Name"),
            text("note", "Remark", "Bemerkung"),
            text(
                "layers",
                "Layers of outer walls, from the inside to the outside (panel 15 OSB; studs 160; panel 60 Wood fibre)",
                "Schichten der Außenwände, von innen nach außen (platte 15 OSB; ständer 160; platte 60 Holzfaser)",
            ),
            text(
                "inner_layers",
                "Layers of inner walls (panel 12.5 Gypsum board; studs 100; panel 12.5 Gypsum board)",
                "Schichten der Innenwände (platte 12,5 Gipsplatte; ständer 100; platte 12,5 Gipsplatte)",
            ),
        ],
    ),
    spec(
        "detail.rule",
        t("detailrule", "detailregel"),
        t("Change detail", "Detail ändern"),
        t(
            "Changes the rules of one detail of a group; whatever is not given stays. With a name of its own a detail is added to a situation, to be chosen for single places. Walls and roofs keep what they were built with until they get the group again.",
            "Ändert die Regeln eines Details einer Gruppe; was nicht angegeben ist, bleibt. Mit einem eigenen Namen kommt zu einer Stelle ein weiteres Detail dazu, das sich für einzelne Stellen wählen lässt. Wände und Dächer behalten, womit sie gebaut sind, bis sie die Gruppe erneut bekommen.",
        ),
        CommandGroup::Modify,
        None,
        &[
            NAME,
            p(
                "situation",
                "Situation",
                "Stelle",
                ParamKind::Choice(&SITUATIONS),
                Fallback::Required,
            ),
            text(
                "detail",
                "Name of the detail (the usual one if nothing is said)",
                "Name des Details (das übliche, wenn nichts angegeben ist)",
            ),
            one_of(
                "runs",
                "Wall that runs through",
                "Durchlaufende Wand",
                &RUNS,
            ),
            count_from_zero("studs", "Studs at the end", "Ständer am Ende"),
            GAP,
            one_of("base", "Nailing base", "Nagelbasis", &BASES),
            length(
                "reach",
                "How far the nailing base stands out",
                "Überstand der Nagelbasis",
            ),
            length("every", "Spacing of noggings", "Abstand der Riegel"),
            count_from_zero(
                "kings",
                "Studs beside it, on each side",
                "Öffnungsständer je Seite",
            ),
            count_from_zero(
                "jacks",
                "Studs under the lintel, on each side",
                "Sturzständer je Seite",
            ),
            one_of("lintel", "Lintel", "Sturz", &LINTELS),
            length("lintel_width", "Width of lintels", "Sturzbreite"),
            length("lintel_height", "Height of lintels", "Sturzhöhe"),
            count("lintel_pieces", "Timbers per lintel", "Hölzer je Sturz"),
            length(
                "sill_thickness",
                "Thickness of sills",
                "Dicke des Brüstungsriegels",
            ),
            flag(
                "cripples",
                "Short studs above and below",
                "Kurzständer darüber und darunter",
            ),
            flag(
                "plate_through",
                "Bottom plate runs through",
                "Schwelle läuft durch",
            ),
            count_from_zero("pieces", "Number of plates", "Anzahl Hölzer"),
            length("thickness", "Thickness of a plate", "Dicke je Holz"),
            text("material", "Material", "Material"),
            WIDEST,
            LONGEST,
            HEAVIEST,
            SHEET_LAP,
            SHEET_LAP_INSIDE,
            PLATE_LAP,
            WINDOWS,
            WIDTHS_OF_ROOF,
            RAFTERS_AT_JOINT,
            foot_batten_rules::BATTEN,
            foot_batten_rules::LONGEST,
            foot_batten_rules::WHERE,
            foot_batten_rules::SCREW,
            foot_batten_rules::HEAD,
            foot_batten_rules::SPACING,
            foot_batten_rules::ENDS,
            screw_rules::SCREW,
            screw_rules::SCREW_HEAD,
            screw_rules::SCREW_SPACING,
            screw_rules::SCREW_ENDS,
            screw_rules::SCREW_ROWS,
            screw_rules::SCREW_STAGGERED,
            screw_rules::SCREW_FROM,
            screw_rules::SCREW_BORE,
            screw_rules::SCREW_MADE,
            flag("usual", "Make it the usual one", "Zum üblichen machen"),
            flag("remove", "Remove the detail", "Detail entfernen"),
        ],
    ),
    spec(
        "detail.delete",
        t("dropdetails", "detailgruppeweg"),
        t("Delete detail group", "Detailgruppe löschen"),
        t(
            "Deletes a group of details in this drawing and among those kept for all drawings. Walls that were built with it stay as they are.",
            "Löscht eine Detailgruppe in dieser Zeichnung und unter denen, die für alle Zeichnungen aufgehoben sind. Wände, die damit gebaut sind, bleiben, wie sie sind.",
        ),
        CommandGroup::Edit,
        None,
        &[NAME],
    ),
    spec(
        "file.export_details",
        t("writedetails", "detailsausgeben"),
        t("Export details", "Details ausgeben"),
        t(
            "Writes groups of details into a file, to give to somebody else.",
            "Schreibt Detailgruppen in eine Datei, zum Weitergeben.",
        ),
        CommandGroup::File,
        None,
        &[
            PATH,
            text(
                "names",
                "Names of the groups, with semicolons (all of this drawing if nothing is said)",
                "Namen der Gruppen, mit Semikolon getrennt (alle dieser Zeichnung, wenn nichts angegeben ist)",
            ),
        ],
    ),
    spec(
        "file.import_details",
        t("readdetails", "detailseinlesen"),
        t("Read details", "Details einlesen"),
        t(
            "Takes the groups of details of a file or of another drawing into this drawing.",
            "Holt die Detailgruppen einer Datei oder einer anderen Zeichnung in diese Zeichnung.",
        ),
        CommandGroup::File,
        None,
        &[PATH],
    ),
];

static OF_ENDS: [&str; 2] = ["studs", "gap"];
static OF_CORNERS: [&str; 5] = ["runs", "studs", "gap", "base", "reach"];
static OF_TEES: [&str; 3] = ["base", "reach", "every"];
static OF_WINDOWS: [&str; 8] = [
    "kings",
    "jacks",
    "lintel",
    "lintel_width",
    "lintel_height",
    "lintel_pieces",
    "sill_thickness",
    "cripples",
];
static OF_DOORS: [&str; 9] = [
    "kings",
    "jacks",
    "lintel",
    "lintel_width",
    "lintel_height",
    "lintel_pieces",
    "sill_thickness",
    "cripples",
    "plate_through",
];
static OF_PLATES: [&str; 3] = ["pieces", "thickness", "material"];
pub(crate) static OF_JOINTS: [&str; 8] = [
    "longest",
    "heaviest",
    "studs",
    "gap",
    "sheet_lap",
    "sheet_lap_inside",
    "plate_lap",
    "windows",
];

/// Limits for elements that nobody can mean.
pub(crate) fn check_limits(args: &Args) -> Result<(), CommandError> {
    let longest = args.number("longest").unwrap_or_default();
    if longest > 0.0 && longest < 1000.0 {
        return Err(bad(
            "longest",
            "an element is at least 1000 long; 0 is for any length",
            "Ein Element darf mindestens 1000 lang werden; 0 heißt beliebig lang",
        ));
    }
    let heaviest = args.number("heaviest").unwrap_or_default();
    if heaviest != 0.0 && !(50.0..=1.0e6).contains(&heaviest) {
        return Err(bad(
            "heaviest",
            "an element weighs at least 50 kg; 0 is for any weight",
            "Ein Element darf mindestens 50 kg schwer werden; 0 heißt beliebig schwer",
        ));
    }
    Ok(())
}

/// The values that a detail for this situation has.
fn values_of(situation: Situation) -> &'static [&'static str] {
    match situation {
        Situation::End => &OF_ENDS,
        Situation::Corner => &OF_CORNERS,
        Situation::InnerCorner | Situation::Tee => &OF_TEES,
        Situation::Window => &OF_WINDOWS,
        Situation::Door => &OF_DOORS,
        Situation::Joint => &OF_JOINTS,
        Situation::RoofJoint => &OF_ROOF_JOINTS,
        Situation::Foot | Situation::Head => &OF_PLATES,
        Situation::OnWall | Situation::BattenFloor | Situation::BattenPlate => &[],
    }
}

/// Those of a drawn one: its parts take the place of the timbers, and what is left is what is around them.
fn drawn_values_of(situation: Situation) -> &'static [&'static str] {
    match situation {
        Situation::Corner => &["runs"],
        Situation::Door => &["cripples", "plate_through"],
        Situation::Window => &["cripples"],
        Situation::Joint => &[
            "longest",
            "heaviest",
            "sheet_lap",
            "sheet_lap_inside",
            "plate_lap",
        ],
        _ => &[],
    }
}

const BACKINGS: [(&str, Backing); 5] = [
    ("none", Backing::None),
    ("upright", Backing::Upright),
    ("flat", Backing::Flat),
    ("pair", Backing::Pair),
    ("noggings", Backing::Noggings),
];
const THROUGH: [(&str, Runs); 3] = [
    ("first", Runs::First),
    ("longer", Runs::Longer),
    ("shorter", Runs::Shorter),
];

fn word<T: PartialEq + Copy>(all: &[(&'static str, T)], value: T) -> &'static str {
    let found = all.iter().find(|(_, own)| *own == value);
    found.map_or("", |(word, _)| word)
}

fn meant<T: Copy>(all: &[(&'static str, T)], wanted: Option<&str>) -> Option<T> {
    let found = all.iter().find(|(word, _)| Some(*word) == wanted);
    found.map(|(_, value)| *value)
}

/// The values of a detail as `detail.rule` takes them.
pub(crate) fn written(details: &Details) -> Map<String, Value> {
    let mut out = all_written(details);
    if let Some(situation) = details.drawn.keys().next() {
        let own = drawn_values_of(*situation);
        out.retain(|name, _| own.contains(&name.as_str()));
    }
    out.extend(
        details
            .screws
            .values()
            .next()
            .into_iter()
            .flat_map(screw_rules::written),
    );
    let batten = details.foot_batten.as_ref();
    out.extend(batten.into_iter().flat_map(foot_batten_rules::written));
    out
}

fn all_written(details: &Details) -> Map<String, Value> {
    let mut out = Map::new();
    let mut put = |name: &str, value: Value| {
        out.insert(name.to_owned(), value);
    };
    if let Some(end) = details.end {
        put("studs", json!(end.studs));
        put("gap", json!(end.gap));
    }
    if let Some(corner) = details.corner {
        put("runs", json!(word(&THROUGH, corner.runs)));
        put("studs", json!(corner.studs));
        put("gap", json!(corner.gap));
        put("base", json!(word(&BACKINGS, corner.base)));
        put("reach", json!(corner.reach));
    }
    if let Some(tee) = details.tee.or(details.inner_corner) {
        put("base", json!(word(&BACKINGS, tee.base)));
        put("reach", json!(tee.reach));
        put("every", json!(tee.every));
    }
    if let Some(frame) = details.window.or(details.door) {
        put("kings", json!(frame.kings));
        put("jacks", json!(frame.jacks));
        let lintel = if frame.lintel_on_edge {
            "on_edge"
        } else {
            "flat"
        };
        put("lintel", json!(lintel));
        put("lintel_width", json!(frame.lintel_small));
        put("lintel_height", json!(frame.lintel_large));
        put("lintel_pieces", json!(frame.lintel_pieces));
        put("sill_thickness", json!(frame.sill_thickness));
        put("cripples", json!(frame.cripples));
        if details.door.is_some() {
            put("plate_through", json!(frame.plate_through));
        }
    }
    if let Some(joint) = details.joint {
        put("longest", json!(joint.longest));
        put("heaviest", json!(joint.heaviest));
        put("studs", json!(joint.studs));
        put("gap", json!(joint.gap));
        put("sheet_lap", json!(joint.sheet_lap));
        put("sheet_lap_inside", json!(joint.sheet_lap_inside));
        put("plate_lap", json!(joint.plate_lap));
        let windows = if joint.windows_later {
            "site"
        } else {
            "workshop"
        };
        put("windows", json!(windows));
    }
    if let Some(joint) = &details.roof_joint {
        for (name, value) in roof_joint_values(joint) {
            put(name, value);
        }
    }
    if let Some(plates) = details.foot.as_ref().or(details.head.as_ref()) {
        put("pieces", json!(plates.pieces));
        put("thickness", json!(plates.thickness));
        put("material", json!(plates.material));
    }
    out
}

fn set<T>(slot: &mut T, value: Option<T>) {
    if let Some(value) = value {
        *slot = value;
    }
}

/// Changes the values of a detail for one situation as far as they are given.
pub(crate) fn change(details: &mut Details, situation: Situation, args: &Args) {
    let small = |name: &str| args.count(name).map(|n| u8::try_from(n).unwrap_or(u8::MAX));
    let base = meant(&BACKINGS, args.choice("base"));
    let tee = |rules: &mut TeeRules| {
        set(&mut rules.base, base);
        set(&mut rules.reach, args.number("reach"));
        set(&mut rules.every, args.number("every"));
    };
    let frame = |rules: &mut OpeningRules| {
        set(&mut rules.kings, small("kings"));
        set(&mut rules.jacks, small("jacks"));
        let on_edge = args.choice("lintel").map(|lintel| lintel == "on_edge");
        set(&mut rules.lintel_on_edge, on_edge);
        set(&mut rules.lintel_small, args.number("lintel_width"));
        set(&mut rules.lintel_large, args.number("lintel_height"));
        set(&mut rules.lintel_pieces, small("lintel_pieces"));
        set(&mut rules.sill_thickness, args.number("sill_thickness"));
        set(&mut rules.cripples, args.flag("cripples"));
        set(&mut rules.plate_through, args.flag("plate_through"));
    };
    let plates = |rules: &mut PlateRules| {
        set(&mut rules.pieces, small("pieces"));
        set(&mut rules.thickness, args.number("thickness"));
        let material = args.text("material").map(|text| text.trim().to_owned());
        set(&mut rules.material, material);
    };
    match situation {
        Situation::End => {
            let end = details.end.get_or_insert_default();
            set(&mut end.studs, small("studs"));
            set(&mut end.gap, args.number("gap"));
        }
        Situation::Corner => {
            let corner = details.corner.get_or_insert_default();
            set(&mut corner.runs, meant(&THROUGH, args.choice("runs")));
            set(&mut corner.studs, small("studs"));
            set(&mut corner.gap, args.number("gap"));
            set(&mut corner.base, base);
            set(&mut corner.reach, args.number("reach"));
        }
        Situation::InnerCorner => tee(details.inner_corner.get_or_insert_default()),
        Situation::Tee => tee(details.tee.get_or_insert_default()),
        Situation::Window => frame(details.window.get_or_insert_default()),
        Situation::Door => frame(details.door.get_or_insert_default()),
        Situation::Joint => {
            let joint = details.joint.get_or_insert_default();
            set(&mut joint.longest, args.number("longest"));
            set(&mut joint.heaviest, args.number("heaviest"));
            set(&mut joint.studs, small("studs"));
            set(&mut joint.gap, args.number("gap"));
            set(&mut joint.sheet_lap, args.number("sheet_lap"));
            set(&mut joint.sheet_lap_inside, args.number("sheet_lap_inside"));
            set(&mut joint.plate_lap, args.number("plate_lap"));
            let is_later = args.choice("windows").map(|own| own == "site");
            set(&mut joint.windows_later, is_later);
        }
        Situation::RoofJoint => {
            set_roof_joint(details.roof_joint.get_or_insert_default(), args);
        }
        Situation::Foot => plates(details.foot.get_or_insert_default()),
        Situation::OnWall | Situation::BattenFloor | Situation::BattenPlate => {}
        Situation::Head => plates(details.head.get_or_insert_default()),
    }
}

/// So many walls or roofs are named in a message.
const NAMED: usize = 10;

/// What is built with a group, and how it gets one.
struct Built {
    one: Text,
    several: Text,
    command: Text,
    param: Text,
    is_of: fn(&Recipe) -> bool,
}

const WALLS: Built = Built {
    one: t("wall", "Wand"),
    several: t("walls", "Wände"),
    command: t("walldata", "wanddaten"),
    param: t("wall", "wand"),
    is_of: |recipe| matches!(recipe, Recipe::Walls(_)),
};
const ROOFS: Built = Built {
    one: t("roof", "Dach"),
    several: t("roofs", "Dächer"),
    command: t("roofdata", "dachdaten"),
    param: t("roof", "dach"),
    is_of: |recipe| matches!(recipe, Recipe::Roof(_)),
};

impl Built {
    /// The first of them by their numbers, and how many there are.
    fn named(&self, numbers: &[u32]) -> (String, String) {
        let list: Vec<String> = numbers.iter().take(NAMED).map(u32::to_string).collect();
        let more = |word: &str| match numbers.len().saturating_sub(list.len()) {
            0 => String::new(),
            more => format!(" {word} {more}"),
        };
        let count = numbers.len();
        let named = list.join(", ");
        (
            format!(
                "{} {named}{}",
                plural(count, self.one.en, self.several.en),
                more("and more:")
            ),
            format!(
                "{} {named}{}",
                plural(count, self.one.de, self.several.de),
                more("und weitere:")
            ),
        )
    }

    /// Which still have an older state of a group, and the line that gives it to all that are named. One part
    /// stands for the whole.
    fn say_older(
        &self,
        older: &[u32],
        constructions: &Constructions,
        group: &Group,
    ) -> Option<Message> {
        let own = constructions.iter().filter(|own| (self.is_of)(&own.recipe));
        let mut first_part = BTreeMap::new();
        for (number, part) in own.flat_map(|own| own.parts()) {
            let first = first_part.entry(number).or_insert(part.0);
            *first = part.0.min(*first);
        }
        let which = |language| match older {
            [] => String::new(),
            [only] => format!("{}={only}", self.param.get(language)),
            several => {
                let named = several.iter().take(NAMED);
                let parts = named.filter_map(|number| first_part.get(number));
                let parts: Vec<String> = parts.map(|part| format!("#{part}")).collect();
                parts.join(",")
            }
        };
        if older.is_empty() {
            return None;
        }
        let (en, de) = self.named(older);
        let (name, command) = (&group.name, self.command);
        Some(Message::new(
            format!(
                "Built with an older state of {name}: {en}. They stay as they are until they get the group again: `{} {} details=\"{name}\"`.",
                command.en,
                which(Language::English)
            ),
            format!(
                "Mit einem älteren Stand von {name} gebaut: {de}. Sie bleiben, wie sie sind, bis sie die Gruppe erneut bekommen: „{} {} detailgruppe=\"{name}\"“.",
                command.de,
                which(Language::German)
            ),
        ))
    }
}

/// Which walls and roofs still have an older state of a group.
fn say_older(constructions: &Constructions, group: &Group) -> impl Iterator<Item = Message> {
    let plans = constructions.plans();
    let walls = walls_with(&plans, group).older;
    let roofs = roofs_with(&plans, group).older;
    let walls = WALLS.say_older(&walls, constructions, group);
    let roofs = ROOFS.say_older(&roofs, constructions, group);
    walls.into_iter().chain(roofs)
}

/// The language of the parts of the drawing.
fn language_of(plans: &Plans) -> Language {
    let first = plans_of(plans).next();
    let own = first.map(|(_, plan)| plan.language);
    own.or_else(|| naming::present(plans)).unwrap_or_default()
}

/// What the commands answer.
fn answer(group: &Group, plans: &Plans, kept: bool) -> Value {
    json!({
        "group": { "id": group.id, "name": group.name, "state": group.state },
        "older": walls_with(plans, group).older,
        "older_roofs": roofs_with(plans, group).older,
        "kept": kept,
    })
}

impl Session {
    /// The language of the names that the command at work gives.
    pub(crate) fn present_language(&self) -> Language {
        let present = || language_of(&self.history.state().constructions.plans());
        self.names_in.unwrap_or_else(present)
    }

    /// The state after all that were given to this group.
    fn next_state(&self, group: &Group) -> u32 {
        let own = self.history.state().details.by_id(&group.id);
        let kept = self.profile.by_id(&group.id);
        let states = own.into_iter().chain(kept).map(|other| other.state);
        states.fold(group.state, u32::max).saturating_add(1)
    }

    /// Puts a changed group into the drawing, and into the profile if it belongs there. `follow` changes
    /// what is built with it at once.
    pub(crate) fn store_group(
        &mut self,
        name: Message,
        mut group: Group,
        is_new: bool,
        follow: impl FnOnce(&mut Doc, &Group, &mut Vec<Message>) -> Result<(), CommandError>,
    ) -> Result<Outcome, CommandError> {
        group.state = self.next_state(&group);
        if let Some(reason) = group.refusal() {
            return Err(CommandError::Refused(reason));
        }
        let (group, groups) = self.with_group(group)?;
        let belongs = is_new || is_shipped(&group.id) || self.profile.by_id(&group.id).is_some();
        let stored = group.clone();
        let mut outcome = self.edit(name, None, move |doc, outcome| {
            doc.details = groups;
            follow(doc, &stored, &mut outcome.notes)?;
            outcome.notes.extend(say_older(&doc.constructions, &stored));
            outcome.value = answer(&stored, &doc.constructions.plans(), false);
            Ok(())
        })?;
        if belongs && self.profile.may_write() {
            match self.keep_group(&group) {
                Ok(()) => {
                    if let Some(value) = outcome.value.as_object_mut() {
                        value.insert("kept".into(), json!(true));
                    }
                }
                // The drawing has it; that much is done.
                Err(reason) => outcome.notes.push(reason),
            }
        }
        Ok(outcome)
    }

    fn keep_group(&mut self, group: &Group) -> Result<(), Message> {
        self.profile.keep(group)?;
        self.kept_here.insert(group.id.clone(), group.state);
        self.revision += 1;
        Ok(())
    }

    fn detail_choose(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let name = need(args.text("name"), "name")?;
        let title = Message::new("Choose detail group", "Detailgruppe wählen");
        let language = self.present_language();
        let (group, mut groups) = if is_none(name) {
            (None, self.history.state().details.clone())
        } else {
            let (group, groups) = self.with_group(self.group_named(name, "name", language)?)?;
            (Some(group), groups)
        };
        let plans = self.history.state().constructions.plans();
        // One that was only looked at does not stay in the drawing.
        let limits = self.usual.elements.of_walls();
        let before = groups.chosen.take();
        groups.chosen = group.as_ref().map(|group| group.id.clone());
        let changed = before != groups.chosen;
        if let Some(before) = before.filter(|before| Some(before) != groups.chosen.as_ref()) {
            let ours = || shipped_by_id(&before, language).cloned();
            let elsewhere = self.profile.by_id(&before).cloned().or_else(ours);
            groups.groups.retain(|group| {
                let is_there = elsewhere.as_ref().is_some_and(|other| {
                    other.state == group.state && (group.state == 0 || other.is_alike(group))
                });
                let is_used = |own: Users| !own.all.is_empty();
                group.id != before
                    || !is_there
                    || is_used(walls_with(&plans, group))
                    || is_used(roofs_with(&plans, group))
            });
        }
        self.edit(title, None, move |doc, outcome| {
            doc.details = groups;
            outcome.value = match &group {
                Some(group) => {
                    if changed {
                        crate::elements::say_group_limits(
                            &group.sample(BuildUp::Outer),
                            limits,
                            &mut outcome.notes,
                        );
                    }
                    outcome.notes.extend(say_older(&doc.constructions, group));
                    answer(group, &plans, false)
                }
                None => json!({ "group": null }),
            };
            Ok(())
        })
    }

    /// The wall whose rules a group is to take. What happens to be selected counts for a new group only, or
    /// if the wall has the group already.
    fn wall_to_learn(
        &self,
        args: &Args,
        known: Option<&Group>,
    ) -> Result<Option<Wall>, CommandError> {
        let is_named = args.given("wall") || args.given("elements");
        let walls = if args.given("wall") {
            self.meant_walls(args, Otherwise::Refuse)?
        } else {
            self.chosen_walls(args)?
        };
        let plans = self.history.state().constructions.plans();
        let has_group = |wall: &Wall| {
            let mark = wall.group.as_ref();
            known.is_none_or(|known| mark.is_some_and(|mark| mark.id == known.id))
        };
        let found = walls_of(&plans).filter(|wall| walls.contains(&wall.id));
        let found: Vec<&Wall> = found.filter(|wall| is_named || has_group(wall)).collect();
        match found.as_slice() {
            [] => Ok(None),
            [one] => Ok(Some((*one).clone())),
            _ if !is_named && known.is_some() => Ok(None),
            _ => Err(bad(
                "wall",
                "a group takes the rules of one wall; name one",
                "Eine Gruppe übernimmt die Regeln von einer Wand; bitte eine nennen",
            )),
        }
    }

    fn detail_save(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let name = need(args.text("name"), "name")?;
        let language = self.present_language();
        let known = self.find_group(name, language);
        let wall = self.wall_to_learn(args, known.as_ref())?;
        let is_new = known.is_none();
        let mut group = match (&known, &wall) {
            (Some(known), _) => known.clone(),
            (None, Some(_)) => Group {
                id: fresh_id(),
                name: checked_name(name, "name")?,
                ..Group::default()
            },
            (None, None) => {
                return Err(bad(
                    "wall",
                    "there is no group of this name yet; choose the wall whose rules it shall have",
                    "Eine Gruppe dieses Namens gibt es noch nicht; bitte die Wand wählen, deren Regeln sie bekommen soll",
                ));
            }
        };
        if let Some(wall) = &wall {
            group.learn(wall, language);
            let plans = self.history.state().constructions.plans();
            window_details::learn(&mut group, wall.id, &plans);
        }
        if let Some(name) = args.text("new_name") {
            group.name = checked_name(name, "new_name")?;
            let other = self.find_group(&group.name, language);
            if other.is_some_and(|other| other.id != group.id) {
                return Err(bad(
                    "new_name",
                    "there is another group of this name",
                    "Es gibt schon eine andere Gruppe dieses Namens",
                ));
            }
        }
        if let Some(note) = args.text("note") {
            note.trim().clone_into(&mut group.note);
        }
        for (param, slot) in [
            ("layers", &mut group.layers),
            ("inner_layers", &mut group.inner_layers),
        ] {
            if let Some(text) = args.text(param) {
                let new = if is_none(text) {
                    Vec::new()
                } else {
                    wall_layers::read(text)?
                };
                let old = std::mem::replace(slot, new);
                wall_layers::carry_fixings(&old, slot);
            }
        }
        let is_same = known
            .as_ref()
            .is_some_and(|known| known.is_alike(&group) && known.name == group.name);
        if !is_same {
            let title = Message::new("Keep details", "Details merken");
            let learned = wall.map(|wall| wall.id);
            return self.store_group(title, group, is_new, |doc, group, notes| {
                learned.map_or(Ok(()), |wall| learned_from(wall, doc, group, notes))
            });
        }
        self.keep_group(&group).map_err(CommandError::Refused)?;
        let constructions = &self.history.state().constructions;
        Ok(Outcome {
            value: answer(&group, &constructions.plans(), true),
            notes: say_older(constructions, &group).collect(),
            ..Outcome::default()
        })
    }

    fn detail_rule(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        check_limits(args)?;
        check_widest(args)?;
        let screws = Given::of(args)?;
        let name = need(args.text("name"), "name")?;
        let language = self.present_language();
        let mut group = self.group_named(name, "name", language)?;
        let own = need(args.choice("situation").and_then(situation_of), "situation")?;
        let name_of = args.text("detail").map(str::trim).filter(|n| !n.is_empty());
        let is_drawn = {
            let place = group.place_of(own, name_of);
            let meant = place.and_then(|at| group.details.get(at));
            meant.is_some_and(|own| !own.details.drawn.is_empty())
        };
        let mut fits = if is_drawn {
            drawn_values_of(own).to_vec()
        } else {
            values_of(own).to_vec()
        };
        // Screws are no timbers, so a drawn detail has them as well.
        if ScrewRule::preset(own).is_some() {
            fits.extend(screw_rules::VALUES);
        }
        if own == Situation::Foot {
            fits.extend(foot_batten_rules::VALUES);
        }
        let others = OF_CORNERS.iter().chain(&OF_TEES);
        let others = others.chain(&OF_DOORS).chain(&OF_PLATES);
        let others = others.chain(&OF_JOINTS).chain(&OF_ROOF_JOINTS);
        let others = others.chain(&screw_rules::VALUES);
        let others = others.chain(&foot_batten_rules::VALUES);
        if let Some(name) = others
            .copied()
            .find(|name| args.given(name) && !fits.contains(name))
        {
            let called = situation_name(own);
            let list = fits.join(", ");
            if is_drawn {
                return Err(bad(
                    name,
                    format!(
                        "the detail is drawn, so there are only: {list}; `partrule` changes its parts"
                    ),
                    format!(
                        "Das Detail ist gezeichnet, darum gibt es nur: {list}; „teilregel“ ändert seine Teile"
                    ),
                ));
            }
            return Err(bad(
                name,
                format!("the situation “{}” has: {list}", called.en),
                format!("Die Stelle „{}“ hat: {list}", called.de),
            ));
        }
        let is_usual = args.flag("usual") == Some(true);
        let is_removed = args.flag("remove") == Some(true);
        let wanted = args.text("detail").map(str::trim).filter(|n| !n.is_empty());
        let is_changed = fits.iter().any(|name| args.given(name));
        if !is_changed && !is_usual && !is_removed && wanted.is_none() {
            return Err(bad(
                fits.first().copied().unwrap_or("detail"),
                "give at least one thing to change",
                "Es fehlt etwas zum Ändern",
            ));
        }
        let at = group.place_of(own, wanted);
        let rules = window_details::usual_rules(&group, own);
        let present = at.map(|at| group.details.remove(at));
        if is_removed {
            if present.is_none() {
                return Err(bad(
                    "detail",
                    "the group has no such detail",
                    "Ein solches Detail hat die Gruppe nicht",
                ));
            }
        } else {
            let mut detail = match present {
                Some(detail) => detail,
                None => new_detail(&group, own, wanted, (language, &self.usual.elements))?,
            };
            change(&mut detail.details, own, args);
            screws.change(&mut detail.details, own);
            foot_batten_rules::change(&mut detail.details, own, args)?;
            let last = group.details.len();
            let place = if is_usual { 0 } else { at.unwrap_or(last) };
            // One that says nothing any more is none.
            if !detail.details.is_empty() {
                group.details.insert(place.min(last), detail);
            }
        }
        window_details::settle(&mut group, own, rules);
        let title = Message::new("Change detail", "Detail ändern");
        self.store_group(title, group, false, samples_follow)
    }

    fn detail_delete(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let name = need(args.text("name"), "name")?;
        let group = self.group_named(name, "name", self.present_language())?;
        let id = group.id.clone();
        let is_kept = self.profile.by_id(&id).is_some();
        let is_here = self.history.state().details.by_id(&id).is_some();
        if !is_kept && !is_here {
            return Err(refused(
                format!(
                    "{} comes with the program and cannot be deleted.",
                    group.name
                ),
                format!(
                    "{} gehört zum Programm und lässt sich nicht löschen.",
                    group.name
                ),
            ));
        }
        if !is_here {
            self.profile.drop(&id).map_err(CommandError::Refused)?;
        }
        let mut outcome = Outcome::default();
        if is_here {
            let title = Message::new("Delete detail group", "Detailgruppe löschen");
            let id = id.clone();
            outcome = self.edit(title, None, move |doc, _| {
                doc.details.groups.retain(|group| group.id != id);
                doc.details.chosen.take_if(|chosen| *chosen == id);
                Ok(())
            })?;
        }
        if is_kept {
            if is_here && let Err(reason) = self.profile.drop(&id) {
                outcome.notes.push(reason);
            }
            self.revision += 1;
        }
        let plans = self.history.state().constructions.plans();
        let used = [
            (WALLS, walls_with(&plans, &group).all),
            (ROOFS, roofs_with(&plans, &group).all),
        ];
        for (what, numbers) in used.iter().filter(|(_, numbers)| !numbers.is_empty()) {
            let (en, de) = what.named(numbers);
            outcome.notes.push(Message::new(
                format!("What was built with it stays as it is: {en}."),
                format!("Was damit gebaut ist, bleibt, wie es ist: {de}."),
            ));
        }
        outcome.value = json!({ "group": id });
        Ok(outcome)
    }

    fn export_details(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let path = PathBuf::from(need(args.text("path"), "path")?);
        let language = self.present_language();
        let names = args.text("names").unwrap_or_default().split(';');
        let names = names.map(str::trim).filter(|name| !name.is_empty());
        let mut groups = names
            .map(|name| self.group_named(name, "names", language))
            .collect::<Result<Vec<_>, _>>()?;
        if groups.is_empty() {
            groups.clone_from(&self.history.state().details.groups);
        }
        if groups.is_empty() {
            return Err(bad(
                "names",
                "this drawing has no group of details; name the groups to write",
                "Diese Zeichnung hat keine Detailgruppe; bitte die Gruppen nennen, die in die Datei sollen",
            ));
        }
        let names: Vec<String> = groups.iter().map(|group| group.name.clone()).collect();
        detail_files::write(&path, groups).map_err(CommandError::Refused)?;
        Ok(Outcome {
            value: json!({ "path": path.display().to_string(), "groups": names }),
            ..Outcome::default()
        })
    }

    fn import_details(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let path = PathBuf::from(need(args.text("path"), "path")?);
        let (found, lost) = detail_files::read(&path).map_err(CommandError::Refused)?;
        if found.is_empty() {
            return Err(refused(
                "There are no groups of details in this file.",
                "In dieser Datei sind keine Detailgruppen.",
            ));
        }
        let mut groups = self.history.state().details.clone();
        let mut notes = Vec::from_iter(unusable(lost));
        let mut names = Vec::new();
        let mut taken = Vec::new();
        let mut known = Vec::new();
        for group in found {
            let own = groups.by_id(&group.id);
            if let Some(own) = own.filter(|own| own.state >= group.state) {
                if own.state > group.state {
                    let (name, here, there) = (&own.name, own.state, group.state);
                    notes.push(Message::new(
                        format!(
                            "{name} stays as it is: state {here} here is newer than state {there} in the file."
                        ),
                        format!(
                            "{name} bleibt, wie sie ist: Stand {here} hier ist neuer als Stand {there} in der Datei."
                        ),
                    ));
                } else {
                    known.push(own.name.clone());
                }
                names.push(own.name.clone());
                continue;
            }
            if own.is_none() && groups.groups.len() >= MAX_GROUPS {
                return Err(too_many());
            }
            let before = group.name.clone();
            let group = groups.named(group);
            if group.name != before {
                let name = &group.name;
                notes.push(Message::new(
                    format!(
                        "There is another group {before} in this drawing. The one of the file is called {name} here."
                    ),
                    format!(
                        "In dieser Zeichnung gibt es schon eine andere Gruppe {before}. Die aus der Datei heißt hier {name}."
                    ),
                ));
            }
            names.push(group.name.clone());
            taken.push(group.name.clone());
            groups.put(group);
        }
        // What came in is said first, then what there is to know about it.
        let mut said = Vec::new();
        if !taken.is_empty() {
            let (count, list) = (taken.len(), taken.join(", "));
            said.push(Message::new(
                format!(
                    "{count} {} of details read: {list}",
                    plural(count, "group", "groups")
                ),
                format!(
                    "{count} {} gelesen: {list}",
                    plural(count, "Detailgruppe", "Detailgruppen")
                ),
            ));
        }
        if !known.is_empty() {
            let list = known.join(", ");
            said.push(Message::new(
                format!("Already in this drawing, in the same state: {list}"),
                format!("Schon in dieser Zeichnung, im selben Stand: {list}"),
            ));
        }
        notes.splice(0..0, said);
        let title = Message::new("Read details", "Details einlesen");
        self.edit(title, None, move |doc, outcome| {
            let older = groups.groups.iter();
            notes.extend(older.flat_map(|group| say_older(&doc.constructions, group)));
            doc.details = groups;
            outcome.value = json!({ "groups": names });
            outcome.notes = notes;
            Ok(())
        })
    }
}

/// The wall whose rules a group took is built with it from now on.
fn learned_from(
    id: WallId,
    doc: &mut Doc,
    group: &Group,
    notes: &mut Vec<Message>,
) -> Result<(), CommandError> {
    let mut plans = doc.constructions.plans();
    for wall in walls_mut(&mut plans).filter(|wall| wall.id == id) {
        let which = wall.group.as_ref().and_then(|mark| mark.build_up);
        let mut mark = group.mark();
        mark.build_up = Some(which.unwrap_or(BuildUp::Outer));
        wall.group = Some(mark);
        wall.details = group.usual();
    }
    rework(doc, Change::to(plans), notes)
}

/// A detail that a group did not have: like the usual one, or as walls are built without a group.
pub(crate) fn new_detail(
    group: &Group,
    situation: Situation,
    name: Option<&str>,
    (language, elements): (Language, &UsualElements),
) -> Result<Chosen, CommandError> {
    let usual = group.of(situation).next();
    let details = usual.map(|usual| usual.details.clone());
    let mut details = details.unwrap_or_else(|| {
        let mut wall = group.sample(BuildUp::Outer);
        wall.details = Details::default();
        let mut details = Details::all_of(&wall).only(situation);
        // A wall or a roof without a group has none. Limits that nobody gave are those of the settings.
        match situation {
            Situation::Joint => details.joint = Some(details.joint.unwrap_or(elements.of_walls())),
            Situation::RoofJoint => {
                details.roof_joint = Some(RoofJointRules {
                    limits: elements.of_areas(),
                    ..RoofJointRules::default()
                });
            }
            _ => {}
        }
        details
    });
    // It is another one from now on, and the numbers of its parts are its own.
    for drawn in details.drawn.values_mut() {
        drawn.id = fresh_number();
    }
    let name = match name {
        Some(name) => checked_name(name, "detail")?,
        None => situation_name(situation).get(language).to_owned(),
    };
    Ok(Chosen { name, details })
}
