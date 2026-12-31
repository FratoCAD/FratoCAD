//! What things on a plan are called, and what is said about a plan.

use std::collections::{BTreeMap, BTreeSet};

use frato_command::{Message, Text, plural};
use frato_drawing::{
    Beside, Clash, FastenerGaps, Figures, Language, Oddity, OwnForm, OwnShows, Paper, Sheet,
    SheetView, Thing, ThingKind, ValueText, Writing,
};
use frato_geom::DVec2;
use frato_timber::{ElementId, JointId, Model};

use super::anchor::{Away, Scene};
use super::commands::scale_words;
use super::hold::toward;
use super::loose::{can_repick, is_loose, said_of_cuts};
use super::on_side::Sides;
use super::on_wall::Lost;
use super::own::drawn::{Around, SignOf};
use super::own::{self, Kind, Own};
use super::seen::Seen;
use super::shortened::{Shortened, Ways, said_of_own, shortened, stations};
use super::stored::{Change, Drawing, Placed, source_of, view_of};
use crate::session::Session;
use crate::sheets::paper_key;
use crate::specs::t;

/// Most different things that one remark counts up.
const MOST_NAMED: usize = 8;
/// Most characters of a text that stands for its thing.
const MOST_QUOTED: usize = 30;

/// One thing of a kind, and several of them.
fn kind_words(kind: ThingKind) -> [Text; 2] {
    match kind {
        ThingKind::View => [t("view", "Ansicht"), t("views", "Ansichten")],
        ThingKind::Name => [t("heading", "Überschrift"), t("headings", "Überschriften")],
        ThingKind::Part => [t("part", "Teil"), t("parts", "Teile")],
        ThingKind::Lines => [t("lines", "Linien"); 2],
        ThingKind::Ground => [t("ground line", "Geländelinie"); 2],
        ThingKind::Chain(_) => [
            t("dimension chain", "Maßkette"),
            t("dimension chains", "Maßketten"),
        ],
        ThingKind::Value => [
            t("running dimension", "Laufmaß"),
            t("running dimensions", "Laufmaße"),
        ],
        ThingKind::Length => [
            t("single dimension", "Einzelmaß"),
            t("single dimensions", "Einzelmaße"),
        ],
        ThingKind::Overall => [
            t("overall dimension", "Gesamtmaß"),
            t("overall dimensions", "Gesamtmaße"),
        ],
        ThingKind::Slope => [t("angle", "Winkel"), t("angles", "Winkel")],
        ThingKind::Height => [t("height", "Höhe"), t("heights", "Höhen")],
        ThingKind::Axis => [t("grid line", "Achse"), t("grid lines", "Achsen")],
        ThingKind::Spacing => [
            t("distance of grid lines", "Achsabstand"),
            t("distances of grid lines", "Achsabstände"),
        ],
        ThingKind::Trace => [
            t("cutting line", "Schnittlinie"),
            t("cutting lines", "Schnittlinien"),
        ],
        ThingKind::Letter => [
            t("letter of a section", "Schnittbuchstabe"),
            t("letters of sections", "Schnittbuchstaben"),
        ],
        ThingKind::Ring => [
            t("outline of a detail", "Detailkreis"),
            t("outlines of details", "Detailkreise"),
        ],
        ThingKind::Number => [
            t("part number", "Positionsnummer"),
            t("part numbers", "Positionsnummern"),
        ],
        ThingKind::Note => [t("text", "Text"), t("texts", "Texte")],
        ThingKind::Bore => [
            t("label of holes", "Bohrungstext"),
            t("labels of holes", "Bohrungstexte"),
        ],
        ThingKind::Fixing => [
            t("fastening row", "Befestigungsreihe"),
            t("fastening rows", "Befestigungsreihen"),
        ],
        ThingKind::Fastener => [t("fasteners", "Verbindungsmittel"); 2],
        ThingKind::Fastening => [
            t("label of fasteners", "Text zu Verbindungsmitteln"),
            t("labels of fasteners", "Texte zu Verbindungsmitteln"),
        ],
        ThingKind::Spot => [t("mark", "Zeichen"), t("marks", "Zeichen")],
        ThingKind::SpotText => [
            t("text of a mark", "Text eines Zeichens"),
            t("texts of marks", "Texte von Zeichen"),
        ],
        ThingKind::North => [
            t("north arrow", "Nordpfeil"),
            t("north arrows", "Nordpfeile"),
        ],
        ThingKind::Frame => [t("frame", "Rahmen"); 2],
        ThingKind::TitleBlock => [t("title block", "Schriftfeld"); 2],
        ThingKind::PartList => [t("part list", "Stückliste"); 2],
        ThingKind::Remarks => [t("remarks", "Bemerkungen"); 2],
        ThingKind::OwnDimension => [
            t("dimension by hand", "Maß von Hand"),
            t("dimensions by hand", "Maße von Hand"),
        ],
        ThingKind::OwnAngle => [
            t("angle by hand", "Winkel von Hand"),
            t("angles by hand", "Winkel von Hand"),
        ],
        ThingKind::OwnRound => [
            t("diameter by hand", "Durchmesser von Hand"),
            t("diameters by hand", "Durchmesser von Hand"),
        ],
        ThingKind::OwnLevel => [
            t("height by hand", "Höhenkote von Hand"),
            t("heights by hand", "Höhenkoten von Hand"),
        ],
        ThingKind::Figure => [t("number", "Maßzahl"), t("numbers", "Maßzahlen")],
        ThingKind::OwnShape(OwnForm::Line | OwnForm::Closed) => {
            [t("line by hand", "Linie"), t("lines by hand", "Linien")]
        }
        ThingKind::OwnShape(OwnForm::Rectangle) => {
            [t("rectangle", "Rechteck"), t("rectangles", "Rechtecke")]
        }
        ThingKind::OwnShape(OwnForm::Circle) => [t("circle", "Kreis"), t("circles", "Kreise")],
        ThingKind::OwnShape(OwnForm::Arc) => [t("arc", "Bogen"), t("arcs", "Bögen")],
        ThingKind::OwnShape(OwnForm::Cloud) => {
            [t("revision cloud", "Wolke"), t("revision clouds", "Wolken")]
        }
        ThingKind::OwnArea => [t("face", "Fläche"), t("faces", "Flächen")],
        ThingKind::OwnText => [t("text by hand", "Text"), t("texts by hand", "Texte")],
        ThingKind::OwnNote => [t("note", "Hinweis"), t("notes", "Hinweise")],
        ThingKind::OwnSign => [t("sign", "Zeichen"); 2],
        ThingKind::OwnPicture => [t("picture", "Bild"), t("pictures", "Bilder")],
    }
}

/// The word for a kind in the answers of commands.
pub(super) fn kind_key(kind: ThingKind) -> &'static str {
    match kind {
        ThingKind::View => "view",
        ThingKind::Name => "name",
        ThingKind::Part => "part",
        ThingKind::Lines => "lines",
        ThingKind::Ground => "ground",
        ThingKind::Chain(_) => "chain",
        ThingKind::Value => "value",
        ThingKind::Length => "length",
        ThingKind::Overall => "overall",
        ThingKind::Slope => "slope",
        ThingKind::Height => "height",
        ThingKind::Axis => "axis",
        ThingKind::Spacing => "spacing",
        ThingKind::Trace => "trace",
        ThingKind::Letter => "letter",
        ThingKind::Ring => "ring",
        ThingKind::Number => "number",
        ThingKind::Note => "note",
        ThingKind::Bore => "bore",
        ThingKind::Fixing => "fixing",
        ThingKind::Fastener => "fastener",
        ThingKind::Fastening => "fastening",
        ThingKind::Spot => "spot",
        ThingKind::SpotText => "spot_text",
        ThingKind::North => "north",
        ThingKind::Frame => "frame",
        ThingKind::TitleBlock => "title",
        ThingKind::PartList => "list",
        ThingKind::Remarks => "remarks",
        ThingKind::OwnDimension => "own_dimension",
        ThingKind::OwnAngle => "own_angle",
        ThingKind::OwnRound => "own_round",
        ThingKind::OwnLevel => "own_level",
        ThingKind::Figure => "figure",
        ThingKind::OwnShape(form) => match form {
            OwnForm::Line | OwnForm::Closed => "own_line",
            OwnForm::Rectangle => "own_rectangle",
            OwnForm::Circle => "own_circle",
            OwnForm::Arc => "own_arc",
            OwnForm::Cloud => "own_cloud",
        },
        ThingKind::OwnArea => "own_area",
        ThingKind::OwnText => "own_text",
        ThingKind::OwnNote => "own_note",
        ThingKind::OwnSign => "own_sign",
        ThingKind::OwnPicture => "own_picture",
    }
}

