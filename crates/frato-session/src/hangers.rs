//! Joist hangers and angle brackets: the commands that make them and their values for `joint.edit`. The behaviour is in
//! `docs/specs/fasteners.md`, "Joist hangers and angle brackets".

use frato_command::{
    Choice, CommandError, CommandGroup, CommandSpec, Fallback, Message, Outcome, ParamKind,
    ParamSpec, Text,
};
use frato_timber::suggest;
use frato_timber::{Bracket, ElementId, End, Face, Hanger, JointParams, Model};
use serde_json::{Map, Value, json};

use crate::commands::{apart, not_available};
use crate::fasteners::length;
use crate::joints::{Described, changed_number};
use crate::modules::Module;
use crate::pairing::{Method, Target, target};
use crate::params::{Args, need};
use crate::session::Session;
use crate::specs::{BY_CONTACT, PRESET, choice, p, spec, t};

pub(crate) static MODULE: Module = Module {
    specs: SPECS,
    run: |session, id, args| match id {
        "joint.hanger" => session.joint_hanger(args),
        "joint.bracket" => session.joint_bracket(args),
        _ => Err(CommandError::Unknown(id.to_owned())),
    },
    available: |session, _, _| {
        let model = &session.history.state().model;
        if model.elements().nth(1).is_some() {
            return Ok(());
        }
        Err(not_available(
            "A joint needs two elements.",
            "Eine Verbindung braucht zwei Hölzer.",
        ))
    },
};

pub(crate) const HANGER: Text = t("Joist hanger", "Balkenschuh");
pub(crate) const BRACKET: Text = t("Angle bracket", "Winkelverbinder");

static FLANGES: [Choice; 2] = [
    choice("outside", "Outside", "Außen"),
    choice(
        "inside",
        "Turned in, behind the end of the timber",
        "Nach innen, hinter dem Balkenende",
    ),
];

/// The sides of the timber at which a bracket can sit.
static SIDES: [Choice; 6] = [
    choice("top", "Top", "Oberseite"),
    choice("bottom", "Underside", "Unterseite"),
    choice("front", "Front", "Vorderseite"),
    choice("back", "Back", "Rückseite"),
    choice("start", "Start", "Anfang"),
    choice("end", "End", "Ende"),
];

const FACES: [Face; 6] = [
    Face::ZMax,
    Face::ZMin,
    Face::YMin,
    Face::YMax,
    Face::XMin,
    Face::XMax,
];

fn face_of(key: &str) -> Option<Face> {
    let mut sides = SIDES.iter().zip(FACES);
    sides
        .find(|(side, _)| side.key == key)
        .map(|(_, face)| face)
}

fn side_key(face: Face) -> &'static str {
    let mut sides = SIDES.iter().zip(FACES);
    let side = sides.find(|(_, own)| *own == face);
    side.map_or("bottom", |(side, _)| side.key)
}

const fn timber(name: &'static str, en: &'static str, de: &'static str) -> ParamSpec {
    p(name, en, de, ParamKind::Element, Fallback::Optional)
}

const fn size(name: &'static str, en: &'static str, de: &'static str, usual: f64) -> ParamSpec {
    p(name, en, de, ParamKind::Length, Fallback::Number(usual))
}

const fn count(name: &'static str, en: &'static str, de: &'static str) -> ParamSpec {
    p(name, en, de, ParamKind::Count, Fallback::Optional)
}

const fn yes_or_no(name: &'static str, en: &'static str, de: &'static str) -> ParamSpec {
    p(name, en, de, ParamKind::Flag, Fallback::Flag(false))
}