/// What a key was the key of, as far as it tells.
pub(super) fn kind_of(key: &str) -> ThingKind {
    let pieces: Vec<&str> = source_of(key).1.split('/').skip(1).collect();
    let Some((first, rest)) = pieces.split_first() else {
        return ThingKind::View;
    };
    match (*first, rest) {
        ("name", _) => ThingKind::Name,
        ("part", _) => ThingKind::Part,
        ("number", _) => ThingKind::Number,
        ("chain", [_]) => ThingKind::Chain(Beside::Below),
        ("chain", _) => ThingKind::Value,
        ("length", _) => ThingKind::Length,
        ("overall", _) => ThingKind::Overall,
        ("slope", _) => ThingKind::Slope,
        ("height", _) => ThingKind::Height,
        ("grid", [_]) => ThingKind::Axis,
        ("grid", _) => ThingKind::Spacing,
        ("trace", [_]) => ThingKind::Trace,
        ("trace", _) => ThingKind::Letter,
        ("ring", [_]) => ThingKind::Ring,
        ("ring", _) => ThingKind::Letter,
        ("bore", _) => ThingKind::Bore,
        ("fixing", [_, "text"]) => ThingKind::Note,
        ("fixing", _) => ThingKind::Fixing,
        ("fastener", _) => ThingKind::Fastener,
        ("fastening", _) => ThingKind::Fastening,
        ("distances", [_] | [_, _]) => ThingKind::Chain(Beside::Inside),
        ("distances", _) => ThingKind::Length,
        ("spot", [_, "text", ..]) => ThingKind::SpotText,
        ("spot", _) => ThingKind::Spot,
        ("north", _) => ThingKind::North,
        ("ground", _) => ThingKind::Ground,
        ("lines" | "dashed", _) => ThingKind::Lines,
        _ => ThingKind::Note,
    }
}

pub(super) fn capital(text: &str) -> String {
    let mut letters = text.chars();
    let first = letters.next().map(char::to_uppercase);
    first.into_iter().flatten().chain(letters).collect()
}

/// What stands over a view, or else its key.
fn view_name<'a>(sheet: &'a Sheet, key: &'a str) -> &'a str {
    let view = sheet.views.iter().find(|view| view.key == key);
    let name = view.map(|view| view.name.trim());
    name.filter(|name| !name.is_empty()).unwrap_or(key)
}

/// A thing in plain words, such as `Dimension chain below`.
pub(super) fn thing_name(thing: &Thing, sheet: &Sheet, model: &Model) -> Message {
    let [word, _] = kind_words(thing.kind);
    let both = |en: &str, de: &str, rest: &str| {
        let space = if rest.is_empty() { "" } else { " " };
        Message::new(
            format!("{}{space}{rest}", capital(en)),
            format!("{}{space}{rest}", capital(de)),
        )
    };
    match thing.kind {
        // Its name says already that it is one: “Front view”, “Section A–A”.
        ThingKind::View => match view_name(sheet, &thing.key) {
            name if name == thing.key => both(word.en, word.de, name),
            name => Message::new(name, name),
        },
        ThingKind::Name => Message::new(
            format!("{} “{}”", capital(word.en), thing.text),
            format!("{} „{}“", capital(word.de), thing.text),
        ),
        ThingKind::Part => match thing.parts.first() {
            Some(id) => {
                let name = model.called(ElementId(*id));
                Message::new(name.clone(), name)
            }
            None => both(word.en, word.de, ""),
        },
        ThingKind::Fastener => {
            let joint = thing.key.rsplit_once("/j").map_or("", |(_, joint)| joint);
            both(word.en, word.de, &format!("#{joint}"))
        }
        ThingKind::Chain(side) => {
            let side = match side {
                Beside::Below => t("below", "unten"),
                Beside::Right => t("on the right", "rechts"),
                Beside::Above => t("above", "oben"),
                Beside::Left => t("on the left", "links"),
                Beside::Inside => t("inside", "innen"),
            };
            Message::new(
                format!("{} {}", capital(word.en), side.en),
                format!("{} {}", capital(word.de), side.de),
            )
        }
        _ if is_of_room(&thing.key) && thing.room.is_some() => {
            let name = thing.room.as_ref().map_or("", |room| &room.name);
            room_name(name)
        }
        _ => both(word.en, word.de, &thing.text),
    }
}

/// Whether it is the name and the size of a room.
fn is_of_room(key: &str) -> bool {
    let mut steps = source_of(key).1.split('/').skip(1);
    steps.next() == Some("note") && steps.next().is_some_and(|own| own.starts_with("room-"))
}

/// A room by its name, such as `Room “Bath”`. One without a name is called by its number already.
fn room_name(name: &str) -> Message {
    let number = ["Raum ", "Room "]
        .iter()
        .find_map(|own| name.strip_prefix(own));
    if number.is_some_and(|own| own.parse::<usize>().is_ok()) {
        return Message::new(name, name);
    }
    Message::new(format!("Room “{name}”"), format!("Raum „{name}“"))
}

/// How many of which kinds, such as `2 part numbers, 1 angle`.
fn counted(kinds: impl Iterator<Item = ThingKind>) -> (String, String) {
    let mut counts: BTreeMap<&'static str, (usize, [Text; 2])> = BTreeMap::new();
    for kind in kinds {
        let own = counts.entry(kind_key(kind));
        own.or_insert((0, kind_words(kind))).0 += 1;
    }
    let all = counts.into_values().map(|(count, [one, many])| {
        (
            format!("{count} {}", plural(count, one.en, many.en)),
            format!("{count} {}", plural(count, one.de, many.de)),
        )
    });
    let (en, de): (Vec<String>, Vec<String>) = all.unzip();
    (en.join(", "), de.join(", "))
}

/// Names in quotation marks of both languages, the first few of them.
pub(super) fn quoted(names: &[&str]) -> (String, String) {
    let list = |open: char, close: char| {
        let own = names.iter().take(MOST_NAMED);
        let mut own: Vec<String> = own.map(|name| format!("{open}{name}{close}")).collect();
        if names.len() > MOST_NAMED {
            own.push("…".to_owned());
        }
        own.join(", ")
    };
    (list('“', '”'), list('„', '“'))
}

/// The changes by hand that find nothing to change, view by view.
fn sleeping(drawing: &Drawing, sheet: &Sheet) -> Vec<Message> {
    let all: Vec<(&String, &Change)> = drawing.changes.iter().collect();
    let mut lost_faces = BTreeSet::new();
    let mut by_view: BTreeMap<&str, (Vec<ThingKind>, Vec<Message>)> = BTreeMap::new();
    for at in &sheet.asleep {
        let Some((key, change)) = all.get(*at) else {
            continue;
        };
        // What somebody put there says so itself.
        if own::id_in(key).is_some() {
            continue;
        }
        let view = view_of(key);
        // It was said when the view was taken away.
        if drawing.view(view).is_some_and(|view| view.away) {
            continue;
        }
        let (kinds, rooms) = by_view.entry(view).or_default();
        if drawing.part_shown().is_some() && key.contains("was-") {
            lost_faces.insert(view);
        }
        match change.room.as_ref().filter(|_| is_of_room(key)) {
            Some(room) => rooms.push(room_name(&room.name)),
            None => kinds.push(kind_of(key)),
        }
    }
    let said = by_view.into_iter().map(|(view, (kinds, mut names))| {
        let count = kinds.len() + names.len();
        if !kinds.is_empty() {
            let (en, de) = counted(kinds.into_iter());
            names.insert(0, Message::new(en, de));
        }
        let (en, de) = listed(&names);
        let old = drawing.view(view).map(|view| view.name.as_str());
        let name = match view_name(sheet, view) {
            name if name == view => old.filter(|old| !old.is_empty()).unwrap_or(view),
            name => name,
        };
        if lost_faces.contains(view) {
            return Message::new(
                format!(
                    "“{name}”: {count} {} by hand {} nothing to go with any more ({en}). Changes at lost cut faces must be set again, even if the cut returns. resetinplan lost=yes drops the unused changes.",
                    plural(count, "change", "changes"),
                    plural(count, "has", "have"),
                ),
                format!(
                    "„{name}“: {count} {} von Hand {} nichts mehr, wozu {} ({de}). Änderungen an verlorenen Schnittflächen neu setzen, auch wenn der Schnitt zurückkommt. „implanzurück verlorene=ja“ verwirft die ungenutzten Änderungen.",
                    plural(count, "Änderung", "Änderungen"),
                    plural(count, "findet", "finden"),
                    plural(count, "sie gehört", "sie gehören"),
                ),
            );
        }
        Message::new(
            format!(
                "“{name}”: {count} {} by hand {} nothing to go with any more ({en}). {} kept and {} again when it comes back; resetinplan lost=yes drops {}.",
                plural(count, "change", "changes"),
                plural(count, "has", "have"),
                plural(count, "It is", "They are"),
                plural(count, "works", "work"),
                plural(count, "it", "them"),
            ),
            format!(
                "„{name}“: {count} {} von Hand {} nichts mehr, wozu {} ({de}). {} aufgehoben und {} wieder, wenn es zurückkommt; „implanzurück verlorene=ja“ verwirft sie.",
                plural(count, "Änderung", "Änderungen"),
                plural(count, "findet", "finden"),
                plural(count, "sie gehört", "sie gehören"),
                plural(count, "Sie bleibt", "Sie bleiben"),
                plural(count, "gilt", "gelten"),
            ),
        )
    });
    said.collect()
}

pub(super) fn next_paper(paper: Paper) -> Option<Paper> {
    match paper {
        Paper::A4 => Some(Paper::A3),
        Paper::A3 => Some(Paper::A2),
        Paper::A2 => Some(Paper::A1),
        Paper::A1 => Some(Paper::A0),
        Paper::A0 => None,
    }
}

/// What the list of plans says about views that leave parts out.
pub(super) fn leaving_out(views: &[&Placed]) -> (String, String) {
    let views = views.iter().map(|view| {
        let count = view.show.without.len();
        let name = view.called();
        (
            format!(
                ", “{name}” leaves {count} {} out",
                plural(count, "part", "parts")
            ),
            format!(
                ", „{name}“ lässt {count} {} weg",
                plural(count, "Teil", "Teile")
            ),
        )
    });
    let (en, de): (Vec<String>, Vec<String>) = views.unzip();
    (en.concat(), de.concat())
}

/// Whether nothing of a view is on the paper.
pub(super) fn is_beside(sheet: &Sheet, view: &SheetView) -> bool {
    view.low.cmpge(sheet.size).any() || view.high.cmple(DVec2::ZERO).any()
}

/// Views that lie where they are cut off or cannot be read.
fn in_the_way(sheet: &Sheet, drawing: &Drawing) -> Vec<Message> {
    let name = |at: usize| {
        let view = sheet.views.get(at);
        view.map_or("", |view| view_name(sheet, &view.key))
    };
    let of = |wanted: fn(&Clash) -> Option<usize>| -> Vec<&str> {
        sheet.clashes.iter().filter_map(wanted).map(name).collect()
    };
    let over_edge = sheet.clashes.iter().filter_map(|clash| match clash {
        Clash::OverEdge(at) => Some(*at),
        _ => None,
    });
    let is_beside = |at: &usize| {
        let view = sheet.views.get(*at);
        view.is_some_and(|view| is_beside(sheet, view))
    };
    let (beside, over_edge): (Vec<usize>, Vec<usize>) = over_edge.partition(is_beside);
    let [beside, over_edge] = [beside, over_edge].map(|all| {
        let names = all.into_iter().map(name);
        names.collect::<Vec<&str>>()
    });
    let larger = next_paper(drawing.paper()).map(paper_key);
    let (more_en, more_de) = match larger {
        Some(name) => (
            format!(" or the next larger paper: arrangeplan paper={name}"),
            format!(" oder das nächstgrößere Papier: „plananordnen papier={name}“"),
        ),
        None => (String::new(), String::new()),
    };
    let over_title = of(|clash| match clash {
        Clash::OverTitle(at) => Some(*at),
        _ => None,
    });
    let mut said = Vec::new();
    if !beside.is_empty() {
        let (en, de) = quoted(&beside);
        let count = beside.len();
        said.push(Message::new(
            format!(
                "{} {en} {} beside the paper and will not be printed. Move it onto the paper, or take a smaller scale{more_en}.",
                plural(count, "The view", "The views"),
                plural(count, "lies", "lie"),
            ),
            format!(
                "{} {de} {} neben dem Papier und {} nicht gedruckt. Auf das Papier schieben hilft, ein kleinerer Maßstab{more_de}.",
                plural(count, "Die Ansicht", "Die Ansichten"),
                plural(count, "liegt", "liegen"),
                plural(count, "wird", "werden"),
            ),
        ));
    }
    if !over_edge.is_empty() {
        let (en, de) = quoted(&over_edge);
        let count = over_edge.len();
        said.push(Message::new(
            format!(
                "{} {en} {} over the edge of the paper. Move {}, or take a smaller scale{more_en}.",
                plural(count, "The view", "The views"),
                plural(count, "runs", "run"),
                plural(count, "it", "them"),
            ),
            format!(
                "{} {de} {} über den Rand des Papiers. Verschieben hilft, ein kleinerer Maßstab{more_de}.",
                plural(count, "Die Ansicht", "Die Ansichten"),
                plural(count, "läuft", "laufen"),
            ),
        ));
    }
    if !over_title.is_empty() {
        let (en, de) = quoted(&over_title);
        let count = over_title.len();
        said.push(Message::new(
            format!(
                "{} {en} {} into the part list or the title block.",
                plural(count, "The view", "The views"),
                plural(count, "runs", "run"),
            ),
            format!(
                "{} {de} {} in die Stückliste oder das Schriftfeld.",
                plural(count, "Die Ansicht", "Die Ansichten"),
                plural(count, "läuft", "laufen"),
            ),
        ));
    }
    let pairs = sheet.clashes.iter().filter_map(|clash| match clash {
        Clash::Overlap(a, b) => Some((name(*a), name(*b))),
        _ => None,
    });
    let pairs = pairs.take(MOST_NAMED).map(|(a, b)| {
        Message::new(
            format!("The views “{a}” and “{b}” lie over each other."),
            format!("Die Ansichten „{a}“ und „{b}“ liegen übereinander."),
        )
    });
    said.extend(pairs);
    // What cures all of it is said once.
    if let Some(first) = said.first_mut() {
        let (en, de) = if drawing.scale_by_hand {
            let words = |language| scale_words(drawing.scale, language);
            (
                format!(
                    " arrangeplan lays all views out anew and keeps your scale {}; plansetup scale=0 looks for one that has room.",
                    words(Language::English)
                ),
                format!(
                    " „plananordnen“ ordnet alle Ansichten neu an und behält deinen Maßstab {}; „planeinstellen maßstab=0“ sucht einen, der passt.",
                    words(Language::German)
                ),
            )
        } else {
            (
                " arrangeplan lays all views out anew.".to_owned(),
                " „plananordnen“ ordnet alle Ansichten neu an.".to_owned(),
            )
        };
        first.en += &en;
        first.de += &de;
    }
    said
}