static SPECS: &[CommandSpec] = &[
    spec(
        "joint.hanger",
        t("hanger", "balkenschuh"),
        HANGER,
        t(
            "Hangs the end of a timber on the side of another one, on a wall face or on a sheet with a joist hanger of folded steel. It follows both timbers and stands in the hardware list. Its sizes fit the timber if they are left out. How much it carries is said by the papers of its maker, not by the program. Name the pair, or give `elements` and the partners are found by contact.",
            "Hängt das Ende eines Holzes mit einem Balkenschuh aus gekantetem Blech an die Seite eines anderen, an eine Wandfläche oder an eine Platte. Er folgt beiden Hölzern und steht in der Eisenteilliste. Ohne Angabe passen seine Maße zum Holz. Wie viel er trägt, sagen die Unterlagen des Herstellers, nicht das Programm. Das Paar steht in den Werten, oder „elements“ nennt die Hölzer; die Partner findet das Programm dann über die Berührung.",
        ),
        CommandGroup::Joint,
        None,
        &[
            BY_CONTACT,
            timber(
                "guest",
                "Timber that hangs",
                "Holz, das eingehängt wird (Nebenträger)",
            ),
            timber(
                "host",
                "Timber that carries",
                "Tragendes Holz (Hauptträger)",
            ),
            length(
                "width",
                "Width inside (that of the timber if left out)",
                "Breite innen (ohne Angabe die des Holzes)",
            ),
            length(
                "height",
                "Height of the cheeks, from 30 to that of the timber (three quarters of it if left out)",
                "Höhe der Seiten, von 30 bis zu der des Holzes (ohne Angabe drei Viertel davon)",
            ),
            length(
                "depth",
                "Depth of the bottom, 30 to 200 (80 if left out)",
                "Tiefe des Bodens, 30 bis 200 (ohne Angabe 80)",
            ),
            length(
                "flange",
                "Width of a flange, 10 to 200 (40 if left out)",
                "Breite eines Flansches, 10 bis 200 (ohne Angabe 40)",
            ),
            length(
                "sheet",
                "Thickness of the sheet, 0.5 to 6 (2 if left out)",
                "Blechdicke, 0,5 bis 6 (ohne Angabe 2)",
            ),
            p(
                "flanges",
                "Flanges",
                "Flansche",
                ParamKind::Choice(&FLANGES),
                Fallback::Text("outside"),
            ),
            yes_or_no(
                "let_in",
                "Bottom let into the timber",
                "Boden ins Holz eingelassen",
            ),
            count(
                "nails_host",
                "Nails in the timber that carries, as the maker says",
                "Nägel im tragenden Holz, nach Angabe des Herstellers",
            ),
            count(
                "nails_guest",
                "Nails in the timber that hangs, as the maker says",
                "Nägel im eingehängten Holz, nach Angabe des Herstellers",
            ),
            PRESET,
        ],
    ),
    spec(
        "joint.bracket",
        t("bracket", "winkel"),
        BRACKET,
        t(
            "Puts angle brackets into the corner between two timbers, or a timber and a sheet, whose faces stand at a right angle: one, several along the corner, or the same on both sides. They follow the timbers and stand in the hardware list. How much they carry is said by the papers of their maker, not by the program. Name the pair, or give `elements` and the partners are found by contact.",
            "Setzt Winkelverbinder in die Ecke zwischen zwei Hölzern oder einem Holz und einer Platte, deren Flächen im rechten Winkel stehen: einen, mehrere die Ecke entlang oder auf beiden Seiten. Sie folgen den Hölzern und stehen in der Eisenteilliste. Wie viel sie tragen, sagen die Unterlagen des Herstellers, nicht das Programm. Das Paar steht in den Werten, oder „elements“ nennt die Hölzer; die Partner findet das Programm dann über die Berührung.",
        ),
        CommandGroup::Joint,
        None,
        &[
            BY_CONTACT,
            timber(
                "guest",
                "Timber that is held, such as a post",
                "Holz, das gehalten wird, etwa ein Pfosten",
            ),
            timber(
                "host",
                "Timber or sheet it stands at",
                "Holz oder Platte, an der es steht",
            ),
            p(
                "side",
                "Side of the held timber (the one with the most wood if left out)",
                "Seite des gehaltenen Holzes (ohne Angabe die mit dem meisten Holz)",
                ParamKind::Choice(&SIDES),
                Fallback::Optional,
            ),
            size(
                "leg_guest",
                "Leg on the held timber",
                "Schenkel am gehaltenen Holz",
                90.0,
            ),
            size(
                "leg_host",
                "Leg on the other one",
                "Schenkel am anderen Holz",
                90.0,
            ),
            size("width", "Width", "Breite", 65.0),
            size("sheet", "Thickness of the sheet", "Blechdicke", 2.5),
            p(
                "count",
                "Number along the corner",
                "Anzahl die Ecke entlang",
                ParamKind::Count,
                Fallback::Number(1.0),
            ),
            length(
                "spacing",
                "Distance of the middles (spread evenly if left out)",
                "Abstand der Mitten (ohne Angabe gleichmäßig verteilt)",
            ),
            size(
                "offset",
                "Moved along the corner",
                "Verschoben die Ecke entlang",
                0.0,
            ),
            yes_or_no(
                "both",
                "The same on the opposite side",
                "Auch auf der Gegenseite",
            ),
            count(
                "nails",
                "Nails in each bracket, as the maker says",
                "Nägel je Winkel, nach Angabe des Herstellers",
            ),
            PRESET,
        ],
    ),
];