/// How many of the parts are gone that a plan or a view was made of.
pub(super) fn parts_gone(gone: usize, all: usize, view: Option<&str>) -> Message {
    let (en, de) = match view {
        Some(view) => (
            format!("the view “{view}” shows"),
            format!("Von den {all} Teilen der Ansicht „{view}“"),
        ),
        None => (
            "this plan was made of".to_owned(),
            format!("Von den {all} Teilen, aus denen dieser Plan gemacht ist,"),
        ),
    };
    Message::new(
        format!(
            "{gone} of the {all} parts {en} {} no longer there.",
            plural(gone, "is", "are")
        ),
        format!("{de} {} {gone} nicht mehr da.", plural(gone, "ist", "sind")),
    )
}

/// What is to be said about how the views look at their timber and hang on it.
pub(super) fn of_views(
    drawing: &Drawing,
    sheet: &Sheet,
    stands: &[SheetView],
    model: &Model,
) -> Vec<Message> {
    let mut said = Vec::new();
    let mut say = |names: &[&str], en: [&str; 2], de: [&str; 2]| {
        if !names.is_empty() {
            let (all_en, all_de) = quoted(names);
            let count = names.len();
            said.push(Message::new(
                format!("{all_en} {}.", plural(count, en[0], en[1])),
                format!("{all_de} {}.", plural(count, de[0], de[1])),
            ));
        }
    };
    let stand = |view: &Placed| stands.iter().find(|own| own.key == view.id);
    let turned = drawing.shown_views().filter(|view| {
        let Some(toward) = stand(view).map(toward) else {
            return false;
        };
        let (piece, from) = (view.piece.as_ref(), view.seen_from.as_ref());
        piece.is_some_and(|piece| piece.is_seen_otherwise(toward, model))
            || from.is_some_and(|from| from.is_other_side(toward, model))
    });
    // With the name that it has now: a view of the front can be one of the left by this.
    let turned: Vec<&str> = turned.map(|view| view_name(sheet, &view.id)).collect();
    say(
        &turned,
        [
            "shows its timber from another direction now",
            "show their timber from another direction now",
        ],
        [
            "zeigt das Holz jetzt aus einer anderen Richtung",
            "zeigen das Holz jetzt aus einer anderen Richtung",
        ],
    );
    let unmarked: Vec<&str> = sheet.unmarked.iter().map(String::as_str).collect();
    say(
        &unmarked,
        ["is drawn in no view", "are drawn in no view"],
        [
            "ist in keiner Ansicht eingezeichnet",
            "sind in keiner Ansicht eingezeichnet",
        ],
    );
    let free = drawing.shown_views().filter(|view| {
        let mut places = view.hangs_on();
        places.any(|place| place.part().is_none())
    });
    let free: Vec<&str> = free.map(Placed::called).collect();
    say(
        &free,
        [
            "hangs on no timber and stays where it is when the model changes",
            "hang on no timber and stay where they are when the model changes",
        ],
        [
            "hängt an keinem Holz und bleibt stehen, wenn sich das Modell ändert",
            "hängen an keinem Holz und bleiben stehen, wenn sich das Modell ändert",
        ],
    );
    let far: Vec<&str> = drawing
        .too_far(stands)
        .into_iter()
        .map(Placed::called)
        .collect();
    say(
        &far,
        [
            "came loose from its line, which would lead too far off the paper",
            "came loose from their lines, which would lead too far off the paper",
        ],
        [
            "hat sich aus ihrer Flucht gelöst, sie läge sonst zu weit neben dem Papier",
            "haben sich aus ihrer Flucht gelöst, sie lägen sonst zu weit neben dem Papier",
        ],
    );
    said
}

/// What is to be said about the picture of a plan, the gravest first, because the window may show no more than that: what
/// is missing or cut off, what lies over other things, changes that wait, and last numbers and lists. `views` are those
/// that show something now, with their names; `has_list` says that all rows of its part list are wanted; `of_parts` is
/// what there is to say about the parts.
pub(super) fn notices(
    drawing: &Drawing,
    sheet: &Sheet,
    views: &[(String, String)],
    has_list: bool,
    of_parts: &[Message],
) -> Vec<Message> {
    let mut said = Vec::new();
    let is_seen = |id: &str| views.iter().any(|(key, _)| key == id);
    let gone = drawing.shown_views().filter(|view| !is_seen(&view.id));
    let gone: Vec<&str> = gone.map(Placed::called).collect();
    if !gone.is_empty() {
        let (en, de) = quoted(&gone);
        said.push(Message::new(
            format!(
                "Nothing is left to see in {} {en}, so {} left out. The place is kept.",
                plural(gone.len(), "the view", "the views"),
                plural(gone.len(), "it is", "they are"),
            ),
            format!(
                "In {} {de} ist nichts mehr zu sehen, deshalb {}. Der Platz bleibt gemerkt.",
                plural(gone.len(), "der Ansicht", "den Ansichten"),
                plural(gone.len(), "fehlt sie", "fehlen sie"),
            ),
        ));
    }
    let new = views.iter().filter(|(key, _)| drawing.view(key).is_none());
    let left_out = |key: &str| {
        let own = drawing.part.as_ref();
        own.is_some_and(|own| own.leaves_out(key))
    };
    let (left, new): (Vec<_>, Vec<_>) = new.partition(|(key, _)| left_out(key));
    let named = |views: Vec<&'_ (String, String)>| -> Vec<String> {
        let names = views.into_iter();
        let names = names.map(|(key, name)| if name.is_empty() { key } else { name });
        names.cloned().collect()
    };
    let (left, new) = (named(left), named(new));
    let new: Vec<&str> = new.iter().map(String::as_str).collect();
    if !new.is_empty() {
        let (en, de) = quoted(&new);
        said.push(Message::new(
            format!(
                "{} {en} {} no place on this plan yet. arrangeplan lays the views out anew with {}.",
                plural(new.len(), "The view", "The views"),
                plural(new.len(), "has", "have"),
                plural(new.len(), "it", "them"),
            ),
            format!(
                "{} {de} {} auf diesem Plan noch keinen Platz. „plananordnen“ ordnet die Ansichten neu an und nimmt {} mit.",
                plural(new.len(), "Die Ansicht", "Die Ansichten"),
                plural(new.len(), "hat", "haben"),
                plural(new.len(), "sie", "sie"),
            ),
        ));
    }
    if !left.is_empty() {
        let left: Vec<&str> = left.iter().map(String::as_str).collect();
        let (en, de) = quoted(&left);
        said.push(Message::new(
            format!("No room on this paper: {en}. A larger one helps: arrangeplan paper=a3."),
            format!(
                "Kein Platz auf diesem Papier: {de}. Ein größeres hilft: „plananordnen papier=a3“."
            ),
        ));
    }
    said.extend(in_the_way(sheet, drawing));
    said.extend(sleeping(drawing, sheet));
    said.extend(of_parts.iter().cloned());
    // The views without a place are named above.
    let count = sheet.omitted.saturating_sub(sheet.unplaced.len());
    if count > 0 {
        // Not all that can be missing has a name.
        let [en, de] = [Language::English, Language::German].map(|language| {
            let named = sheet.named_without_room(language);
            let colon = if named.is_empty() { "" } else { ": " };
            format!("{colon}{named}")
        });
        said.push(Message::new(
            format!(
                "{count} {} found no room{en}. A larger scale helps.",
                plural(count, "dimension or number", "dimensions or numbers"),
            ),
            format!(
                "{count} {} keinen Platz{de}. Ein größerer Maßstab hilft.",
                plural(count, "Maß oder Nummer fand", "Maße oder Nummern fanden"),
            ),
        ));
    }
    said.extend(said_unlabelled(sheet));
    if sheet.unlisted > 0 && has_list {
        said.push(Message::new(
            "The part list has no room beside the title block. When the plan is printed it follows whole on the next sheet.",
            "Die Stückliste hat neben dem Schriftfeld keinen Platz. Beim Drucken folgt sie ganz auf dem nächsten Blatt.",
        ));
    }
    said
}