fn typed_count(args: &Args, name: &str) -> Option<u32> {
    let count = args.count(name)?;
    Some(u32::try_from(count).unwrap_or(u32::MAX))
}

fn changed_count(patch: &Args, name: &str, old: Option<u32>) -> Option<u32> {
    if patch.is_clear(name) {
        None
    } else {
        typed_count(patch, name).or(old)
    }
}

/// What the values say; the timbers and the place are found for each pair.
fn hanger_like(args: &Args) -> Hanger {
    let nobody = ElementId(0);
    let open = Hanger {
        guest: nobody,
        guest_end: End::Start,
        host: nobody,
        host_face: Face::YMin,
        seat: Face::ZMin,
        is_inside: false,
        let_in: false,
        width: None,
        height: None,
        depth: None,
        flange: None,
        sheet: None,
        nails_host: None,
        nails_guest: None,
    };
    with_sizes(&open, args)
}

fn with_sizes(old: &Hanger, patch: &Args) -> Hanger {
    Hanger {
        is_inside: patch
            .choice("flanges")
            .map_or(old.is_inside, |key| key == "inside"),
        let_in: patch.flag("let_in").unwrap_or(old.let_in),
        width: changed_number(patch, "width", old.width),
        height: changed_number(patch, "height", old.height),
        depth: changed_number(patch, "depth", old.depth),
        flange: changed_number(patch, "flange", old.flange),
        sheet: changed_number(patch, "sheet", old.sheet),
        nails_host: changed_count(patch, "nails_host", old.nails_host),
        nails_guest: changed_count(patch, "nails_guest", old.nails_guest),
        ..*old
    }
}

fn bracket_like(args: &Args) -> Result<Bracket, CommandError> {
    let nobody = ElementId(0);
    let size = |name| need(args.number(name), name);
    Ok(Bracket {
        guest: nobody,
        guest_face: Face::YMin,
        host: nobody,
        host_face: Face::YMin,
        leg_guest: size("leg_guest")?,
        leg_host: size("leg_host")?,
        width: size("width")?,
        sheet: size("sheet")?,
        count: need(typed_count(args, "count"), "count")?,
        spacing: args.number("spacing"),
        offset: size("offset")?,
        both: need(args.flag("both"), "both")?,
        nails: typed_count(args, "nails"),
    })
}

/// The hanger with some values changed. Other timbers have another place for it.
pub(crate) fn edit_hanger(
    model: &Model,
    old: &Hanger,
    patch: &Args,
) -> Result<JointParams, CommandError> {
    let guest = patch.element("guest").unwrap_or(old.guest);
    let host = patch.element("host").unwrap_or(old.host);
    let new = Hanger {
        guest,
        host,
        ..with_sizes(old, patch)
    };
    if (guest, host) == (old.guest, old.host) {
        suggest::hanger_sizes(model, &new).map_err(|why| apart(model, guest, host, &why))?;
        return Ok(JointParams::Hanger(new));
    }
    suggest::hanger(model, new).map_err(|why| apart(model, guest, host, &why))
}