/// How many fasteners stand without a label in views that only have one where there is room.
pub(crate) fn said_unlabelled(sheet: &Sheet) -> Option<Message> {
    let count = sheet.unlabelled;
    (count > 0).then(|| {
        Message::new(
            format!("Fasteners without a label: {count}. A larger scale helps."),
            format!("Verbindungsmittel ohne Beschriftung: {count}. Ein größerer Maßstab hilft."),
        )
    })
}

/// The word for a sign that somebody put on a plan.
pub(super) fn sign_word(sign: SignOf) -> Text {
    match sign {
        SignOf::North => t("north arrow", "Nordpfeil"),
        SignOf::Scale => t("scale bar", "Maßstabsleiste"),
        SignOf::Bolt => t("sign for a bolt", "Bolzenzeichen"),
        SignOf::Screw => t("sign for a screw", "Schraubenzeichen"),
        SignOf::Dowel => t("sign for a dowel", "Stabdübelzeichen"),
        SignOf::Nail => t("sign for a nail", "Nagelzeichen"),
        SignOf::Hole => t("sign for a hole", "Lochzeichen"),
    }
}

/// The word for something that somebody put on a plan.
fn own_word(kind: &Kind) -> Text {
    match kind {
        Kind::Dimension(_) => t("dimension", "Maß"),
        Kind::Angle(_) => t("angle", "Winkel"),
        Kind::Round(own) if own.is_radius => t("radius", "Radius"),
        Kind::Round(_) => t("diameter", "Durchmesser"),
        Kind::Level(_) => t("height", "Höhenkote"),
        Kind::Shape(own) => {
            let [word, _] = kind_words(ThingKind::OwnShape(own.form));
            word
        }
        Kind::Area(_) => t("face", "Fläche"),
        Kind::Text(_) => t("text", "Text"),
        Kind::Note(_) => t("note", "Hinweis"),
        Kind::Sign(own) => sign_word(own.sign),
        Kind::Picture(_) => t("picture", "Bild"),
        Kind::Newer => t("entry", "Eintrag"),
    }
}

/// What is written on a thing and on what belongs to it.
pub(super) fn written(sheet: &Sheet, key: &str) -> Vec<String> {
    let inside = format!("{key}/");
    let is_own = |thing: Option<u32>| {
        let thing = thing.and_then(|at| usize::try_from(at).ok());
        let thing = thing.and_then(|at| sheet.things.get(at));
        thing.is_some_and(|thing| thing.key == key || thing.key.starts_with(&inside))
    };
    let texts = sheet.texts.iter().filter(|text| is_own(text.thing));
    texts.map(|text| text.content.clone()).collect()
}

/// The numbers on each thing that somebody put on a plan. Of one that cannot be drawn it is the last ones.
pub(super) fn numbers_on(
    drawing: &Drawing,
    sheet: &Sheet,
    last: Option<&BTreeMap<u64, Vec<String>>>,
) -> BTreeMap<u64, Vec<String>> {
    let all = drawing.own.iter().map(|own| {
        let mut numbers = written(sheet, &own.key());
        if numbers.is_empty() {
            let last = last.and_then(|last| last.get(&own.id));
            let last = last.filter(|last| !last.is_empty());
            numbers.clone_from(last.unwrap_or(&own.numbers));
        }
        numbers.truncate(own::MOST_NUMBERS);
        (own.id, numbers)
    });
    all.collect()
}

/// What somebody put on a plan by its numbers, such as `Dimension 625 / 1875`, also by its last ones. One without
/// numbers is called by its view and by what it measures there.
pub(super) fn own_name(own: &Own, page: &OnSheet<'_>) -> Message {
    let word = own_word(&own.kind);
    let text = match &own.kind {
        Kind::Text(own) => Some(&own.text),
        Kind::Note(own) => Some(&own.text),
        _ => None,
    };
    if let Some(text) = text {
        let line = text.lines().find(|line| !line.trim().is_empty());
        let line = line.unwrap_or_default().trim();
        let mut short: String = line.chars().take(MOST_QUOTED).collect();
        if short.len() < line.len() || text.lines().count() > 1 {
            short.push('…');
        }
        return Message::new(
            format!("{} “{short}”", capital(word.en)),
            format!("{} „{short}“", capital(word.de)),
        );
    }
    let sheet = page.sheet;
    let scene = page.seen.scene(&own.view, page.around.model);
    let numbers = page.numbers.get(&own.id).map_or(&[][..], Vec::as_slice);
    if !numbers.is_empty() {
        let more = if numbers.len() > MOST_NAMED {
            " / …"
        } else {
            ""
        };
        let numbers = numbers.iter().take(MOST_NAMED).map(String::as_str);
        let numbers = numbers.collect::<Vec<_>>().join(" / ");
        return Message::new(
            format!("{} {numbers}{more}", capital(word.en)),
            format!("{} {numbers}{more}", capital(word.de)),
        );
    }
    let parts = own.parts(scene).into_iter();
    let parts = parts.map(|id| scene.model.called(ElementId(id)));
    let place = (!own.view.is_empty()).then(|| format!("“{}”", view_name(sheet, &own.view)));
    let all: Vec<String> = place.into_iter().chain(parts).take(MOST_NAMED).collect();
    if all.is_empty() {
        return Message::new(capital(word.en), capital(word.de));
    }
    let all = all.join(", ");
    let german = all.replace('“', "„").replace('”', "“");
    Message::new(
        format!("{} ({all})", capital(word.en)),
        format!("{} ({german})", capital(word.de)),
    )
}

/// The dimensions in a list whose place says why they are named.
fn own_list(names: &[Message]) -> (usize, String, String) {
    let (en, de) = listed(names);
    (names.len(), en, de)
}

/// The true size of a dimension or an angle that is seen shortened.
pub(super) fn true_size(own: &Own, page: &OnSheet<'_>) -> Option<Shortened> {
    let view = page.sheet.views.iter().find(|view| view.key == own.view)?;
    shortened(
        &own.kind,
        Ways::of(view),
        page.seen.scene(&own.view, page.around.model),
    )
}

/// A dimension or an angle that says less than what is, with the true size.
pub(super) fn said_shortened(own: &Own, page: &OnSheet<'_>) -> Option<Message> {
    let is = true_size(own, page)?;
    let name = own_name(own, page);
    let sizes = |language: Language| match &is {
        Shortened::Lengths(all) => {
            // Its words stand in the name already.
            let writing = match &own.kind {
                Kind::Dimension(own) => own.text.writing,
                _ => Writing::default(),
            };
            let bare = ValueText {
                writing,
                ..ValueText::default()
            };
            let figures = page.seen.input().figures;
            let all = all.iter().take(MOST_NAMED);
            let all = all.map(|own| bare.length(*own, *page.drawing.writing, figures, language));
            all.collect::<Vec<_>>().join(" / ")
        }
        Shortened::Angle(own) => {
            let (text, usual) = (ValueText::default(), Writing::default());
            format!(
                "{}°",
                text.length(*own, usual, Figures::Millimetres, language)
            )
        }
    };
    Some(Message::new(
        format!("{}, on the timber {}", name.en, sizes(Language::English)),
        format!("{}, am Holz {}", name.de, sizes(Language::German)),
    ))
}

/// The dimensions of one's own that are drawn and have a point which stands on nothing any more. Of the `known` ones that
/// is sure already, by their numbers.
pub(super) fn said_loose(page: &OnSheet<'_>, known: &BTreeSet<u64>) -> Option<Message> {
    let all = page.drawing.own.iter();
    let loose = all.filter(|own| {
        let key = own.key();
        let view = page.sheet.views.iter().find(|view| view.key == own.view);
        let is_drawn = || page.sheet.things.iter().any(|thing| thing.key == key);
        let scene = page.seen.scene(&own.view, page.around.model);
        let is_off = |view| known.contains(&own.id) || is_loose(&own.kind, Ways::of(view), scene);
        view.is_some_and(is_off) && is_drawn()
    });
    let names: Vec<Message> = loose.map(|own| own_name(own, page)).collect();
    let (_, en, de) = own_list(&names);
    (!names.is_empty()).then(|| {
        Message::new(
            format!("At a point of these dimensions the timber has no edge or corner, so check its position after a cut: {en}. If it was put at a cut that has moved, put it there again (setinplan point= to=)."),
            format!("An einem Punkt dieser Maße hat das Holz keine Kante oder Ecke, seine Lage nach einem Schnitt prüfen: {de}. Saß er an einer Bearbeitung, die jetzt woanders ist, den Punkt neu setzen („implanwerte punkt= bis=“)."),
        )
    })
}

/// From which end the points of a dimension at cuts count that it did not have `before`.
pub(super) fn said_counted(own: &Own, before: Option<&Own>, page: &OnSheet<'_>) -> Option<Message> {
    let view = page.sheet.views.iter().find(|view| view.key == own.view)?;
    let scene = page.seen.scene(&own.view, page.around.model);
    said_of_cuts(
        &own.kind,
        before.map(|own| &own.kind),
        Ways::of(view),
        scene,
    )
}

/// A plan as it is drawn now.
#[derive(Clone, Copy)]
pub(super) struct OnSheet<'a> {
    pub drawing: &'a Drawing,
    pub sheet: &'a Sheet,
    pub seen: &'a Seen,
    pub around: &'a Around<'a>,
    /// See [`numbers_on`].
    pub numbers: &'a BTreeMap<u64, Vec<String>>,
}

/// Compare the figures as written, including the rounding of the plan and of the dimension.
pub(super) fn section_notices(session: &Session, page: &OnSheet<'_>) -> Vec<Message> {
    let mut notes = Vec::new();
    for (source, request) in page.seen.requests() {
        let Some(ask) = request.permit else { continue };
        let measured = page.drawing.own.iter().filter(|own| {
            if source_of(&own.view).0 != source
                || !matches!(own.kind, Kind::Dimension(_) | Kind::Angle(_))
            {
                return false;
            }
            let key = own.key();
            !page.sheet.outside.contains(&own.id)
                && page.sheet.things.iter().any(|thing| thing.key == key)
        });
        let mut measured = measured.peekable();
        let Some(first) = measured.peek() else {
            continue;
        };
        let Some(view) = page.sheet.views.iter().find(|view| view.key == first.view) else {
            continue;
        };
        let Some(right) = session.former_section_right(ask) else {
            continue;
        };
        if right.dot(view.right).abs() > 1.0 - 1e-6 {
            continue;
        }
        let now = Ways::of(view);
        let old = Ways { right, ..now };
        let language = super::picture::language_of(request);
        let figures = page.seen.input().figures;
        let changed = measured.any(|own| {
            let scene = page.seen.scene(&own.view, page.around.model);
            let values = |ways: Ways| match &own.kind {
                Kind::Dimension(line) => {
                    let (along, feet) = stations(line, ways, |place| place.now(scene)).ok()?;
                    let length = |n| {
                        line.text
                            .length(n, *page.drawing.writing, figures, language)
                    };
                    let mut texts = Vec::new();
                    if line.shows != OwnShows::Running {
                        texts.extend(
                            feet.iter()
                                .zip(feet.iter().skip(1))
                                .map(|(a, b)| length(b.0 - a.0)),
                        );
                    }
                    if line.shows != OwnShows::Each {
                        let first = ways.flat(line.points_now(scene).ok()?.first()?.1);
                        let last = feet.last()?.0;
                        let from = if (first.dot(along) - last).abs() < crate::tied::SAME_PLACE {
                            last
                        } else {
                            feet.first()?.0
                        };
                        texts.extend(feet.iter().map(|foot| length((foot.0 - from).abs())));
                    }
                    Some(texts)
                }
                Kind::Angle(angle) => {
                    let points = angle
                        .points
                        .iter()
                        .map(|point| point.now(scene))
                        .collect::<Result<Vec<_>, _>>()
                        .ok()?;
                    let (_, [a, b]) = angle.at_points(&points)?.sides(|p| ways.flat(p))?;
                    Some(vec![angle.text.angle(a.angle_to(b), language)])
                }
                _ => None,
            };
            values(old) != values(now)
        });
        if changed {
            let name = &view.name;
            notes.push(Message::new(
                format!("{name}: The section follows the rafters instead of the longer side. Check dimensions added by hand; they read differently on older plans."),
                format!("{name}: Der Schnitt richtet sich nach den Sparren statt nach der längeren Seite. Bitte die Maße von Hand prüfen, auf älteren Plänen stehen andere Werte."),
            ));
        }
    }
    notes
}

pub(super) fn missing_cut(name: Message, model: &Model, element: u64, joint: u64) -> Message {
    let part = model.called(ElementId(element));
    let kind = model
        .joint(JointId(joint))
        .map(|own| crate::joints::describe(model, &own.params).label)
        .unwrap_or(Text::new("Cut", "Bearbeitung"));
    Message::new(
        format!(
            "{} rests: {} of joint #{joint} on {part}. The corner is gone or hidden. If it is visible, pick it again.",
            name.en, kind.en
        ),
        format!(
            "{} ruht: {} der Verbindung #{joint} an {part}. Die Ecke fehlt oder ist verdeckt. Ist sie sichtbar, setze den Punkt neu.",
            name.de, kind.de
        ),
    )
}