/// The bracket with some values changed. Other timbers and another side have another corner.
pub(crate) fn edit_bracket(
    model: &Model,
    old: &Bracket,
    patch: &Args,
) -> Result<JointParams, CommandError> {
    let guest = patch.element("guest").unwrap_or(old.guest);
    let host = patch.element("host").unwrap_or(old.host);
    let number = |name: &str, old: f64| patch.number(name).unwrap_or(old);
    let new = Bracket {
        guest,
        host,
        leg_guest: number("leg_guest", old.leg_guest),
        leg_host: number("leg_host", old.leg_host),
        width: number("width", old.width),
        sheet: number("sheet", old.sheet),
        count: typed_count(patch, "count").unwrap_or(old.count),
        spacing: changed_number(patch, "spacing", old.spacing),
        offset: number("offset", old.offset),
        both: patch.flag("both").unwrap_or(old.both),
        nails: changed_count(patch, "nails", old.nails),
        ..*old
    };
    let same_pair = (guest, host) == (old.guest, old.host);
    let side = patch.choice("side").and_then(face_of);
    let is_open = patch.is_clear("side");
    if same_pair && !is_open && side.is_none_or(|side| side == old.guest_face) {
        return Ok(JointParams::Bracket(new));
    }
    suggest::bracket(model, new, side).map_err(|why| apart(model, guest, host, &why))
}

pub(crate) fn describe_hanger(p: &Hanger) -> Described {
    let mut params = Map::new();
    let mut put = |name: &str, value: Value| params.insert(name.to_owned(), value);
    put("guest", json!(p.guest.0));
    put("host", json!(p.host.0));
    let sizes = [
        ("width", p.width),
        ("height", p.height),
        ("depth", p.depth),
        ("flange", p.flange),
        ("sheet", p.sheet),
    ];
    for (name, size) in sizes {
        if let Some(size) = size {
            put(name, json!(size));
        }
    }
    let flanges = if p.is_inside { "inside" } else { "outside" };
    put("flanges", json!(flanges));
    put("let_in", json!(p.let_in));
    for (name, nails) in [("nails_host", p.nails_host), ("nails_guest", p.nails_guest)] {
        if let Some(nails) = nails {
            put(name, json!(nails));
        }
    }
    Described {
        label: HANGER,
        command: "joint.hanger",
        params: Value::Object(params),
    }
}

pub(crate) fn describe_bracket(p: &Bracket) -> Described {
    let mut params = json!({
        "guest": p.guest.0,
        "host": p.host.0,
        "side": side_key(p.guest_face),
        "leg_guest": p.leg_guest,
        "leg_host": p.leg_host,
        "width": p.width,
        "sheet": p.sheet,
        "count": p.count,
        "offset": p.offset,
        "both": p.both,
    });
    if let Some(map) = params.as_object_mut() {
        if let Some(spacing) = p.spacing {
            map.insert("spacing".to_owned(), json!(spacing));
        }
        if let Some(nails) = p.nails {
            map.insert("nails".to_owned(), json!(nails));
        }
    }
    Described {
        label: BRACKET,
        command: "joint.bracket",
        params,
    }
}

impl Session {
    fn joint_hanger(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let like = hanger_like(args);
        let name = Message::new("Joist hanger", "Balkenschuh setzen");
        match target(args, "guest", "host")? {
            Target::Pair(guest, host) => self.add_joint(name, move |model| {
                let like = Hanger {
                    guest,
                    host,
                    ..like
                };
                suggest::hanger(model, like).map_err(|why| apart(model, guest, host, &why))
            }),
            Target::Many(ids) => self.joints_by_contact(name, Method::Hanger(like), ids),
        }
    }

    fn joint_bracket(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let like = bracket_like(args)?;
        let side = args.choice("side").and_then(face_of);
        let name = Message::new("Angle bracket", "Winkel setzen");
        match target(args, "guest", "host")? {
            Target::Pair(guest, host) => self.add_joint(name, move |model| {
                let like = Bracket {
                    guest,
                    host,
                    ..like
                };
                suggest::bracket(model, like, side).map_err(|why| apart(model, guest, host, &why))
            }),
            Target::Many(ids) => self.joints_by_contact(name, Method::Bracket(like, side), ids),
        }
    }
}