/// What is to be said of dimensions whose points hang on something that is gone or cannot be seen, that lie outside of
/// the piece that their view shows, that say less than what is, or that this version does not know.
pub(super) fn own_notices(page: OnSheet<'_>) -> Vec<Message> {
    let OnSheet {
        drawing,
        sheet,
        seen,
        around,
        ..
    } = page;
    let model = around.model;
    let is_shown = |view: &str| view.is_empty() || sheet.views.iter().any(|own| own.key == view);
    let is_drawn = |own: &Own| {
        let key = own.key();
        sheet.things.iter().any(|thing| thing.key == key)
    };
    let (mut resting, mut gone, mut unseen) = (Vec::new(), Vec::new(), Vec::new());
    let (mut shorter, mut askew, mut outside) = (Vec::new(), Vec::new(), Vec::new());
    let (mut pointless, mut blind, mut northless) = (Vec::new(), Vec::new(), Vec::new());
    let mut has_drawn = false;
    let mut missing_cuts = Vec::new();
    let mut repick = Vec::new();
    // By what of the walls of a ground plan is missing.
    let mut lost: BTreeMap<Lost, (Message, Vec<Message>)> = BTreeMap::new();
    // The same for dimensions that go on without such a point.
    let mut fewer: BTreeMap<Lost, (Message, Vec<Message>)> = BTreeMap::new();
    let lose = |all: &mut BTreeMap<Lost, (Message, Vec<Message>)>,
                why: Lost,
                scene: Scene<'_>,
                name: Message| {
        let origins = scene.origins;
        let walls = origins.walls.as_ref();
        let walls = walls.or_else(|| origins.sides.as_ref().map(Sides::walls));
        let said = || (why.said(walls), Vec::new());
        all.entry(why).or_insert_with(said).1.push(name);
    };
    let known = drawing.own.iter().filter(|own| own.kind != Kind::Newer);
    for own in known.filter(|own| is_shown(&own.view)) {
        let scene = seen.scene(&own.view, model);
        let name = || own_name(own, &page);
        let is_note = matches!(own.kind, Kind::Note(_));
        match own.now(scene, around) {
            Err(Away::Cut { element, joint }) => {
                missing_cuts.push(missing_cut(name(), model, element, joint));
            }
            Err(Away::Piece | Away::Unseen) if is_note => blind.push(name()),
            Err(Away::Wall(why)) => lose(&mut lost, why, scene, name()),
            Err(_) if is_note => pointless.push(name()),
            Err(Away::North) => northless.push(name()),
            Err(Away::Piece) => gone.push(name()),
            Err(Away::Unseen) => unseen.push(name()),
            Err(Away::Part | Away::Newer) => resting.push(name()),
            Ok(_) if sheet.outside.contains(&own.id) => {
                has_drawn |= own.kind.drawn().is_some();
                outside.push(name());
            }
            Ok(_) if own.kind.drawn().is_some() => {}
            Ok(_) if !is_drawn(own) => resting.push(name()),
            Ok(_) => {
                let places = own.kind.places().into_iter();
                let mut missing: Vec<Away> =
                    places.filter_map(|own| own.now(scene).err()).collect();
                if missing.contains(&Away::Part) {
                    shorter.push(name());
                }
                missing.dedup();
                for why in missing {
                    if let Away::Wall(why) = why {
                        lose(&mut fewer, why, scene, name());
                    }
                }
                if own.may_be_loose()
                    && let Some(view) = sheet.views.iter().find(|view| view.key == own.view)
                    && can_repick(&own.kind, Ways::of(view), scene)
                {
                    repick.push(name());
                }
                askew.extend(said_shortened(own, &page));
            }
        }
    }
    for (key, change) in &drawing.changes {
        let scene = seen.scene(view_of(key), model);
        let places = change.add.iter().chain(&change.drop);
        let mut missing = places.filter_map(|place| place.now(scene).err());
        if let Some(why) = missing.next() {
            let thing = sheet.things.iter().find(|thing| thing.key == *key);
            let [word, _] = kind_words(kind_of(key));
            let word = || Message::new(capital(word.en), capital(word.de));
            let name = thing.map_or_else(word, |thing| thing_name(thing, sheet, model));
            match why {
                Away::Wall(why) => lose(&mut lost, why, scene, name),
                _ => shorter.push(name),
            }
        }
    }
    // A length that may be wrong takes precedence over a sleeping
    // dimension or a suggestion to bind a point more closely.
    let mut said: Vec<_> = said_loose(&page, &BTreeSet::new()).into_iter().collect();
    said.extend(missing_cuts);
    if !repick.is_empty() {
        let (_, en, de) = own_list(&repick);
        said.push(Message::new(
            format!("{en}: a point on the timber is not tied to the cut. Pick the corner again to follow the cut."),
            format!("{de}: Ein Punkt sitzt am Holz, nicht an der Bearbeitung. Setze ihn neu auf die Ecke, damit er mit der Bearbeitung geht."),
        ));
    }
    for (why, names) in lost.into_values() {
        let (_, en, de) = own_list(&names);
        said.push(Message::new(
            format!("{} What hung on it rests until it comes back: {en}. plancontents lists what was put there by hand, removeinplan throws it away.", why.en),
            format!("{} Was daran hing, ruht, bis sie zurückkommt: {de}. „planinhalt“ nennt, was von Hand dazukam, „implanentfernen“ verwirft es.", why.de),
        ));
    }
    for (why, names) in fewer.into_values() {
        let (_, en, de) = own_list(&names);
        said.push(Message::new(
            format!("{} Without that point these measure on to the next one: {en}. It is there again when that comes back.", why.en),
            format!("{} Ohne diesen Punkt wird bis zum nächsten gemessen: {de}. Er ist wieder da, wenn das zurückkommt.", why.de),
        ));
    }
    if !resting.is_empty() {
        let (count, en, de) = own_list(&resting);
        said.push(Message::new(
            format!(
                "{count} {} by hand {} nothing to measure any more and {} left out: {en}. {}",
                plural(count, "dimension", "dimensions"),
                plural(count, "has", "have"),
                plural(count, "is", "are"),
                plural(count, "It is there again when the parts come back; plancontents lists it, removeinplan throws it away.", "They are there again when the parts come back; plancontents lists them, removeinplan throws them away."),
            ),
            format!(
                "{count} {} von Hand {} nichts mehr zu messen und {}: {de}. {}",
                plural(count, "Maß", "Maße"),
                plural(count, "hat", "haben"),
                plural(count, "fehlt", "fehlen"),
                plural(count, "Kommen die Teile zurück, ist es wieder da; „planinhalt“ nennt es, „implanentfernen“ verwirft es.", "Kommen die Teile zurück, sind sie wieder da; „planinhalt“ nennt sie, „implanentfernen“ verwirft sie."),
            ),
        ));
    }
    for (names, why) in [
        (&gone, t("is no longer there", "gibt es nicht mehr")),
        (
            &unseen,
            t(
                "cannot be seen in this view",
                "ist in dieser Ansicht nicht zu sehen",
            ),
        ),
    ] {
        if names.is_empty() {
            continue;
        }
        let (count, en, de) = own_list(names);
        said.push(Message::new(
            format!(
                "The hole or the edge that {} {}, so {} left out: {en}. {}",
                plural(count, "a dimension by hand hangs on", "dimensions by hand hang on"),
                why.en,
                plural(count, "it is", "they are"),
                plural(count, "It is there again when that comes back; plancontents lists it, removeinplan throws it away.", "They are there again when that comes back; plancontents lists them, removeinplan throws them away."),
            ),
            format!(
                "Die Bohrung oder Kante, an der {}, {}; deshalb {}: {de}. {}",
                plural(count, "ein Maß von Hand hängt", "Maße von Hand hängen"),
                why.de,
                plural(count, "fehlt es", "fehlen sie"),
                plural(count, "Kommt sie zurück, ist es wieder da; „planinhalt“ nennt es, „implanentfernen“ verwirft es.", "Kommt sie zurück, sind sie wieder da; „planinhalt“ nennt sie, „implanentfernen“ verwirft sie."),
            ),
        ));
    }
    if !pointless.is_empty() {
        let (count, en, de) = own_list(&pointless);
        said.push(Message::new(
            format!(
                "{count} {} at a part that is gone and {} left out: {en}. {} again when the part comes back; removeinplan throws {} away.",
                plural(count, "note points", "notes point"),
                plural(count, "is", "are"),
                plural(count, "It is there", "They are there"),
                plural(count, "it", "them"),
            ),
            format!(
                "{count} {} auf ein Teil, das es nicht mehr gibt, und {}: {de}. Kommt das Teil zurück, {} wieder da; „implanentfernen“ verwirft {}.",
                plural(count, "Hinweis zeigt", "Hinweise zeigen"),
                plural(count, "fehlt", "fehlen"),
                plural(count, "ist er", "sind sie"),
                plural(count, "ihn", "sie"),
            ),
        ));
    }
    if !blind.is_empty() {
        let (count, en, de) = own_list(&blind);
        said.push(Message::new(
            format!(
                "{count} {} at a hole or an edge that is gone or cannot be seen in this view, and {} left out: {en}. {} again when that comes back; removeinplan throws {} away.",
                plural(count, "note points", "notes point"),
                plural(count, "is", "are"),
                plural(count, "It is there", "They are there"),
                plural(count, "it", "them"),
            ),
            format!(
                "{count} {} auf eine Bohrung oder Kante, die es nicht mehr gibt oder die in dieser Ansicht nicht zu sehen ist, und {}: {de}. Kommt sie zurück, {} wieder da; „implanentfernen“ verwirft {}.",
                plural(count, "Hinweis zeigt", "Hinweise zeigen"),
                plural(count, "fehlt", "fehlen"),
                plural(count, "ist er", "sind sie"),
                plural(count, "ihn", "sie"),
            ),
        ));
    }
    if !northless.is_empty() {
        said.push(Message::new(
            "North is not known here any more, so its arrow is left out. project says where north is.",
            "Wo Norden ist, ist hier nicht mehr bekannt, deshalb fehlt der Nordpfeil. „projekt“ sagt, wo Norden ist.",
        ));
    }
    said.extend(odd(sheet));
    let [beside, over] = drawing.off_paper(sheet).map(|all| {
        let names = all.into_iter().map(|own| own_name(own, &page));
        names.collect::<Vec<Message>>()
    });
    if !beside.is_empty() {
        let (count, en, de) = own_list(&beside);
        said.push(Message::new(
            format!(
                "{en} {} beside the paper and will not be printed.",
                plural(count, "lies", "lie")
            ),
            format!(
                "{de} {} neben dem Papier und {} nicht gedruckt.",
                plural(count, "liegt", "liegen"),
                plural(count, "wird", "werden")
            ),
        ));
    }
    if !over.is_empty() {
        let (count, en, de) = own_list(&over);
        said.push(Message::new(
            format!(
                "{en} {} over the edge of the paper.",
                plural(count, "runs", "run")
            ),
            format!(
                "{de} {} über den Rand des Papiers.",
                plural(count, "läuft", "laufen")
            ),
        ));
    }
    if !outside.is_empty() {
        let (count, en, de) = own_list(&outside);
        let (one_en, all_en, one_de, all_de) = if has_drawn {
            ("thing", "things", "Ding", "Dinge")
        } else {
            ("dimension", "dimensions", "Maß", "Maße")
        };
        said.push(Message::new(
            format!(
                "{count} {} by hand {} outside of the piece that the view shows and {} left out: {en}. {}",
                plural(count, one_en, all_en),
                plural(count, "lies", "lie"),
                plural(count, "is", "are"),
                plural(count, "It is there again when the piece is larger; removeinplan throws it away.", "They are there again when the piece is larger; removeinplan throws them away."),
            ),
            format!(
                "{count} {} von Hand {} außerhalb des Ausschnitts, den die Ansicht zeigt, und {}: {de}. {}",
                plural(count, one_de, all_de),
                plural(count, "liegt", "liegen"),
                plural(count, "fehlt", "fehlen"),
                plural(count, "Ist der Ausschnitt größer, ist es wieder da; „implanentfernen“ verwirft es.", "Ist der Ausschnitt größer, sind sie wieder da; „implanentfernen“ verwirft sie."),
            ),
        ));
    }
    if !shorter.is_empty() {
        let (_, en, de) = own_list(&shorter);
        said.push(Message::new(
            format!("Points of these dimensions hung on parts that are gone, so they measure from the next point on: {en}. The points come back with the parts."),
            format!("Punkte dieser Maße saßen an Teilen, die es nicht mehr gibt; gemessen wird bis zum nächsten Punkt: {de}. Kommen die Teile zurück, sind auch die Punkte wieder da."),
        ));
    }
    said.extend(said_of_own(&askew));
    // Which view they belong to only the newer version knows.
    let newer = drawing.own.iter().filter(|own| own.kind == Kind::Newer);
    let newer = newer.count();
    if newer > 0 {
        said.push(Message::new(
            format!("{newer} {} put on this plan by a newer version of FratoCAD and cannot be shown. They are kept.", plural(newer, "thing was", "things were")),
            format!("{newer} {} aus einer neueren Version von FratoCAD und {} hier nicht zu sehen. Es bleibt alles erhalten.", plural(newer, "Eintrag stammt", "Einträge stammen"), plural(newer, "ist", "sind")),
        ));
    }
    said
}

/// What of texts and faces does not come out as it was meant.
fn odd(sheet: &Sheet) -> Vec<Message> {
    let (mut fields, mut letters, mut dense) = (Vec::new(), Vec::new(), Vec::new());
    for (id, oddity) in &sheet.odd {
        let own = match oddity {
            Oddity::Field(name) => (&mut fields, format!("{{{name}}}")),
            Oddity::Letters(own) => (&mut letters, own.clone()),
            Oddity::Hatching => (&mut dense, own::own_key(*id)),
        };
        if !own.0.contains(&own.1) {
            own.0.push(own.1);
        }
    }
    let list = |own: &[String]| {
        let names: Vec<&str> = own.iter().map(String::as_str).collect();
        quoted(&names)
    };
    let mut said = Vec::new();
    if !fields.is_empty() {
        let (en, de) = list(&fields);
        said.push(Message::new(
            format!("There is nothing to put in for {en}, so it stays as it is typed. Fields are, for example, {{name}}, {{number}}, {{scale}}, {{date}} and {{project}}, and at a part {{part}}, {{size}}, {{length}} and {{material}}."),
            format!("Für {de} gibt es nichts einzusetzen, deshalb steht es da wie getippt. Felder sind zum Beispiel {{name}}, {{nummer}}, {{maßstab}}, {{datum}} und {{projekt}}, an einem Teil auch {{teil}}, {{abmessung}}, {{länge}} und {{material}}."),
        ));
    }
    if !letters.is_empty() {
        let (en, de) = list(&letters);
        said.push(Message::new(
            format!("The typeface of the plans does not have these characters: {en}."),
            format!("Die Schrift der Pläne hat diese Zeichen nicht: {de}."),
        ));
    }
    if !dense.is_empty() {
        let (en, de) = list(&dense);
        said.push(Message::new(
            format!(
                "The hatching has too many lines and is left out: {en}. A larger spacing helps."
            ),
            format!(
                "Die Schraffur hat zu viele Linien und fehlt: {de}. Ein größerer Abstand hilft."
            ),
        ));
    }
    said
}

/// What a plan does not say of its fasteners.
pub(super) fn of_fasteners(gaps: &FastenerGaps, model: &Model) -> Vec<Message> {
    let mut said = Vec::new();
    for (&shape, &covered) in &gaps.covered {
        let (en, de) = super::fasteners::shape_names(shape, covered);
        said.push(Message::new(
            format!(
                "{covered} {en} {} covered in every view that shows {} position. No {}.",
                plural(covered, "is", "are"),
                plural(covered, "its", "their"),
                plural(covered, "sign or distance", "signs or distances"),
            ),
            format!(
                "{covered} {de} {} in allen Ansichten verdeckt. {}",
                plural(covered, "ist", "sind"),
                plural(
                    covered,
                    "Zeichen und Abstand fehlen.",
                    "Zeichen und Abstände fehlen."
                ),
            ),
        ));
    }
    let names = |ids: &[u64]| {
        let names = ids.iter().map(|id| {
            let name = model.called(ElementId(*id));
            Message::new(name.clone(), name)
        });
        listed(&names.collect::<Vec<_>>())
    };
    if !gaps.without_end.is_empty() {
        let (en, de) = names(&gaps.without_end);
        said.push(Message::new(
            format!(
                "Some distances to the end of the timber are missing in: {en}. No view shows them: the timber lies at a slant to the view, its ends cannot be seen, or the hole or fastener is covered."
            ),
            format!(
                "Bei diesen Hölzern fehlt mindestens ein Abstand zum Ende des Holzes: {de}. Keine Ansicht zeigt ihn: Das Holz liegt schräg zur Ansicht, seine Enden sind nicht zu sehen, oder die Bohrung oder das Verbindungsmittel ist verdeckt."
            ),
        ));
    }
    if !gaps.without_edge.is_empty() {
        let (en, de) = names(&gaps.without_edge);
        said.push(Message::new(
            format!(
                "Some distances to the edge of the timber are missing in: {en}. Only a view looking along the hole or fastener with the timber lying in the picture shows them."
            ),
            format!(
                "Bei diesen Hölzern fehlt mindestens ein Abstand zum Rand des Holzes: {de}. Den zeigt nur eine Ansicht, die längs auf die Bohrung oder das Verbindungsmittel blickt und in deren Bild das Holz liegt."
            ),
        ));
    }
    said
}

/// Some things in words, for a sentence.
pub(super) fn listed(names: &[Message]) -> (String, String) {
    let list = |of: fn(&Message) -> &str| {
        let own = names.iter().take(MOST_NAMED);
        let mut own: Vec<&str> = own.map(of).collect();
        if names.len() > MOST_NAMED {
            own.push("…");
        }
        own.join(", ")
    };
    (list(|name| &name.en), list(|name| &name.de))
}
